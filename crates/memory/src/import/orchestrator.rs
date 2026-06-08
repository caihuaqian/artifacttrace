use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use artifacttrace_llm::LlmProvider;
use chrono::SecondsFormat;
use uuid::Uuid;

use super::sources;
use super::storage;
use super::types::{
    CreateImportRunInput, CreateImportRunPayload, ExternalConversation,
    ExternalConversationBatchFile, ImportBatchRunResult, ImportSourceRunResult, MemoryImportError,
    QWEN_SOURCE_TYPE, SUPPORTED_IMPORT_SOURCES,
};
use crate::backend::tencentdb_seed::TencentDbSeedBackend;
use crate::config::{MemoryBackendMode, MemoryImportConfig};
use crate::engine::{
    IngestConversationsInput, IngestConversationsOutput, IngestStatus, MemoryEngine,
    MemoryEngineConfig, MemoryImportStopReason,
};
use crate::tencentdb::SeedResponse;

/// 创建一次外部记忆导入运行。
///
/// 这是导入业务的主流程，HTTP handler 会调用这里。
///
/// # 参数
/// - `workspace_root`: ArtifactTrace 工作区根目录
/// - `input`: 已从 HTTP request 转换过来的业务输入
///
/// # 返回
/// - 成功：导入运行统计 payload
/// - 失败：业务错误，交给 HTTP 层转换成 API error response
pub async fn create_import_run(
    workspace_root: &Path,
    input: CreateImportRunInput,
) -> Result<CreateImportRunPayload, MemoryImportError> {
    create_import_run_with_l1_llm(workspace_root, input, None).await
}

/// 创建一次外部记忆导入运行，并可注入 L1 LLM extractor。
///
/// API 层负责创建 provider；memory crate 只依赖 LLM 抽象，避免反向依赖 HTTP/API。
pub async fn create_import_run_with_l1_llm(
    workspace_root: &Path,
    input: CreateImportRunInput,
    l1_llm: Option<Arc<dyn LlmProvider>>,
) -> Result<CreateImportRunPayload, MemoryImportError> {
    // 1. 先校验 sources。第一版只允许 qwen。
    validate_sources(&input)?;

    // 2. 为本次导入生成稳定的运行 ID，并创建输出目录。
    let started_at = chrono::Utc::now();
    let import_run_id = generate_import_run_id(started_at);
    let run_dir = storage::create_import_run_dir(workspace_root, &import_run_id)?;
    let import_config = MemoryImportConfig::from_env();

    tracing::info!(
        "Memory import config: backend={:?}, batch_size={}, max_batch_count={}",
        import_config.backend,
        import_config.batch_size,
        import_config.max_batch_count
    );

    let run_result = match import_config.backend {
        MemoryBackendMode::LocalRust => {
            let l1_enabled = l1_llm.is_some();
            let mut config = MemoryEngineConfig::new(workspace_root);
            if !l1_enabled {
                config.l1_round_threshold = usize::MAX;
            }
            let engine = if let Some(l1_llm) = l1_llm {
                MemoryEngine::new_with_l1_llm(config, l1_llm)
            } else {
                MemoryEngine::new(config)
            };
            engine
                .start()
                .await
                .map_err(|err| MemoryImportError::MemoryIngestFailed {
                    message: err.to_string(),
                })?;

            let result = run_import_sources_local(
                &run_dir,
                &import_run_id,
                &input,
                started_at,
                &engine,
                l1_enabled,
                &import_config,
            )
            .await;

            if let Err(err) = engine.shutdown().await {
                tracing::warn!("MemoryEngine shutdown after import failed: {}", err);
            }

            result
        }
        MemoryBackendMode::TencentDbSeed => {
            run_import_sources_tencentdb_seed(
                &run_dir,
                &import_run_id,
                &input,
                started_at,
                &import_config,
            )
            .await
        }
    };

    let (source_results, all_conversations, memory_ingests, tencentdb_seed) = match run_result {
        Ok(output) => output,
        Err(err) => {
            let _ = storage::write_debug_log(
                &run_dir,
                &format!(
                    "import_run_id={}\nstatus=failed\nerror_code={}\nerror_message={}\n",
                    import_run_id,
                    err.code(),
                    err.message(),
                ),
            );
            return Err(err);
        }
    };

    // 4. 汇总所有 source 的总量。
    let finished_at = chrono::Utc::now();
    let conversation_count = all_conversations.len();
    let message_count = count_messages(&all_conversations);
    let batch_count = source_results
        .iter()
        .map(|source| source.batch_count)
        .sum::<usize>();
    let should_continue_import = !source_results.is_empty()
        && source_results
            .iter()
            .all(|source| source.should_continue_import);
    let stop_reason = source_results
        .iter()
        .find_map(|source| source.stop_reason.clone());

    // 5. 构造 external_conversations.json 的汇总文件内容。
    let batch_file = ExternalConversationBatchFile {
        schema_version: 2,
        import_run_id: import_run_id.clone(),
        source_type: QWEN_SOURCE_TYPE.to_string(),
        collected_at: finished_at.to_rfc3339_opts(SecondsFormat::Secs, true),
        batch_index: None,
        conversations: all_conversations,
    };

    storage::write_external_conversations(&run_dir, &batch_file)?;

    // 6. 构造 HTTP API 要返回的 payload。
    let payload = CreateImportRunPayload {
        import_run_id: import_run_id.clone(),
        output_file: storage::external_conversations_output_file(&import_run_id),
        status: overall_import_status(&memory_ingests, &source_results).to_string(),
        source_count: source_results.len(),
        conversation_count,
        message_count,
        batch_count,
        started_at: started_at.to_rfc3339_opts(SecondsFormat::Secs, true),
        finished_at: finished_at.to_rfc3339_opts(SecondsFormat::Secs, true),
        memory_ingests,
        tencentdb_seed,
        should_continue_import,
        stop_reason,
        sources: source_results,
    };

    // 7. 写入本次导入的统计产物。
    storage::write_import_result(&run_dir, &payload)?;
    storage::write_debug_log(
        &run_dir,
        &format!(
            "import_run_id={}\nstatus={}\nsource_count={}\nbatch_count={}\nconversation_count={}\nmessage_count={}\nshould_continue_import={}\nstop_reason={:?}\n{}\n{}\n",
            payload.import_run_id,
            payload.status,
            payload.source_count,
            payload.batch_count,
            payload.conversation_count,
            payload.message_count,
            payload.should_continue_import,
            payload.stop_reason,
            memory_ingests_debug(&payload.memory_ingests),
            tencentdb_seed_debug(&payload.tencentdb_seed),
        ),
    )?;

    Ok(payload)
}

type ImportSourcesOutput = (
    Vec<ImportSourceRunResult>,
    Vec<ExternalConversation>,
    Vec<IngestConversationsOutput>,
    Option<SeedResponse>,
);

async fn run_import_sources_local(
    run_dir: &Path,
    import_run_id: &str,
    input: &CreateImportRunInput,
    started_at: chrono::DateTime<chrono::Utc>,
    engine: &MemoryEngine,
    l1_enabled: bool,
    import_config: &MemoryImportConfig,
) -> Result<ImportSourcesOutput, MemoryImportError> {
    let mut source_results = Vec::new();
    let mut all_conversations = Vec::new();
    let mut all_memory_ingests = Vec::new();

    // 第一版 validate_sources 已经保证这里只会有 qwen，
    // 但这里仍保留 match，方便下一版扩展 chatgpt。
    for source in &input.sources {
        let source_type = source.source_type.trim();
        match source_type {
            QWEN_SOURCE_TYPE => {
                let source_output = run_qwen_import_source_local(
                    run_dir,
                    import_run_id,
                    started_at,
                    engine,
                    l1_enabled,
                    import_config,
                )
                .await?;
                all_conversations.extend(source_output.conversations);
                all_memory_ingests.extend(source_output.memory_ingests);
                source_results.push(source_output.source_result);
            }
            _ => {
                return Err(MemoryImportError::UnsupportedSource {
                    source_type: source_type.to_string(),
                });
            }
        }
    }

    Ok((source_results, all_conversations, all_memory_ingests, None))
}

async fn run_import_sources_tencentdb_seed(
    run_dir: &Path,
    import_run_id: &str,
    input: &CreateImportRunInput,
    started_at: chrono::DateTime<chrono::Utc>,
    import_config: &MemoryImportConfig,
) -> Result<ImportSourcesOutput, MemoryImportError> {
    let mut source_results = Vec::new();
    let mut all_conversations = Vec::new();
    let mut tencentdb_seed = None;

    for source in &input.sources {
        let source_type = source.source_type.trim();
        match source_type {
            QWEN_SOURCE_TYPE => {
                let SourceImportOutput {
                    source_result,
                    conversations,
                    memory_ingests: _,
                    tencentdb_seed: source_seed,
                } = run_qwen_import_source_tencentdb_seed(
                    run_dir,
                    import_run_id,
                    started_at,
                    import_config,
                )
                .await?;
                all_conversations.extend(conversations);
                if let Some(source_seed) = source_seed {
                    merge_tencentdb_seed(&mut tencentdb_seed, &source_seed);
                }
                source_results.push(source_result);
            }
            _ => {
                return Err(MemoryImportError::UnsupportedSource {
                    source_type: source_type.to_string(),
                });
            }
        }
    }

    Ok((
        source_results,
        all_conversations,
        Vec::new(),
        tencentdb_seed,
    ))
}

struct SourceImportOutput {
    source_result: ImportSourceRunResult,
    conversations: Vec<ExternalConversation>,
    memory_ingests: Vec<IngestConversationsOutput>,
    tencentdb_seed: Option<SeedResponse>,
}

async fn run_qwen_import_source_local(
    run_dir: &Path,
    import_run_id: &str,
    started_at: chrono::DateTime<chrono::Utc>,
    engine: &MemoryEngine,
    l1_enabled: bool,
    import_config: &MemoryImportConfig,
) -> Result<SourceImportOutput, MemoryImportError> {
    let collector = sources::qwen::QwenCollector::from_env();
    collector.start().await?;

    let mut seen_conversation_ids = HashSet::new();
    let mut conversations = Vec::new();
    let mut memory_ingests = Vec::new();
    let mut batches = Vec::new();
    let mut batch_index = 1;
    let mut no_batch_stop_reason = None;

    loop {
        let collected_at = if batch_index == 1 {
            started_at
        } else {
            chrono::Utc::now()
        };
        let collect_result = collector
            .collect_next_batch(
                import_run_id,
                collected_at,
                import_config.batch_size,
                &mut seen_conversation_ids,
            )
            .await?;
        let collector_source_exhausted = collect_result.source_exhausted;
        let source_stop_reason = collect_result.stop_reason.clone();
        let batch_conversations = collect_result.conversations;
        let batch_is_full = batch_conversations.len() >= import_config.batch_size;
        let source_has_more = batch_is_full && !collector_source_exhausted;

        if batch_conversations.is_empty() {
            no_batch_stop_reason = source_stop_reason;
            break;
        }

        let batch_message_count = count_messages(&batch_conversations);
        let batch_file = ExternalConversationBatchFile {
            schema_version: 2,
            import_run_id: import_run_id.to_string(),
            source_type: QWEN_SOURCE_TYPE.to_string(),
            collected_at: collected_at.to_rfc3339_opts(SecondsFormat::Secs, true),
            batch_index: Some(batch_index),
            conversations: batch_conversations.clone(),
        };
        storage::write_external_conversation_batch(run_dir, batch_index, &batch_file)?;

        let ingest_output = engine
            .ingest_conversations(IngestConversationsInput {
                import_run_id: import_run_id.to_string(),
                source_type: QWEN_SOURCE_TYPE.to_string(),
                batch_index,
                conversations: batch_conversations.clone(),
            })
            .await
            .map_err(|err| MemoryImportError::MemoryIngestFailed {
                message: err.to_string(),
            })?;

        let memory_wants_more = ingest_output.should_continue_import;
        let stop_reason = batch_stop_reason(
            source_has_more,
            source_stop_reason.as_deref(),
            memory_wants_more,
            &ingest_output,
        );
        let should_continue_import =
            stop_reason.is_none() && batch_index < import_config.max_batch_count;
        let stop_reason = if should_continue_import {
            None
        } else if batch_index >= import_config.max_batch_count
            && source_has_more
            && memory_wants_more
        {
            Some("max_batch_count_reached".to_string())
        } else {
            stop_reason
        };

        batches.push(ImportBatchRunResult {
            batch_index,
            conversation_count: batch_conversations.len(),
            message_count: batch_message_count,
            l0_recorded_count: ingest_output.l0_recorded_count,
            duplicate_count: ingest_output.duplicate_count,
            failed_count: ingest_output.failed_count,
            source_has_more,
            memory_wants_more,
            should_continue_import,
            stop_reason: stop_reason.clone(),
        });

        conversations.extend(batch_conversations);
        memory_ingests.push(ingest_output);

        if !should_continue_import {
            break;
        }

        batch_index += 1;
    }

    let message_count = count_messages(&conversations);
    let status = import_run_status(&memory_ingests).to_string();
    if l1_enabled {
        let flush_output = engine.flush_source(QWEN_SOURCE_TYPE).await.map_err(|err| {
            MemoryImportError::MemoryIngestFailed {
                message: err.to_string(),
            }
        })?;
        tracing::info!(
            "Memory import source flush: source_type={}, flushed={}, l1_triggered={}, reason={:?}",
            flush_output.source_type,
            flush_output.flushed,
            flush_output.l1_triggered,
            flush_output.reason,
        );
    } else {
        tracing::warn!("Memory import skipped L1 flush because no L1 LLM extractor is configured");
    }
    let (source_should_continue, source_stop_reason) = batches
        .last()
        .map(|batch| (batch.should_continue_import, batch.stop_reason.clone()))
        .unwrap_or((
            false,
            no_batch_stop_reason.or_else(|| Some("source_exhausted".to_string())),
        ));
    let source_result = ImportSourceRunResult {
        source_type: QWEN_SOURCE_TYPE.to_string(),
        status,
        conversation_count: conversations.len(),
        message_count,
        batch_count: batches.len(),
        should_continue_import: source_should_continue,
        stop_reason: source_stop_reason,
        batches,
    };

    Ok(SourceImportOutput {
        source_result,
        conversations,
        memory_ingests,
        tencentdb_seed: None,
    })
}

async fn run_qwen_import_source_tencentdb_seed(
    run_dir: &Path,
    import_run_id: &str,
    started_at: chrono::DateTime<chrono::Utc>,
    import_config: &MemoryImportConfig,
) -> Result<SourceImportOutput, MemoryImportError> {
    let collector = sources::qwen::QwenCollector::from_env();
    collector.start().await?;

    let mut seen_conversation_ids = HashSet::new();
    let mut conversations = Vec::new();
    let mut batches = Vec::new();
    let mut batch_index = 1;
    let mut no_batch_stop_reason = None;
    let mut tencentdb_seed = None;
    let backend = TencentDbSeedBackend::new(import_config.tencentdb.clone())?;

    loop {
        let collected_at = if batch_index == 1 {
            started_at
        } else {
            chrono::Utc::now()
        };
        let collect_result = collector
            .collect_next_batch(
                import_run_id,
                collected_at,
                import_config.batch_size,
                &mut seen_conversation_ids,
            )
            .await?;
        let collector_source_exhausted = collect_result.source_exhausted;
        let source_stop_reason = collect_result.stop_reason.clone();
        let batch_conversations = collect_result.conversations;
        let batch_is_full = batch_conversations.len() >= import_config.batch_size;
        let source_has_more = batch_is_full && !collector_source_exhausted;

        if batch_conversations.is_empty() {
            no_batch_stop_reason = source_stop_reason;
            break;
        }

        let batch_message_count = count_messages(&batch_conversations);
        let batch_file = ExternalConversationBatchFile {
            schema_version: 2,
            import_run_id: import_run_id.to_string(),
            source_type: QWEN_SOURCE_TYPE.to_string(),
            collected_at: collected_at.to_rfc3339_opts(SecondsFormat::Secs, true),
            batch_index: Some(batch_index),
            conversations: batch_conversations.clone(),
        };
        storage::write_external_conversation_batch(run_dir, batch_index, &batch_file)?;

        let seed_output = backend
            .seed_conversations(QWEN_SOURCE_TYPE, &batch_conversations)
            .await?;
        let memory_wants_more = seed_output.l0_recorded > 0;
        let stop_reason = tencentdb_batch_stop_reason(
            source_has_more,
            source_stop_reason.as_deref(),
            memory_wants_more,
        );
        let should_continue_import =
            stop_reason.is_none() && batch_index < import_config.max_batch_count;
        let stop_reason = if should_continue_import {
            None
        } else if batch_index >= import_config.max_batch_count
            && source_has_more
            && memory_wants_more
        {
            Some("max_batch_count_reached".to_string())
        } else {
            stop_reason
        };

        batches.push(ImportBatchRunResult {
            batch_index,
            conversation_count: batch_conversations.len(),
            message_count: batch_message_count,
            l0_recorded_count: seed_output.l0_recorded,
            duplicate_count: 0,
            failed_count: 0,
            source_has_more,
            memory_wants_more,
            should_continue_import,
            stop_reason: stop_reason.clone(),
        });

        merge_tencentdb_seed(&mut tencentdb_seed, &seed_output);
        conversations.extend(batch_conversations);

        if !should_continue_import {
            break;
        }

        batch_index += 1;
    }

    let message_count = count_messages(&conversations);

    let (source_should_continue, source_stop_reason) = batches
        .last()
        .map(|batch| (batch.should_continue_import, batch.stop_reason.clone()))
        .unwrap_or((
            false,
            no_batch_stop_reason.or_else(|| Some("source_exhausted".to_string())),
        ));
    let source_result = ImportSourceRunResult {
        source_type: QWEN_SOURCE_TYPE.to_string(),
        status: "completed".to_string(),
        conversation_count: conversations.len(),
        message_count,
        batch_count: batches.len(),
        should_continue_import: source_should_continue,
        stop_reason: source_stop_reason,
        batches,
    };

    Ok(SourceImportOutput {
        source_result,
        conversations,
        memory_ingests: Vec::new(),
        tencentdb_seed,
    })
}

fn tencentdb_batch_stop_reason(
    source_has_more: bool,
    source_stop_reason: Option<&str>,
    memory_wants_more: bool,
) -> Option<String> {
    if !source_has_more {
        return Some(source_stop_reason.unwrap_or("source_exhausted").to_string());
    }

    if !memory_wants_more {
        return Some("reached_existing_records".to_string());
    }

    None
}

fn batch_stop_reason(
    source_has_more: bool,
    source_stop_reason: Option<&str>,
    memory_wants_more: bool,
    ingest_output: &IngestConversationsOutput,
) -> Option<String> {
    if !source_has_more {
        return Some(source_stop_reason.unwrap_or("source_exhausted").to_string());
    }

    if !memory_wants_more {
        return Some(memory_stop_reason(ingest_output));
    }

    None
}

fn memory_stop_reason(ingest_output: &IngestConversationsOutput) -> String {
    match ingest_output.stop_reason.as_ref() {
        Some(MemoryImportStopReason::ReachedExistingRecords) => "reached_existing_records",
        Some(MemoryImportStopReason::MemoryWriteFailed) => "memory_write_failed",
        Some(MemoryImportStopReason::PipelineNotifyFailed) => "pipeline_notify_failed",
        Some(MemoryImportStopReason::EngineNotReady) => "engine_not_ready",
        Some(MemoryImportStopReason::NotImplemented) => "not_implemented",
        None => "memory_stopped",
    }
    .to_string()
}

fn merge_tencentdb_seed(total: &mut Option<SeedResponse>, seed: &SeedResponse) {
    match total {
        Some(total) => {
            total.sessions_processed += seed.sessions_processed;
            total.rounds_processed += seed.rounds_processed;
            total.messages_processed += seed.messages_processed;
            total.l0_recorded += seed.l0_recorded;
            total.duration_ms += seed.duration_ms;
            total.output_dir = seed.output_dir.clone();
        }
        None => {
            *total = Some(seed.clone());
        }
    }
}

fn import_run_status(memory_ingests: &[IngestConversationsOutput]) -> &'static str {
    if memory_ingests
        .iter()
        .any(|output| output.status == IngestStatus::Failed)
    {
        "failed"
    } else if memory_ingests
        .iter()
        .any(|output| output.status == IngestStatus::PartialFailed)
    {
        "partial_failed"
    } else {
        "completed"
    }
}

fn overall_import_status(
    memory_ingests: &[IngestConversationsOutput],
    sources: &[ImportSourceRunResult],
) -> &'static str {
    if sources.iter().any(|source| source.status == "failed") {
        "failed"
    } else if sources
        .iter()
        .any(|source| source.status == "partial_failed")
    {
        "partial_failed"
    } else {
        import_run_status(memory_ingests)
    }
}

fn memory_ingests_debug(memory_ingests: &[IngestConversationsOutput]) -> String {
    if memory_ingests.is_empty() {
        return "memory_ingest_status=skipped_empty_import".to_string();
    }

    let l0_recorded_count: usize = memory_ingests
        .iter()
        .map(|output| output.l0_recorded_count)
        .sum();
    let duplicate_count: usize = memory_ingests
        .iter()
        .map(|output| output.duplicate_count)
        .sum();
    let failed_count: usize = memory_ingests
        .iter()
        .map(|output| output.failed_count)
        .sum();

    format!(
        "memory_batch_count={}\nl0_recorded_count={}\nduplicate_count={}\nfailed_count={}",
        memory_ingests.len(),
        l0_recorded_count,
        duplicate_count,
        failed_count,
    )
}

fn tencentdb_seed_debug(tencentdb_seed: &Option<SeedResponse>) -> String {
    match tencentdb_seed {
        Some(seed) => format!(
            "tencentdb_seed_status=completed\ntencentdb_sessions_processed={}\ntencentdb_rounds_processed={}\ntencentdb_messages_processed={}\ntencentdb_l0_recorded={}\ntencentdb_duration_ms={}\ntencentdb_output_dir={}",
            seed.sessions_processed,
            seed.rounds_processed,
            seed.messages_processed,
            seed.l0_recorded,
            seed.duration_ms,
            seed.output_dir,
        ),
        None => "tencentdb_seed_status=skipped".to_string(),
    }
}

/// 校验请求中的 sources。
///
/// 规则：
/// - sources 不能为空
/// - source_type 不能为空
/// - source_type 必须在 SUPPORTED_IMPORT_SOURCES 白名单中
/// - 同一个 source_type 不能重复传入
fn validate_sources(input: &CreateImportRunInput) -> Result<(), MemoryImportError> {
    if input.sources.is_empty() {
        return Err(MemoryImportError::InvalidParams);
    }

    let mut seen = HashSet::new();
    for source in &input.sources {
        let source_type = source.source_type.trim();
        if source_type.is_empty() {
            return Err(MemoryImportError::InvalidParams);
        }

        if !SUPPORTED_IMPORT_SOURCES.contains(&source_type) {
            return Err(MemoryImportError::UnsupportedSource {
                source_type: source_type.to_string(),
            });
        }

        if !seen.insert(source_type.to_string()) {
            return Err(MemoryImportError::DuplicateSource {
                source_type: source_type.to_string(),
            });
        }
    }

    Ok(())
}

/// 生成导入运行 ID。
///
/// 格式示例：`import_20260527_153000_abcd1234`
fn generate_import_run_id(now: chrono::DateTime<chrono::Utc>) -> String {
    let suffix = Uuid::new_v4()
        .simple()
        .to_string()
        .chars()
        .take(8)
        .collect::<String>();
    format!("import_{}_{}", now.format("%Y%m%d_%H%M%S"), suffix)
}

/// 统计一批 conversations 中的消息总数。
fn count_messages(conversations: &[super::types::ExternalConversation]) -> usize {
    conversations
        .iter()
        .flat_map(|conversation| &conversation.rounds)
        .map(|round| round.messages.len())
        .sum()
}
