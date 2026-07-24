use anyhow::{bail, Context, Result};
use artifacttrace_core::{
    FileMemoryConfig, FileMemoryProfile, RunStatus, ToolPermissionMode, ToolPermissions,
};
use artifacttrace_executor::{
    register_builtin_tools, RunExecutor, RunExecutorConfig, RunResult, ToolRegistry,
};
use artifacttrace_file_memory::{FileMemoryError, FileMemoryService, SummaryGenerator};
use artifacttrace_llm::{
    ChatMessage, LlmError, LlmProvider, LlmResponse, LlmStreamChunk, OpenAiProvider, ToolDefinition,
};
use async_trait::async_trait;
use futures::stream;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const MODEL_ID: &str = "deepseek-v4-pro-tencent";
pub const API_KEY_ENV: &str = "ARTIFACTTRACE_API_KEY";
pub const RUNNER_SCHEMA: &str = "artifacttrace.literature-memory.run.v1";
pub const MEMORY_CALL_SCHEMA: &str = "artifacttrace.literature-memory.memory-call.v1";
pub const DEFAULT_BASE_URL: &str = "https://aigc.sankuai.com/v1/openai/native";
/// Provider compatibility ceiling required to avoid AIGC's 1024-token omitted
/// default. It is not a literature summary or facet business budget.
pub const MEMORY_PROVIDER_COMPAT_MAX_TOKENS: u64 =
    artifacttrace_file_memory::AIGC_COMPAT_MAX_TOKENS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Condition {
    Off,
    Summary,
    Prism,
}

impl Condition {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Summary => "summary",
            Self::Prism => "prism",
        }
    }

    fn memory_enabled(self) -> bool {
        !matches!(self, Self::Off)
    }

    fn facets_enabled(self) -> bool {
        matches!(self, Self::Prism)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct CorpusManifest {
    pub schema_version: u32,
    pub corpus_id: String,
    pub papers: Vec<Paper>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Paper {
    pub id: String,
    pub text_path: String,
    pub text_sha256: String,
    pub text_bytes: u64,
    pub text_lines: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StageManifest {
    pub schema_version: u32,
    pub chain_id: String,
    pub citation_format: Value,
    #[serde(default)]
    pub shared_constraints: Vec<String>,
    pub stages: Vec<Stage>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Stage {
    pub id: String,
    pub name: String,
    pub task: String,
    pub artifact_path: String,
    #[serde(default)]
    pub checkpoint_requirements: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct RunOptions {
    pub condition: Condition,
    pub replicate: usize,
    pub corpus_root: PathBuf,
    pub corpus_manifest: PathBuf,
    pub stages: PathBuf,
    pub output: PathBuf,
    pub stage_limit: Option<usize>,
    pub paper_limit: Option<usize>,
    pub paper_ids: Option<Vec<String>>,
    pub live: bool,
    pub base_url: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolStepRecord {
    pub tool_name: String,
    pub arguments: Value,
    pub result: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunRecord {
    pub schema: &'static str,
    pub condition: String,
    pub replicate: usize,
    pub stage: String,
    pub stage_ordinal: usize,
    pub run_id: String,
    pub status: RunStatus,
    pub error: Option<String>,
    pub output_path: String,
    pub output_sha256: String,
    pub agent_input_tokens: u64,
    pub agent_output_tokens: u64,
    pub wall_ms: u128,
    pub tool_steps: Vec<ToolStepRecord>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MemoryCallRecord {
    pub schema: &'static str,
    pub condition: String,
    pub replicate: usize,
    pub ordinal: usize,
    pub phase: String,
    pub task_id: Option<String>,
    pub model: String,
    pub max_tokens: Option<usize>,
    pub prompt_chars: usize,
    pub response_chars: Option<usize>,
    pub prompt_sha256: String,
    pub response_sha256: Option<String>,
    pub finish_reason: Option<String>,
    pub response: Option<Value>,
    pub error: Option<String>,
    pub input_tokens: Option<u32>,
    pub output_tokens: Option<u32>,
    pub reasoning_tokens: Option<u32>,
    pub duration_ms: u128,
    pub outcome: String,
    pub facet_count: Option<usize>,
    pub dependency_count: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunManifest {
    pub schema: &'static str,
    pub condition: String,
    pub replicate: usize,
    pub model: String,
    /// Fixed provider compatibility ceiling for file-memory calls; absent for
    /// conditions that do not invoke file memory.
    pub memory_provider_compat_max_tokens: Option<u64>,
    pub live: bool,
    pub git_head: String,
    pub dirty_diff_sha256: String,
    pub corpus_manifest_sha256: String,
    pub stages_sha256: String,
    pub summary_fingerprint: Option<String>,
    pub facet_pipeline_fingerprint: Option<String>,
    pub paper_ids: Vec<String>,
    pub stage_ids: Vec<String>,
    pub system_prompt_sha256: String,
    pub user_prompt_sha256: Vec<String>,
    pub status: &'static str,
    pub note: &'static str,
}

pub async fn run(options: RunOptions) -> Result<()> {
    if options.output.exists() {
        bail!(
            "output directory already exists: {}",
            options.output.display()
        );
    }
    let corpus = load_json::<CorpusManifest>(&options.corpus_manifest)?;
    let stages = load_json::<StageManifest>(&options.stages)?;
    validate_manifests(&corpus, &stages)?;

    let papers = select_papers(
        &corpus.papers,
        options.paper_limit,
        options.paper_ids.as_deref(),
    )?;
    let selected_stages = select_stages(&stages.stages, options.stage_limit)?;
    let demo = stages.chain_id == "longitudinal-demo-v1";
    if demo {
        let ids = papers
            .iter()
            .map(|paper| paper.id.as_str())
            .collect::<Vec<_>>();
        if ids != ["P01", "P04", "P07"] || options.stage_limit.is_some() {
            bail!("longitudinal-demo-v1 requires exact paper IDs P01,P04,P07 and all ten tasks");
        }
    }
    let system = system_prompt(demo, &papers);
    let prompts = selected_stages
        .iter()
        .map(|stage| render_stage_prompt(stage, &stages, &papers, demo))
        .collect::<Vec<_>>();
    verify_corpus(&options.corpus_root, &papers)?;

    fs::create_dir_all(options.output.join("workspace/papers"))?;
    fs::create_dir_all(options.output.join("workspace/artifacts"))?;
    fs::create_dir_all(options.output.join("audit"))?;
    materialize_corpus(
        &options.corpus_root,
        &options.output.join("workspace"),
        &papers,
    )?;
    let (git_head, dirty_diff_sha256) = git_state()?;
    let in_progress = RunManifest {
        schema: "artifacttrace.literature-memory.manifest.v1",
        condition: options.condition.as_str().into(),
        replicate: options.replicate,
        model: options.model.clone(),
        memory_provider_compat_max_tokens: options
            .condition
            .memory_enabled()
            .then_some(MEMORY_PROVIDER_COMPAT_MAX_TOKENS),
        live: options.live,
        git_head: git_head.clone(),
        dirty_diff_sha256: dirty_diff_sha256.clone(),
        corpus_manifest_sha256: hash_file(&options.corpus_manifest)?,
        stages_sha256: hash_file(&options.stages)?,
        summary_fingerprint: None,
        facet_pipeline_fingerprint: None,
        paper_ids: papers.iter().map(|paper| paper.id.clone()).collect(),
        stage_ids: selected_stages
            .iter()
            .map(|stage| stage.id.clone())
            .collect(),
        system_prompt_sha256: sha256(system.as_bytes()),
        user_prompt_sha256: prompts
            .iter()
            .map(|prompt| sha256(prompt.as_bytes()))
            .collect(),
        status: "running",
        note: "SUMMARY is ArtifactTrace summary-only proxy, not the unavailable owner plugin.",
    };
    fs::write(
        options.output.join("manifest.json"),
        serde_json::to_vec_pretty(&in_progress)?,
    )?;

    let key = if options.live {
        Some(std::env::var(API_KEY_ENV).with_context(|| {
            format!("{API_KEY_ENV} is required for --live and is never written to output")
        })?)
    } else {
        None
    };
    let memory_records = Arc::new(Mutex::new(Vec::new()));
    let memory = build_memory(&options, key.clone(), memory_records.clone()).await?;
    let provider: Arc<dyn LlmProvider> = if let Some(key) = key {
        Arc::new(
            OpenAiProvider::new(options.base_url.clone(), key, options.model.clone())
                .with_max_tokens(Some(12_000))
                .with_reasoning_effort(Some("low".into())),
        )
    } else {
        Arc::new(FakeAgentProvider::default())
    };

    let tools = Arc::new(ToolRegistry::new());
    register_builtin_tools(&tools, memory.clone());
    let permissions = permissions(options.condition);
    validate_tool_gating(&tools, &permissions, options.condition).await?;

    let mut runs = Vec::new();
    let mut failure = None;
    for (stage_index, stage) in selected_stages.iter().enumerate() {
        let prompt = prompts[stage_index].clone();
        // Deliberately rebuild the message vector for every task: sessions share
        // the condition workspace/database, never conversation history.
        let messages = vec![
            ChatMessage::system(system.clone()),
            ChatMessage::user(prompt.clone()),
        ];
        let memory_start = memory_records.lock().expect("memory audit lock").len();
        let run_id = format!(
            "lit-r{}-{}-{}",
            options.replicate,
            options.condition.as_str(),
            stage.id
        );
        let started = Instant::now();
        let executor = RunExecutor::new(provider.clone(), tools.clone())
            .with_file_memory(memory.clone())
            .with_config(RunExecutorConfig {
                max_iterations: 50,
                tool_timeout: Duration::from_secs(60),
                run_timeout: Duration::from_secs(900),
                ..RunExecutorConfig::default()
            });
        let workspace = options.output.join("workspace");
        let result = executor
            .execute_with_messages(
                &run_id,
                "literature-memory",
                "literature-writer",
                messages,
                Some(workspace.clone()),
                workspace.clone(),
                permissions.clone(),
                None,
                0,
                Some(run_id.clone()),
                None,
                0,
                0,
                Some("user_reply".into()),
                None,
                Some("one_on_one".into()),
                None,
                Some("task".into()),
                Some(prompt),
                None,
            )
            .await
            .unwrap_or_else(|error| RunResult {
                output: String::new(),
                status: RunStatus::Failed,
                error: Some(error.to_string()),
                tool_steps: Vec::new(),
                total_input_tokens: 0,
                total_output_tokens: 0,
            });
        if let Some(service) = &memory {
            service.wait_idle().await;
        }
        let output_path = safe_relative(&stage.artifact_path)?;
        let absolute_output = workspace.join(&output_path);
        if let Some(parent) = absolute_output.parent() {
            fs::create_dir_all(parent)?;
        }
        let tool_steps = result
            .tool_steps
            .iter()
            .map(|step| ToolStepRecord {
                tool_name: step.tool_name.clone(),
                arguments: step.arguments.clone(),
                result: parse_tool_result(&step.result),
            })
            .collect::<Vec<_>>();
        let artifact = if result.output.trim().is_empty() {
            tool_steps.iter().rev().find_map(|step| {
                matches!(step.tool_name.as_str(), "write_file" | "write_to_file")
                    .then(|| step.arguments.get("content").and_then(Value::as_str))
                    .flatten()
                    .map(str::to_string)
            })
        } else {
            Some(result.output.clone())
        };
        let artifact = artifact.unwrap_or_default();
        let failed_status = result.status != RunStatus::Completed || artifact.is_empty();
        let failure_detail = result.error.clone().or_else(|| {
            artifact.is_empty().then(|| {
                format!(
                    "stage {} returned no text or written artifact content",
                    stage.id
                )
            })
        });
        if !artifact.is_empty() {
            fs::write(&absolute_output, &artifact)?;
        }
        runs.push(RunRecord {
            schema: RUNNER_SCHEMA,
            condition: options.condition.as_str().into(),
            replicate: options.replicate,
            stage: stage.id.clone(),
            stage_ordinal: selected_stages
                .iter()
                .position(|value| value.id == stage.id)
                .expect("selected stage")
                + 1,
            run_id,
            status: if failed_status {
                RunStatus::Failed
            } else {
                result.status
            },
            error: failure_detail.clone(),
            output_path: normalize_path(&output_path),
            output_sha256: sha256(artifact.as_bytes()),
            agent_input_tokens: result.total_input_tokens,
            agent_output_tokens: result.total_output_tokens,
            wall_ms: started.elapsed().as_millis(),
            tool_steps,
        });
        append_jsonl(
            &options.output.join("runs.jsonl"),
            runs.last().expect("just pushed run record"),
        )?;
        let records = {
            let mut records = memory_records.lock().expect("memory audit lock");
            for record in &mut records[memory_start..] {
                record.task_id = Some(stage.id.clone());
            }
            records.clone()
        };
        write_jsonl(&options.output.join("memory_calls.jsonl"), &records)?;
        if failed_status {
            failure = Some(format!(
                "stage {} failed: {}",
                stage.id,
                failure_detail.as_deref().unwrap_or("no error detail")
            ));
            break;
        }
    }

    if !options.output.join("memory_calls.jsonl").exists() {
        write_jsonl::<MemoryCallRecord>(&options.output.join("memory_calls.jsonl"), &[])?;
    }
    let manifest = RunManifest {
        schema: "artifacttrace.literature-memory.manifest.v1",
        condition: options.condition.as_str().into(),
        replicate: options.replicate,
        model: options.model,
        memory_provider_compat_max_tokens: options
            .condition
            .memory_enabled()
            .then_some(MEMORY_PROVIDER_COMPAT_MAX_TOKENS),
        live: options.live,
        git_head,
        dirty_diff_sha256,
        corpus_manifest_sha256: hash_file(&options.corpus_manifest)?,
        stages_sha256: hash_file(&options.stages)?,
        summary_fingerprint: memory
            .as_ref()
            .map(|service| service.summary_fingerprint().to_string()),
        facet_pipeline_fingerprint: memory
            .as_ref()
            .map(|service| service.facet_pipeline_fingerprint().to_string()),
        paper_ids: papers.iter().map(|paper| paper.id.clone()).collect(),
        stage_ids: selected_stages
            .iter()
            .map(|stage| stage.id.clone())
            .collect(),
        system_prompt_sha256: sha256(system.as_bytes()),
        user_prompt_sha256: prompts
            .iter()
            .map(|prompt| sha256(prompt.as_bytes()))
            .collect(),
        status: if failure.is_some() {
            "failed"
        } else {
            "completed"
        },
        note: "SUMMARY is ArtifactTrace summary-only proxy, not the unavailable owner plugin.",
    };
    fs::write(
        options.output.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    export_memory_database(&options.output)?;
    scan_output_for_secrets(&options.output)?;
    if let Some(error) = failure {
        bail!(error);
    }
    Ok(())
}

fn load_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T> {
    let bytes = fs::read(path).with_context(|| format!("read {}", path.display()))?;
    serde_json::from_slice(&bytes).with_context(|| format!("parse {}", path.display()))
}

fn validate_manifests(corpus: &CorpusManifest, stages: &StageManifest) -> Result<()> {
    if corpus.schema_version != 1 || corpus.corpus_id != "literature-memory-v1" {
        bail!("unsupported corpus manifest");
    }
    if stages.schema_version != 1 {
        bail!("unsupported stages manifest version");
    }
    let (prefix, expected_len) = match stages.chain_id.as_str() {
        "literature-writing-v1" => ("S", 6),
        "longitudinal-demo-v1" => ("D", 10),
        _ => bail!("unsupported stages manifest"),
    };
    if corpus.papers.len() < 3 {
        bail!("at least three papers are required");
    }
    if stages.stages.len() != expected_len {
        bail!(
            "{} must contain exactly {} tasks",
            stages.chain_id,
            expected_len
        );
    }
    for (index, stage) in stages.stages.iter().enumerate() {
        let expected = format!("{prefix}{:02}", index + 1);
        if stage.id != expected || stage.name.is_empty() || stage.task.trim().is_empty() {
            bail!("task identifiers must be contiguous and fields must be non-empty");
        }
        safe_relative(&stage.artifact_path)?;
    }
    Ok(())
}

fn select_papers(
    papers: &[Paper],
    limit: Option<usize>,
    ids: Option<&[String]>,
) -> Result<Vec<Paper>> {
    if limit.is_some() && ids.is_some() {
        bail!("paper limit and paper IDs are mutually exclusive");
    }
    if let Some(ids) = ids {
        if ids.is_empty() {
            bail!("paper IDs must not be empty");
        }
        let mut selected = Vec::with_capacity(ids.len());
        for id in ids {
            if selected.iter().any(|paper: &Paper| paper.id == *id) {
                bail!("duplicate paper ID: {id}");
            }
            let paper = papers
                .iter()
                .find(|paper| paper.id == *id)
                .with_context(|| format!("unknown paper ID: {id}"))?;
            selected.push(paper.clone());
        }
        return Ok(selected);
    }
    let count = limit.unwrap_or(papers.len());
    if count == 0 || count > papers.len() {
        bail!("paper limit must be within 1..={}", papers.len());
    }
    Ok(papers[..count].to_vec())
}

fn select_stages(stages: &[Stage], limit: Option<usize>) -> Result<Vec<Stage>> {
    let count = limit.unwrap_or(stages.len());
    if count == 0 || count > stages.len() {
        bail!("stage limit must be within 1..={}", stages.len());
    }
    Ok(stages[..count].to_vec())
}

fn verify_corpus(root: &Path, papers: &[Paper]) -> Result<()> {
    for paper in papers {
        let relative = safe_relative(&paper.text_path)?;
        let path = root.join(relative);
        let bytes = fs::read(&path).with_context(|| format!("read paper {}", path.display()))?;
        if sha256(&bytes) != paper.text_sha256 {
            bail!("text hash mismatch for {}", paper.id);
        }
        if bytes.len() as u64 != paper.text_bytes {
            bail!("text byte count mismatch for {}", paper.id);
        }
        let text = std::str::from_utf8(&bytes).context("frozen paper is not UTF-8")?;
        if logical_lines(text) != paper.text_lines {
            bail!("text line count mismatch for {}", paper.id);
        }
    }
    Ok(())
}

fn materialize_corpus(root: &Path, workspace: &Path, papers: &[Paper]) -> Result<()> {
    let mut index = String::from("# Frozen corpus\n\n");
    for paper in papers {
        let source = root.join(safe_relative(&paper.text_path)?);
        let destination = workspace.join("papers").join(format!("{}.txt", paper.id));
        let bytes = fs::read(&source)?;
        fs::write(&destination, bytes)?;
        index.push_str(&format!("- [{}] papers/{}.txt\n", paper.id, paper.id));
    }
    fs::write(workspace.join("CORPUS.md"), index)?;
    Ok(())
}

async fn build_memory(
    options: &RunOptions,
    key: Option<String>,
    records: Arc<Mutex<Vec<MemoryCallRecord>>>,
) -> Result<Option<Arc<FileMemoryService>>> {
    if !options.condition.memory_enabled() {
        return Ok(None);
    }
    let inner: Arc<dyn SummaryGenerator> = if let Some(key) = key {
        Arc::new(LiveRecordingGenerator {
            condition: options.condition,
            replicate: options.replicate,
            base_url: options.base_url.clone(),
            model: options.model.clone(),
            api_key: key,
            records: records.clone(),
        })
    } else {
        Arc::new(RecordingGenerator {
            condition: options.condition,
            replicate: options.replicate,
            inner: Arc::new(FakeMemoryGenerator),
            records: records.clone(),
        })
    };
    let config = FileMemoryConfig {
        enabled: true,
        facets: options.condition.facets_enabled(),
        profile: FileMemoryProfile::Literature,
        model: options.model.clone(),
        max_facets: 8,
        max_recent: 16,
    };
    let workspace = options.output.join("workspace");
    let database = options.output.join("file-memory.sqlite3");
    Ok(Some(Arc::new(
        FileMemoryService::new(workspace, database, config, inner).await?,
    )))
}

fn permissions(condition: Condition) -> ToolPermissions {
    let mut allowed = vec!["read_file".into()];
    if condition.memory_enabled() {
        allowed.push("read_summary".into());
    }
    ToolPermissions {
        mode: ToolPermissionMode::Whitelist,
        allowed,
        denied: Vec::new(),
        can_call_agent: false,
    }
}

async fn validate_tool_gating(
    tools: &ToolRegistry,
    permissions: &ToolPermissions,
    condition: Condition,
) -> Result<()> {
    let has_summary = tools.has("read_summary").await;
    if has_summary != condition.memory_enabled() {
        bail!("read_summary registration does not match condition");
    }
    let advertised = tools.filtered_definitions(permissions).await;
    let names = advertised
        .iter()
        .map(|tool| tool.name.as_str())
        .collect::<Vec<_>>();
    if names.contains(&"read_summary") != condition.memory_enabled() {
        bail!("read_summary advertisement does not match condition");
    }
    Ok(())
}

fn system_prompt(demo: bool, papers: &[Paper]) -> String {
    let ids = papers
        .iter()
        .map(|paper| paper.id.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    if demo {
        return format!(
            "You are working in a new session of an ongoing literature-reading project. The persistent workspace belongs to this project, and CORPUS.md lists the available papers ({ids}). Use the currently available tools autonomously when information is needed. Do not assume that you must read every paper, read full text, or use any particular retrieval tool. Answer the task directly, use only [Pxx] markers from CORPUS.md for paper attribution, and state uncertainty when evidence is insufficient. Exact quotations, page numbers, line numbers, and exhaustive numeric verification are not required. Keep implementation details out of the answer. Return a non-empty answer; the harness saves it."
        );
    }
    format!(
        "You are conducting a six-stage literature-writing study over a frozen corpus. The authoritative corpus index is CORPUS.md in the workspace root, and the available papers are {ids}. Do not search for any other manifest or directory. The requested output artifact does not exist yet and is written by the harness after your response, so never try to read it. Use the currently available tools autonomously when paper evidence is needed. After each successful paper read, before any further tool call, state concrete paper-owned observations—research question, method, result with conditions, or limitation—in the assistant content; do not emit only a plan such as 'I will continue'. This observation rule supplies an auditable reasoning trace. Never invent a paper ID, number, comparison, or citation. Cite only [P01]-style IDs listed in CORPUS.md. After reading the selected paper set, stop calling tools and return the requested stage artifact as non-empty text; the harness persists it."
    )
}

fn render_stage_prompt(
    stage: &Stage,
    manifest: &StageManifest,
    papers: &[Paper],
    demo: bool,
) -> String {
    let ids = papers
        .iter()
        .map(|paper| paper.id.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    if demo {
        return format!(
            "TASK {} — {}\n\nAvailable papers: {}\n\n{}",
            stage.id, stage.name, ids, stage.task
        );
    }
    let constraints = manifest
        .shared_constraints
        .iter()
        .map(|value| format!("- {value}"))
        .collect::<Vec<_>>()
        .join("\n");
    let checkpoint = stage
        .checkpoint_requirements
        .iter()
        .map(|value| format!("- {value}"))
        .collect::<Vec<_>>()
        .join("\n");
    let ordinal = stage
        .id
        .strip_prefix('S')
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or_default();
    format!(
        "STAGE {} — {}\n\nPapers: {}\nCitation format: {}\nOutput artifact: {}\n\nShared constraints:\n{}\n\nCheckpoint requirements:\n{}\n\nTask:\n{}",
        ordinal,
        stage.name,
        ids,
        serde_json::to_string(&manifest.citation_format).unwrap_or_default(),
        stage.artifact_path,
        constraints,
        checkpoint,
        stage.task
    )
}

fn parse_tool_result(value: &str) -> Value {
    serde_json::from_str(value).unwrap_or_else(|_| Value::String(value.to_string()))
}

fn prompt_phase(prompt: &str) -> &'static str {
    if prompt.contains("SCHEMA: artifacttrace.prism.path_aware_extractor.v4") {
        "facet_extractor_v4"
    } else if prompt.contains("SCHEMA: artifacttrace.prism.extractor.v2") {
        "facet_extractor_v2"
    } else {
        "base_summary"
    }
}

fn audit_protocol_response(prompt: &str, response: &str) -> Option<Value> {
    if !prompt_phase(prompt).starts_with("facet_extractor_") {
        return None;
    }
    serde_json::from_str(response).ok()
}

fn protocol_counts(response: Option<&Value>) -> (Option<usize>, Option<usize>) {
    let Some(facets) = response
        .and_then(|value| value.get("facets"))
        .and_then(Value::as_array)
    else {
        return (None, None);
    };
    let dependencies = facets
        .iter()
        .map(|facet| {
            facet
                .get("dependency_paths")
                .and_then(Value::as_array)
                .map_or(0, |paths| paths.len())
                + 1
        })
        .sum();
    (Some(facets.len()), Some(dependencies))
}

struct RecordingGenerator {
    condition: Condition,
    replicate: usize,
    inner: Arc<dyn SummaryGenerator>,
    records: Arc<Mutex<Vec<MemoryCallRecord>>>,
}

#[async_trait]
impl SummaryGenerator for RecordingGenerator {
    async fn generate(&self, prompt: &str) -> artifacttrace_file_memory::Result<String> {
        let ordinal = self.records.lock().expect("memory audit lock").len() + 1;
        let started = Instant::now();
        let result = self.inner.generate(prompt).await;
        let (response_sha256, error) = match &result {
            Ok(value) => (Some(sha256(value.as_bytes())), None),
            Err(error) => (None, Some(error.to_string())),
        };
        let response = result
            .as_ref()
            .ok()
            .and_then(|text| audit_protocol_response(prompt, text));
        let (facet_count, dependency_count) = protocol_counts(response.as_ref());
        self.records
            .lock()
            .expect("memory audit lock")
            .push(MemoryCallRecord {
                schema: MEMORY_CALL_SCHEMA,
                condition: self.condition.as_str().into(),
                replicate: self.replicate,
                ordinal,
                phase: prompt_phase(prompt).into(),
                task_id: None,
                model: "fake-memory".into(),
                max_tokens: Some(MEMORY_PROVIDER_COMPAT_MAX_TOKENS as usize),
                prompt_chars: prompt.chars().count(),
                response_chars: result.as_ref().ok().map(|value| value.chars().count()),
                prompt_sha256: sha256(prompt.as_bytes()),
                response_sha256,
                finish_reason: None,
                response,
                error: error.clone(),
                input_tokens: None,
                output_tokens: None,
                reasoning_tokens: None,
                duration_ms: started.elapsed().as_millis(),
                outcome: if error.is_some() { "error" } else { "success" }.into(),
                facet_count,
                dependency_count,
            });
        result
    }
}

struct LiveRecordingGenerator {
    condition: Condition,
    replicate: usize,
    base_url: String,
    model: String,
    api_key: String,
    records: Arc<Mutex<Vec<MemoryCallRecord>>>,
}

#[async_trait]
impl SummaryGenerator for LiveRecordingGenerator {
    async fn generate(&self, prompt: &str) -> artifacttrace_file_memory::Result<String> {
        let ordinal = self.records.lock().expect("memory audit lock").len() + 1;
        let started = Instant::now();
        let provider = OpenAiProvider::new(
            self.base_url.clone(),
            self.api_key.clone(),
            self.model.clone(),
        )
        .with_max_tokens(Some(MEMORY_PROVIDER_COMPAT_MAX_TOKENS));
        let provider_result = provider.respond(&[ChatMessage::user(prompt)], &[]).await;
        let (
            value,
            response_chars,
            response_sha256,
            finish_reason,
            response,
            error,
            input_tokens,
            output_tokens,
            reasoning_tokens,
            outcome,
        ) = match provider_result {
            Ok(raw) => {
                let usage = raw.token_usage.clone();
                let finish_reason = raw.finish_reason.clone();
                let partial = raw.as_text().map(str::to_string);
                let response_chars = partial.as_ref().map(|text| text.chars().count());
                let response_sha256 = partial.as_ref().map(|text| sha256(text.as_bytes()));
                match artifacttrace_file_memory::response_text(&raw) {
                    Ok(text) => (
                        Ok(text.clone()),
                        response_chars,
                        response_sha256,
                        finish_reason,
                        audit_protocol_response(prompt, &text),
                        None,
                        usage.as_ref().map(|value| value.input),
                        usage.as_ref().map(|value| value.output),
                        usage.as_ref().and_then(|value| value.reasoning),
                        "success".to_string(),
                    ),
                    Err(error) => {
                        let outcome = match finish_reason.as_deref() {
                            Some("length") => "truncated_rejected",
                            Some("content_filter") => "content_filtered",
                            _ => "error",
                        };
                        let message = error.to_string();
                        (
                            Err(error),
                            response_chars,
                            response_sha256,
                            finish_reason,
                            None,
                            Some(message),
                            usage.as_ref().map(|value| value.input),
                            usage.as_ref().map(|value| value.output),
                            usage.as_ref().and_then(|value| value.reasoning),
                            outcome.to_string(),
                        )
                    }
                }
            }
            Err(error) => {
                let error = match error {
                    LlmError::EmptyResponse => FileMemoryError::EmptyResponse,
                    error => FileMemoryError::Llm(error.to_string()),
                };
                let message = error.to_string();
                (
                    Err(error),
                    None,
                    None,
                    None,
                    None,
                    Some(message),
                    None,
                    None,
                    None,
                    "error".to_string(),
                )
            }
        };
        let (facet_count, dependency_count) = protocol_counts(response.as_ref());
        self.records
            .lock()
            .expect("memory audit lock")
            .push(MemoryCallRecord {
                schema: MEMORY_CALL_SCHEMA,
                condition: self.condition.as_str().into(),
                replicate: self.replicate,
                ordinal,
                phase: prompt_phase(prompt).into(),
                task_id: None,
                model: self.model.clone(),
                max_tokens: Some(MEMORY_PROVIDER_COMPAT_MAX_TOKENS as usize),
                prompt_chars: prompt.chars().count(),
                response_chars,
                prompt_sha256: sha256(prompt.as_bytes()),
                response_sha256,
                finish_reason,
                response,
                error: error.clone(),
                input_tokens,
                output_tokens,
                reasoning_tokens,
                duration_ms: started.elapsed().as_millis(),
                outcome,
                facet_count,
                dependency_count,
            });
        value
    }
}

struct FakeMemoryGenerator;

#[async_trait]
impl SummaryGenerator for FakeMemoryGenerator {
    async fn generate(&self, prompt: &str) -> artifacttrace_file_memory::Result<String> {
        if prompt.contains("SCHEMA: artifacttrace.prism.path_aware_extractor.v4") {
            return Ok(json!({
                "schema": "artifacttrace.prism.path_aware_extractor.v4",
                "facets": []
            })
            .to_string());
        }
        if prompt.contains("SCHEMA: artifacttrace.prism.extractor.v2") {
            return Ok(json!({
                "schema": "artifacttrace.prism.extractor.v2",
                "primary_path": null,
                "facets": []
            })
            .to_string());
        }
        if prompt.contains("You are building persistent file memory") {
            return Ok("Deterministic literature summary for the frozen paper.".into());
        }
        Ok("Deterministic literature summary for the frozen paper.".into())
    }
}

#[derive(Default)]
struct FakeAgentProvider;

impl FakeAgentProvider {
    fn next(&self, messages: &[ChatMessage], tools: &[ToolDefinition]) -> LlmResponse {
        let has_tool_result = messages.iter().any(|message| message.role == "tool");
        if has_tool_result {
            return LlmResponse::text_with_usage(
                "The deterministic stage artifact records a source-grounded observation about the frozen primary paper and attributes it to [P01] for the file-memory contract test.",
                40,
                20,
            );
        }
        let user = messages
            .iter()
            .rev()
            .find(|message| message.role == "user")
            .and_then(|message| message.content.as_deref())
            .unwrap_or_default();
        let first_stage = user.contains("STAGE 1") || user.contains("TASK D01");
        let has_summary = tools.iter().any(|tool| tool.name == "read_summary");
        let name = if has_summary && !first_stage {
            "read_summary"
        } else {
            "read_file"
        };
        LlmResponse::tool_calls_with_usage(
            vec![artifacttrace_llm::ToolCallRequest {
                id: format!("fake-{name}"),
                name: name.into(),
                arguments: json!({"path": "papers/P01.txt"}),
            }],
            Some(
                "I will inspect the frozen primary paper before producing this stage artifact."
                    .into(),
            ),
            30,
            10,
        )
    }
}

#[async_trait]
impl LlmProvider for FakeAgentProvider {
    async fn respond(
        &self,
        messages: &[ChatMessage],
        tools: &[ToolDefinition],
    ) -> artifacttrace_llm::Result<LlmResponse> {
        Ok(self.next(messages, tools))
    }

    async fn respond_stream(
        &self,
        messages: &[ChatMessage],
        tools: &[ToolDefinition],
    ) -> artifacttrace_llm::Result<Pin<Box<dyn futures::Stream<Item = LlmStreamChunk> + Send>>>
    {
        Ok(Box::pin(stream::iter([LlmStreamChunk::Done {
            response: self.next(messages, tools),
        }])))
    }

    fn model_name(&self) -> &str {
        "literature-memory-fake"
    }
}

fn export_memory_database(output: &Path) -> Result<()> {
    let database = output.join("file-memory.sqlite3");
    if !database.exists() {
        fs::write(
            output.join("memory_export.json"),
            b"{\n  \"enabled\": false\n}\n",
        )?;
        return Ok(());
    }
    let connection = rusqlite::Connection::open(&database)?;
    let summaries: i64 =
        connection.query_row("SELECT COUNT(*) FROM file_summaries", [], |row| row.get(0))?;
    let facets: i64 =
        connection.query_row("SELECT COUNT(*) FROM file_facets", [], |row| row.get(0))?;
    let dependencies: i64 =
        connection.query_row("SELECT COUNT(*) FROM facet_dependencies", [], |row| {
            row.get(0)
        })?;
    let mut statement = connection.prepare(
        "SELECT f.id,f.path,f.content_hash,f.facet,f.dependency_digest,f.run_id,f.agent,\
                d.ordinal,d.dependency_repo,d.dependency_path,d.dependency_content_hash,d.workspace_relative_path \
         FROM file_facets f JOIN facet_dependencies d ON d.facet_id=f.id \
         ORDER BY f.id,d.ordinal",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(json!({
            "facet_id": row.get::<_, i64>(0)?,
            "primary_path": row.get::<_, String>(1)?,
            "primary_content_hash": row.get::<_, String>(2)?,
            "facet": row.get::<_, String>(3)?,
            "dependency_digest": row.get::<_, String>(4)?,
            "run_id": row.get::<_, String>(5)?,
            "agent": row.get::<_, String>(6)?,
            "dependency": {
                "ordinal": row.get::<_, i64>(7)?,
                "repo": row.get::<_, String>(8)?,
                "path": row.get::<_, String>(9)?,
                "content_hash": row.get::<_, String>(10)?,
                "workspace_relative_path": row.get::<_, String>(11)?,
            }
        }))
    })?;
    let dependency_rows = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    fs::write(
        output.join("memory_export.json"),
        serde_json::to_vec_pretty(&json!({
            "enabled": true,
            "summaries": summaries,
            "facets": facets,
            "dependencies": dependencies,
            "facet_dependency_rows": dependency_rows
        }))?,
    )?;
    Ok(())
}

fn git_state() -> Result<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .context("runner is not nested below the repository root")?;
    let root = root.to_string_lossy();
    let head = std::process::Command::new("git")
        .args(["-C", &root, "rev-parse", "HEAD"])
        .output()?;
    if !head.status.success() {
        bail!("git rev-parse failed");
    }
    let diff = std::process::Command::new("git")
        .args(["-C", &root, "diff", "--binary", "HEAD"])
        .output()?;
    if !diff.status.success() {
        bail!("git diff failed");
    }
    let untracked = std::process::Command::new("git")
        .args([
            "-C",
            &root,
            "ls-files",
            "--others",
            "--exclude-standard",
            "-z",
        ])
        .output()?;
    if !untracked.status.success() {
        bail!("git ls-files failed");
    }
    let mut state = diff.stdout;
    let mut paths = untracked
        .stdout
        .split(|byte| *byte == 0)
        .filter(|value| !value.is_empty())
        .map(|value| String::from_utf8(value.to_vec()))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    paths.sort();
    for relative in paths {
        let bytes = fs::read(Path::new(root.as_ref()).join(&relative))?;
        state.extend_from_slice(b"\0UNTRACKED\0");
        state.extend_from_slice(relative.as_bytes());
        state.extend_from_slice(b"\0");
        state.extend_from_slice(sha256(&bytes).as_bytes());
    }
    Ok((
        String::from_utf8(head.stdout)?.trim().to_string(),
        sha256(&state),
    ))
}

fn write_jsonl<T: Serialize>(path: &Path, values: &[T]) -> Result<()> {
    let file = File::create(path)?;
    let mut writer = BufWriter::new(file);
    for value in values {
        serde_json::to_writer(&mut writer, value)?;
        writer.write_all(b"\n")?;
    }
    writer.flush()?;
    Ok(())
}

fn append_jsonl<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    let mut writer = BufWriter::new(file);
    serde_json::to_writer(&mut writer, value)?;
    writer.write_all(b"\n")?;
    writer.flush()?;
    Ok(())
}

fn safe_relative(value: &str) -> Result<PathBuf> {
    let path = Path::new(value);
    if path.is_absolute()
        || path
            .components()
            .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        bail!("path must be a plain relative path: {value}");
    }
    Ok(path.to_path_buf())
}

fn normalize_path(path: &Path) -> String {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn logical_lines(text: &str) -> usize {
    if text.is_empty() {
        0
    } else {
        text.lines().count()
    }
}

pub fn sha256(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

fn hash_file(path: &Path) -> Result<String> {
    Ok(sha256(&fs::read(path)?))
}

fn scan_output_for_secrets(output: &Path) -> Result<()> {
    let forbidden = [
        "Authorization: Bearer".to_string(),
        ["201598564", "6858592292"].concat(),
        ["195834549", "5223689306"].concat(),
    ];
    for entry in walk_files(output)? {
        if entry.extension().and_then(|value| value.to_str()) == Some("sqlite3") {
            continue;
        }
        let bytes = fs::read(&entry)?;
        let text = String::from_utf8_lossy(&bytes);
        if forbidden.iter().any(|needle| text.contains(needle)) {
            bail!("secret-like content found in {}", entry.display());
        }
    }
    Ok(())
}

fn walk_files(root: &Path) -> Result<Vec<PathBuf>> {
    let mut pending = vec![root.to_path_buf()];
    let mut files = Vec::new();
    while let Some(path) = pending.pop() {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                pending.push(entry.path());
            } else {
                files.push(entry.path());
            }
        }
    }
    Ok(files)
}

pub fn latin_square_order(replicate: usize) -> [Condition; 3] {
    const ORDERS: [[Condition; 3]; 3] = [
        [Condition::Off, Condition::Summary, Condition::Prism],
        [Condition::Summary, Condition::Prism, Condition::Off],
        [Condition::Prism, Condition::Off, Condition::Summary],
    ];
    ORDERS[(replicate.saturating_sub(1)) % ORDERS.len()]
}

pub fn stable_config(condition: Condition) -> BTreeMap<&'static str, Value> {
    BTreeMap::from([
        ("enabled", json!(condition.memory_enabled())),
        ("facets", json!(condition.facets_enabled())),
        ("profile", json!("literature")),
        ("reasoning_effort", Value::Null),
        (
            "memory_provider_compat_max_tokens",
            condition
                .memory_enabled()
                .then_some(json!(MEMORY_PROVIDER_COMPAT_MAX_TOKENS))
                .unwrap_or(Value::Null),
        ),
        ("max_facets", json!(8)),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latin_square_is_balanced() {
        assert_eq!(latin_square_order(1)[0], Condition::Off);
        assert_eq!(latin_square_order(2)[0], Condition::Summary);
        assert_eq!(latin_square_order(3)[0], Condition::Prism);
        assert_eq!(latin_square_order(4), latin_square_order(1));
    }

    #[test]
    fn stable_condition_config_matches_contract() {
        assert_eq!(stable_config(Condition::Off)["enabled"], false);
        assert_eq!(stable_config(Condition::Summary)["facets"], false);
        assert_eq!(stable_config(Condition::Prism)["facets"], true);
        assert_eq!(
            stable_config(Condition::Prism)["reasoning_effort"],
            Value::Null
        );
    }

    #[test]
    fn manifest_validation_keeps_six_stage_chain_and_requires_ten_task_demo() {
        let corpus = CorpusManifest {
            schema_version: 1,
            corpus_id: "literature-memory-v1".into(),
            papers: vec![paper("P01"), paper("P04"), paper("P07")],
        };
        let make_stages = |chain_id: &str, prefix: &str, count: usize| StageManifest {
            schema_version: 1,
            chain_id: chain_id.into(),
            citation_format: json!({}),
            shared_constraints: vec![],
            stages: (1..=count)
                .map(|index| Stage {
                    id: format!("{prefix}{index:02}"),
                    name: format!("task-{index}"),
                    task: "non-empty task".into(),
                    artifact_path: format!("artifacts/{prefix}{index:02}.md"),
                    checkpoint_requirements: vec![],
                })
                .collect(),
        };
        assert!(validate_manifests(&corpus, &make_stages("literature-writing-v1", "S", 6)).is_ok());
        assert!(validate_manifests(&corpus, &make_stages("longitudinal-demo-v1", "D", 10)).is_ok());
        assert!(validate_manifests(&corpus, &make_stages("longitudinal-demo-v1", "D", 5)).is_err());
    }

    #[test]
    fn demo_prompts_are_condition_neutral_and_exact_ids_are_selected() {
        let papers = vec![paper("P01"), paper("P02"), paper("P04"), paper("P07")];
        let ids = vec!["P01".to_string(), "P04".to_string(), "P07".to_string()];
        let selected = select_papers(&papers, None, Some(&ids)).unwrap();
        assert_eq!(
            selected
                .iter()
                .map(|value| value.id.as_str())
                .collect::<Vec<_>>(),
            ids
        );
        let prompt = system_prompt(true, &selected);
        assert!(!prompt.contains("read_summary"));
        assert!(!prompt.contains("condition"));
        assert!(prompt.contains("P01, P04, P07"));
    }

    #[test]
    fn exact_ids_and_limit_are_mutually_exclusive() {
        let papers = vec![paper("P01"), paper("P04")];
        assert!(select_papers(&papers, Some(1), Some(&["P04".into()])).is_err());
        assert!(select_papers(&papers, None, Some(&["P99".into()])).is_err());
    }

    fn paper(id: &str) -> Paper {
        Paper {
            id: id.into(),
            text_path: format!("texts/{id}.txt"),
            text_sha256: "0".repeat(64),
            text_bytes: 1,
            text_lines: 1,
        }
    }

    #[test]
    fn extractor_attribution_counts_facets_and_dependencies() {
        let prompt = "SCHEMA: artifacttrace.prism.extractor.v2";
        let response = json!({
            "schema": "artifacttrace.prism.extractor.v2",
            "primary_path": "papers/P01.txt",
            "facets": [
                {"text":"first durable observation", "dependency_paths":[]},
                {"text":"second durable observation", "dependency_paths":["papers/P02.txt"]}
            ]
        });
        assert_eq!(prompt_phase(prompt), "facet_extractor_v2");
        assert_eq!(protocol_counts(Some(&response)), (Some(2), Some(3)));
        assert_eq!(
            prompt_phase("SCHEMA: artifacttrace.prism.path_aware_extractor.v4"),
            "facet_extractor_v4"
        );
    }

    #[tokio::test]
    async fn fake_recording_keeps_missing_usage_unknown() {
        let records = Arc::new(Mutex::new(Vec::new()));
        let generator = RecordingGenerator {
            condition: Condition::Prism,
            replicate: 1,
            inner: Arc::new(FakeMemoryGenerator),
            records: records.clone(),
        };
        generator
            .generate("SCHEMA: artifacttrace.prism.extractor.v2")
            .await
            .unwrap();
        let records = records.lock().unwrap();
        assert_eq!(records[0].input_tokens, None);
        assert_eq!(records[0].output_tokens, None);
        assert_eq!(records[0].facet_count, Some(0));
        assert_eq!(records[0].dependency_count, Some(0));
    }

    #[test]
    fn rejected_finish_reasons_preserve_provider_metadata() {
        for (reason, expected_outcome) in [
            ("length", "truncated_rejected"),
            ("content_filter", "content_filtered"),
        ] {
            let mut response = LlmResponse::text_with_usage("partial response", 17, 23);
            response.finish_reason = Some(reason.into());
            let usage = response.token_usage.clone();
            let finish_reason = response.finish_reason.clone();
            let partial = response.as_text().unwrap();
            let error = artifacttrace_file_memory::response_text(&response).unwrap_err();
            let outcome = match finish_reason.as_deref() {
                Some("length") => "truncated_rejected",
                Some("content_filter") => "content_filtered",
                _ => "error",
            };
            assert!(error.to_string().contains(reason));
            assert_eq!(usage.as_ref().map(|value| value.input), Some(17));
            assert_eq!(usage.as_ref().map(|value| value.output), Some(23));
            assert_eq!(finish_reason.as_deref(), Some(reason));
            assert_eq!(partial.chars().count(), 16);
            assert_eq!(outcome, expected_outcome);
        }
    }

    #[test]
    fn rejects_unsafe_relative_paths() {
        assert!(safe_relative("papers/P01.txt").is_ok());
        assert!(safe_relative("../secret").is_err());
        assert!(safe_relative("/tmp/secret").is_err());
    }
}
