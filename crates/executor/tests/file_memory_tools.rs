use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime};

use artifacttrace_core::{ToolCallStatus, ToolPermissionMode, ToolPermissions};
use artifacttrace_executor::{
    register_builtin_tools, AgenticLoop, ChatMessage, LoopConfig, LoopOutcome, RunExecutor,
    RunExecutorConfig, RunnerContext, ToolContext, ToolRegistry,
};
use artifacttrace_file_memory::{
    FileMemoryConfig, FileMemoryError, FileMemoryService, Result, SummaryGenerator, SummarySource,
};
use artifacttrace_llm::{
    LlmProvider, LlmResponse, LlmStreamChunk, TokenUsage, ToolCallRequest, ToolDefinition,
};
use async_trait::async_trait;
use futures::stream;
use tempfile::TempDir;

struct FakeGenerator {
    calls: AtomicUsize,
    fail: bool,
    prompts: Mutex<Vec<String>>,
}

impl FakeGenerator {
    fn prompt_count(&self, marker: &str) -> usize {
        self.prompts
            .lock()
            .unwrap()
            .iter()
            .filter(|prompt| prompt.contains(marker))
            .count()
    }

    fn facet_prompts(&self) -> Vec<String> {
        self.prompts
            .lock()
            .unwrap()
            .iter()
            .filter(|prompt| prompt.contains("artifacttrace.prism.path_aware_extractor.v4"))
            .cloned()
            .collect()
    }
}

#[async_trait]
impl SummaryGenerator for FakeGenerator {
    async fn generate(&self, prompt: &str) -> Result<String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.prompts.lock().unwrap().push(prompt.to_string());
        if self.fail {
            Err(FileMemoryError::Llm("intentional test failure".into()))
        } else if prompt.contains("artifacttrace.prism.path_aware_extractor.v4") {
            let paths = prompt
                .split("RECENT FILE PATH ALLOWLIST:\n")
                .nth(1)
                .and_then(|section| section.split("\n\nOBSERVATION:").next())
                .into_iter()
                .flat_map(str::lines)
                .filter_map(|line| line.strip_prefix("- "))
                .collect::<Vec<_>>();
            let primary = paths.first().copied().unwrap_or("sample.txt");
            let dependencies = paths.iter().skip(1).take(2).copied().collect::<Vec<_>>();
            Ok(serde_json::json!({
                "schema": "artifacttrace.prism.path_aware_extractor.v4",
                "facets": [{
                    "primary_path": primary,
                    "text": format!("`{primary}` carries the durable behavior observed by the agent."),
                    "dependency_paths": dependencies,
                }]
            }).to_string())
        } else {
            Ok("concise fake summary".into())
        }
    }
}

async fn service(temp: &TempDir, generator: Arc<FakeGenerator>) -> Arc<FileMemoryService> {
    let mut config = FileMemoryConfig::default();
    config.enabled = true;
    config.facets = false;
    config.model = "test/summary".into();
    service_with_config(temp, generator, config).await
}

async fn facet_service(
    temp: &TempDir,
    generator: Arc<FakeGenerator>,
    _observation_min: usize,
) -> Arc<FileMemoryService> {
    let mut config = FileMemoryConfig::default();
    config.enabled = true;
    config.facets = true;
    config.model = "test/summary".into();
    service_with_config(temp, generator, config).await
}

async fn service_with_config(
    temp: &TempDir,
    generator: Arc<FakeGenerator>,
    config: FileMemoryConfig,
) -> Arc<FileMemoryService> {
    Arc::new(
        FileMemoryService::new(
            temp.path(),
            temp.path().join(".at/file-memory.sqlite3"),
            config,
            generator,
        )
        .await
        .unwrap(),
    )
}

fn context(temp: &TempDir) -> Arc<ToolContext> {
    Arc::new(ToolContext {
        id: "test_context".into(),
        tool_call_id: "test_call".into(),
        tool_name: "test_tool".into(),
        status: Mutex::new(ToolCallStatus::Running),
        start_time: Instant::now(),
        start_timestamp_ms: SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64,
        cancel_flag: Arc::new(AtomicBool::new(false)),
        switch_to_background_flag: Arc::new(AtomicBool::new(false)),
        cancel_callback: None,
        pid: Mutex::new(None),
        output_head: Mutex::new(String::new()),
        output_tail: Mutex::new(VecDeque::new()),
        total_output_bytes: Mutex::new(0),
        error: Mutex::new(None),
        result: Mutex::new(None),
        input_file_refs: Mutex::new(Vec::new()),
        output_file_refs: Mutex::new(Vec::new()),
        modified_file_refs: Mutex::new(Vec::new()),
        command: None,
        arguments: None,
        permit: None,
        run_id: "test_run".into(),
        agent_id: "test_agent".into(),
        task_id: None,
        workspace_root: temp.path().to_path_buf(),
        task_dir: None,
        depth: 0,
        max_agent_depth: 4,
        root_run_id: None,
        history_mode: None,
        ui_context: None,
        mode: None,
        injection_plan: None,
        event_callback: None,
        persistent: false,
        persistent_name: None,
        source_type: artifacttrace_executor::ProcessSourceType::Shell,
    })
}

fn result(ctx: &ToolContext) -> serde_json::Value {
    ctx.result.lock().unwrap().clone().unwrap()
}

struct FakeProvider {
    responses: Mutex<VecDeque<LlmResponse>>,
}

impl FakeProvider {
    fn new(responses: Vec<LlmResponse>) -> Self {
        Self {
            responses: Mutex::new(responses.into()),
        }
    }
}

#[async_trait]
impl LlmProvider for FakeProvider {
    async fn respond(
        &self,
        _messages: &[ChatMessage],
        _tools: &[ToolDefinition],
    ) -> artifacttrace_llm::Result<LlmResponse> {
        self.responses
            .lock()
            .unwrap()
            .pop_front()
            .ok_or_else(|| artifacttrace_llm::LlmError::EmptyResponse)
    }

    async fn respond_stream(
        &self,
        _messages: &[ChatMessage],
        _tools: &[ToolDefinition],
    ) -> artifacttrace_llm::Result<
        std::pin::Pin<Box<dyn futures::Stream<Item = LlmStreamChunk> + Send>>,
    > {
        let response = self
            .responses
            .lock()
            .unwrap()
            .pop_front()
            .ok_or_else(|| artifacttrace_llm::LlmError::EmptyResponse)?;
        Ok(Box::pin(stream::iter([LlmStreamChunk::Done { response }])))
    }

    fn model_name(&self) -> &str {
        "fake-provider"
    }
}

struct PendingProvider;

#[async_trait]
impl LlmProvider for PendingProvider {
    async fn respond(
        &self,
        _messages: &[ChatMessage],
        _tools: &[ToolDefinition],
    ) -> artifacttrace_llm::Result<LlmResponse> {
        futures::future::pending().await
    }

    async fn respond_stream(
        &self,
        _messages: &[ChatMessage],
        _tools: &[ToolDefinition],
    ) -> artifacttrace_llm::Result<
        std::pin::Pin<Box<dyn futures::Stream<Item = LlmStreamChunk> + Send>>,
    > {
        futures::future::pending().await
    }

    fn model_name(&self) -> &str {
        "pending-provider"
    }
}

struct StreamProvider {
    streams: Mutex<VecDeque<Vec<LlmStreamChunk>>>,
}

impl StreamProvider {
    fn new(streams: Vec<Vec<LlmStreamChunk>>) -> Self {
        Self {
            streams: Mutex::new(streams.into()),
        }
    }
}

#[async_trait]
impl LlmProvider for StreamProvider {
    async fn respond(
        &self,
        _messages: &[ChatMessage],
        _tools: &[ToolDefinition],
    ) -> artifacttrace_llm::Result<LlmResponse> {
        Err(artifacttrace_llm::LlmError::EmptyResponse)
    }

    async fn respond_stream(
        &self,
        _messages: &[ChatMessage],
        _tools: &[ToolDefinition],
    ) -> artifacttrace_llm::Result<
        std::pin::Pin<Box<dyn futures::Stream<Item = LlmStreamChunk> + Send>>,
    > {
        let chunks = self
            .streams
            .lock()
            .unwrap()
            .pop_front()
            .ok_or(artifacttrace_llm::LlmError::EmptyResponse)?;
        Ok(Box::pin(stream::iter(chunks)))
    }

    fn model_name(&self) -> &str {
        "stream-provider"
    }
}

fn read_call(id: &str) -> ToolCallRequest {
    read_path_call(id, "sample.txt")
}

fn read_path_call(id: &str, path: &str) -> ToolCallRequest {
    ToolCallRequest {
        id: id.into(),
        name: "read_file".into(),
        arguments: serde_json::json!({"path": path}),
    }
}

fn summary_call(id: &str) -> ToolCallRequest {
    ToolCallRequest {
        id: id.into(),
        name: "read_summary".into(),
        arguments: serde_json::json!({"path": "sample.txt"}),
    }
}

fn loop_config(max_iterations: usize) -> LoopConfig {
    LoopConfig {
        max_iterations,
        ..Default::default()
    }
}

fn runner_context(temp: &TempDir, run_id: &str) -> RunnerContext {
    RunnerContext::new(run_id, "test_agent", temp.path().to_path_buf())
        .with_task_dir(temp.path().to_path_buf())
}

fn agentic_loop(
    responses: Vec<LlmResponse>,
    memory: Arc<FileMemoryService>,
    max_iterations: usize,
) -> AgenticLoop {
    let registry = Arc::new(ToolRegistry::new());
    register_builtin_tools(&registry, Some(memory.clone()));
    AgenticLoop::new(Arc::new(FakeProvider::new(responses)), registry)
        .with_file_memory(Some(memory))
        .with_config(loop_config(max_iterations))
}

fn generator(fail: bool) -> Arc<FakeGenerator> {
    Arc::new(FakeGenerator {
        calls: AtomicUsize::new(0),
        fail,
        prompts: Mutex::new(Vec::new()),
    })
}

async fn wait_for_call(generator: &FakeGenerator) {
    tokio::time::timeout(std::time::Duration::from_secs(1), async {
        while generator.calls.load(Ordering::SeqCst) == 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("file-memory hook did not invoke the generator");
}

fn completed_usage(events: &Mutex<Vec<(String, String)>>) -> serde_json::Value {
    let events = events.lock().unwrap();
    let (_, payload) = events
        .iter()
        .find(|(name, _)| name == "model_call_completed")
        .expect("model_call_completed event");
    serde_json::from_str::<serde_json::Value>(payload).unwrap()["token_usage"].clone()
}

#[tokio::test]
async fn text_stream_aggregation_preserves_reasoning_in_current_trace() {
    let temp = TempDir::new().unwrap();
    let usage = TokenUsage {
        input: 11,
        output: 7,
        reasoning: Some(5),
    };
    let provider = StreamProvider::new(vec![vec![
        LlmStreamChunk::TextDelta("hello ".into()),
        LlmStreamChunk::TextDelta("world".into()),
        LlmStreamChunk::Done {
            response: LlmResponse::text_with_token_usage("", usage),
        },
    ]]);
    let events = Arc::new(Mutex::new(Vec::new()));
    let captured = events.clone();
    let runner = AgenticLoop::new(Arc::new(provider), Arc::new(ToolRegistry::new()))
        .with_config(loop_config(1))
        .with_event_callback(Box::new(move |name, payload| {
            captured
                .lock()
                .unwrap()
                .push((name.to_string(), payload.to_string()));
        }));

    let summary = runner
        .run_with_messages(
            vec![ChatMessage::user("say hello")],
            &runner_context(&temp, "text-stream"),
        )
        .await
        .unwrap();

    assert!(matches!(summary.outcome, LoopOutcome::Response(ref text) if text == "hello world"));
    assert_eq!(summary.total_input_tokens, 11);
    assert_eq!(summary.total_output_tokens, 7);
    assert_eq!(
        completed_usage(&events),
        serde_json::json!({"input": 11, "output": 7, "reasoning": 5})
    );
}

#[tokio::test]
async fn tool_call_stream_aggregation_preserves_reasoning_in_history_trace() {
    let temp = TempDir::new().unwrap();
    tokio::fs::write(temp.path().join("sample.txt"), "contents")
        .await
        .unwrap();
    let usage = TokenUsage {
        input: 13,
        output: 9,
        reasoning: Some(6),
    };
    let provider = StreamProvider::new(vec![vec![
        LlmStreamChunk::TextDelta("checking".into()),
        LlmStreamChunk::ToolCallDelta {
            id: "provider-call-1".into(),
            name: "read_file".into(),
            arguments_delta: r#"{"path":"sample.txt"}"#.into(),
        },
        LlmStreamChunk::Done {
            response: LlmResponse::text_with_token_usage("", usage),
        },
    ]]);
    let registry = Arc::new(ToolRegistry::new());
    register_builtin_tools(&registry, None);
    let events = Arc::new(Mutex::new(Vec::new()));
    let captured = events.clone();
    let runner = AgenticLoop::new(Arc::new(provider), registry)
        .with_config(loop_config(1))
        .with_event_callback(Box::new(move |name, payload| {
            captured
                .lock()
                .unwrap()
                .push((name.to_string(), payload.to_string()));
        }));

    let summary = runner
        .run_with_history(
            "system",
            "read the file",
            Vec::new(),
            &runner_context(&temp, "tool-stream"),
        )
        .await
        .unwrap();

    assert_eq!(summary.tool_steps.len(), 1);
    assert_eq!(summary.total_input_tokens, 13);
    assert_eq!(summary.total_output_tokens, 9);
    assert_eq!(
        completed_usage(&events),
        serde_json::json!({"input": 13, "output": 9, "reasoning": 6})
    );
}

#[tokio::test]
async fn registry_and_read_hook_follow_on_off_state() {
    let temp = TempDir::new().unwrap();
    let file = temp.path().join("sample.txt");
    tokio::fs::write(&file, "file memory input").await.unwrap();

    let off = Arc::new(ToolRegistry::new());
    register_builtin_tools(&off, None);
    assert!(off.has("read_file").await);
    assert!(!off.has("read_summary").await);
    assert!(!off
        .get("read_file")
        .await
        .unwrap()
        .description()
        .contains("read_summary"));
    let off_ctx = context(&temp);
    off.get("read_file")
        .await
        .unwrap()
        .execute(
            serde_json::json!({"path": "sample.txt"}),
            Arc::clone(&off_ctx),
        )
        .await;
    assert_eq!(result(&off_ctx)["content"], "file memory input");

    let generator = Arc::new(FakeGenerator {
        calls: AtomicUsize::new(0),
        fail: false,
        prompts: Mutex::new(Vec::new()),
    });
    let memory = service(&temp, generator.clone()).await;
    let on = Arc::new(ToolRegistry::new());
    register_builtin_tools(&on, Some(memory.clone()));
    assert!(on.has("read_summary").await);
    assert!(on
        .get("read_file")
        .await
        .unwrap()
        .description()
        .contains("read_summary"));
    let on_ctx = context(&temp);
    on.get("read_file")
        .await
        .unwrap()
        .execute(serde_json::json!({"path": "sample.txt"}), on_ctx)
        .await;
    wait_for_call(&generator).await;
    memory.wait_idle().await;
    assert_eq!(generator.calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        memory
            .get_or_generate_summary(&file, "test_agent", "test_run")
            .await
            .unwrap()
            .source,
        SummarySource::Cache
    );
}

#[tokio::test]
async fn read_summary_returns_only_summary_metadata_and_respects_permissions() {
    let temp = TempDir::new().unwrap();
    tokio::fs::write(temp.path().join("sample.txt"), "secret full contents")
        .await
        .unwrap();
    let generator = Arc::new(FakeGenerator {
        calls: AtomicUsize::new(0),
        fail: false,
        prompts: Mutex::new(Vec::new()),
    });
    let memory = facet_service(&temp, generator.clone(), 20).await;
    let registry = Arc::new(ToolRegistry::new());
    register_builtin_tools(&registry, Some(memory.clone()));

    let mut permissions = ToolPermissions::default();
    permissions.mode = ToolPermissionMode::Whitelist;
    permissions.allowed = vec!["read_file".into()];
    assert!(!registry
        .filtered_definitions(&permissions)
        .await
        .iter()
        .any(|definition| definition.name == "read_summary"));
    permissions.allowed.push("read_summary".into());
    let definitions = registry.filtered_definitions(&permissions).await;
    let definition = definitions
        .iter()
        .find(|definition| definition.name == "read_summary")
        .expect("read_summary should be advertised");
    assert!(definition.description.contains("proactively"));
    assert!(definition.description.contains("earlier task or stage"));
    assert!(definition.description.contains("Recommended workflow"));
    assert!(definition.description.contains("precise verification"));
    assert!(definition.description.contains("read_file"));

    let ctx = context(&temp);
    registry
        .get("read_summary")
        .await
        .unwrap()
        .execute(serde_json::json!({"path": "sample.txt"}), Arc::clone(&ctx))
        .await;
    let output = result(&ctx);
    assert_eq!(output["path"], "sample.txt");
    assert_eq!(output["summary"], "concise fake summary");
    assert_eq!(output["source"], "generated");
    assert!(output.get("content").is_none());
    assert_eq!(generator.calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        memory.recent_reads(&ctx.run_id).await,
        vec![tokio::fs::canonicalize(temp.path().join("sample.txt"))
            .await
            .unwrap()]
    );

    memory.clear_run(&ctx.run_id).await;
    let cached_ctx = context(&temp);
    registry
        .get("read_summary")
        .await
        .unwrap()
        .execute(
            serde_json::json!({"path": "sample.txt"}),
            Arc::clone(&cached_ctx),
        )
        .await;
    assert_eq!(result(&cached_ctx)["source"], "cache");
    assert_eq!(generator.calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        memory.recent_reads(&cached_ctx.run_id).await,
        vec![tokio::fs::canonicalize(temp.path().join("sample.txt"))
            .await
            .unwrap()]
    );
}

#[tokio::test]
async fn fake_model_cannot_invoke_unadvertised_read_summary() {
    let temp = TempDir::new().unwrap();
    tokio::fs::write(temp.path().join("sample.txt"), "secret full contents")
        .await
        .unwrap();
    let generator = generator(false);
    let memory = service(&temp, generator.clone()).await;
    let runner = agentic_loop(
        vec![
            LlmResponse::tool_calls(vec![summary_call("summary-1")], None),
            LlmResponse::text("done"),
        ],
        memory,
        2,
    );
    let mut permissions = ToolPermissions::default();
    permissions.mode = ToolPermissionMode::Whitelist;
    permissions.allowed = vec!["read_file".into()];
    let ctx = runner_context(&temp, "permission-run").with_tool_permissions(permissions);

    let summary = runner
        .run_with_messages(vec![ChatMessage::user("inspect the file")], &ctx)
        .await
        .unwrap();
    assert!(matches!(summary.outcome, LoopOutcome::Response(_)));
    assert_eq!(generator.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn literature_repeat_read_always_returns_real_content() {
    let temp = TempDir::new().unwrap();
    tokio::fs::write(temp.path().join("paper.txt"), "paper evidence\n")
        .await
        .unwrap();
    let generator = generator(false);
    let mut config = FileMemoryConfig::default();
    config.enabled = true;
    config.facets = false;
    config.profile = artifacttrace_core::FileMemoryProfile::Literature;
    config.model = "test/summary".into();
    let memory = service_with_config(&temp, generator.clone(), config).await;
    let registry = Arc::new(ToolRegistry::new());
    register_builtin_tools(&registry, Some(memory.clone()));
    let tool = registry.get("read_file").await.unwrap();

    let first = context(&temp);
    tool.execute(serde_json::json!({"path": "paper.txt"}), first.clone())
        .await;
    memory.wait_idle().await;
    assert_eq!(result(&first)["content"], "paper evidence");

    let second = context(&temp);
    tool.execute(serde_json::json!({"path": "paper.txt"}), second.clone())
        .await;
    assert_eq!(result(&second)["content"], "paper evidence");
    assert!(tool.parameters_schema()["properties"]
        .get("force_full")
        .is_none());

    let ranged = context(&temp);
    tool.execute(
        serde_json::json!({"path": "paper.txt", "start_line": 1, "limit": 1}),
        ranged.clone(),
    )
    .await;
    assert_eq!(result(&ranged)["content"], "paper evidence");
}

#[tokio::test]
async fn read_tool_uses_returned_snapshot_for_memory() {
    struct BlockingGenerator {
        started: tokio::sync::Notify,
        release: tokio::sync::Notify,
        prompts: Mutex<Vec<String>>,
    }

    #[async_trait]
    impl SummaryGenerator for BlockingGenerator {
        async fn generate(&self, prompt: &str) -> Result<String> {
            self.prompts.lock().unwrap().push(prompt.to_string());
            self.started.notify_one();
            self.release.notified().await;
            Ok("snapshot summary".into())
        }
    }

    let temp = TempDir::new().unwrap();
    let file = temp.path().join("sample.txt");
    tokio::fs::write(&file, "old snapshot").await.unwrap();
    let generator = Arc::new(BlockingGenerator {
        started: tokio::sync::Notify::new(),
        release: tokio::sync::Notify::new(),
        prompts: Mutex::new(Vec::new()),
    });
    let mut config = FileMemoryConfig::default();
    config.enabled = true;
    config.facets = false;
    config.model = "test/summary".into();
    let memory = Arc::new(
        FileMemoryService::new(
            temp.path(),
            temp.path().join(".at/file-memory.sqlite3"),
            config,
            generator.clone(),
        )
        .await
        .unwrap(),
    );
    let registry = Arc::new(ToolRegistry::new());
    register_builtin_tools(&registry, Some(memory.clone()));
    let ctx = context(&temp);
    let read = {
        let tool = registry.get("read_file").await.unwrap();
        let ctx = ctx.clone();
        tokio::spawn(async move {
            tool.execute(serde_json::json!({"path": "sample.txt"}), ctx)
                .await;
        })
    };
    generator.started.notified().await;
    tokio::fs::write(&file, "new contents").await.unwrap();
    generator.release.notify_one();
    read.await.unwrap();
    memory.wait_idle().await;

    assert_eq!(result(&ctx)["content"], "old snapshot");
    let prompts = generator.prompts.lock().unwrap();
    assert!(prompts[0].contains("old snapshot"));
    assert!(!prompts[0].contains("new contents"));
}

#[tokio::test]
async fn run_with_messages_associates_read_with_next_observation_and_clears_run() {
    let temp = TempDir::new().unwrap();
    tokio::fs::write(temp.path().join("sample.txt"), "file memory input")
        .await
        .unwrap();
    let generator = generator(false);
    let memory = facet_service(&temp, generator.clone(), 20).await;
    let first_reasoning = "I will inspect sample.txt before drawing a conclusion.";
    let observation =
        "The `sample.txt` content establishes the durable invariant needed by future callers.";
    let runner = agentic_loop(
        vec![
            LlmResponse::tool_calls(vec![read_call("read-1")], Some(first_reasoning.into())),
            LlmResponse::text(observation),
        ],
        memory.clone(),
        2,
    );
    let ctx = runner_context(&temp, "messages-run");

    let summary = runner
        .run_with_messages(vec![ChatMessage::user("inspect the file")], &ctx)
        .await
        .unwrap();
    assert!(matches!(summary.outcome, LoopOutcome::Response(_)));
    memory.wait_idle().await;

    let facets = generator.facet_prompts();
    assert_eq!(facets.len(), 1);
    assert!(facets[0].contains(observation));
    assert!(!facets[0].contains(first_reasoning));
    assert!(memory.recent_reads(&ctx.run_id).await.is_empty());
}

#[tokio::test]
async fn dual_read_observation_is_filtered_when_second_file_changes() {
    let temp = TempDir::new().unwrap();
    let first = temp.path().join("sample.txt");
    let second = temp.path().join("second.txt");
    tokio::fs::write(&first, "first input").await.unwrap();
    tokio::fs::write(&second, "second input").await.unwrap();
    let generator = generator(false);
    let memory = facet_service(&temp, generator.clone(), 20).await;
    // Seed summaries outside the run so the executor run consumes exactly its
    // own two reads as a single dependency snapshot.
    memory
        .get_or_generate_summary(&first, "test_agent", "seed-a")
        .await
        .unwrap();
    memory
        .get_or_generate_summary(&second, "test_agent", "seed-b")
        .await
        .unwrap();
    memory.clear_run("seed-a").await;
    memory.clear_run("seed-b").await;
    let observation =
        "The `sample.txt` and `second.txt` contracts jointly establish a durable invariant.";
    let runner = agentic_loop(
        vec![
            LlmResponse::tool_calls(
                vec![
                    read_path_call("read-a", "sample.txt"),
                    read_path_call("read-b", "second.txt"),
                ],
                None,
            ),
            LlmResponse::text(observation),
        ],
        memory.clone(),
        2,
    );
    let ctx = runner_context(&temp, "dual-read-run");
    runner
        .run_with_messages(vec![ChatMessage::user("inspect both files")], &ctx)
        .await
        .unwrap();
    memory.wait_idle().await;

    let facets = generator.facet_prompts();
    assert_eq!(facets.len(), 1);
    assert!(facets[0].contains("- sample.txt\n- second.txt"));
    assert!(facets[0].contains("RECENT FILE PATH ALLOWLIST"));
    let before = memory
        .get_or_generate_summary(&first, "test_agent", "verify")
        .await
        .unwrap();
    assert!(matches!(
        before.source,
        SummarySource::Cache | SummarySource::Generated
    ));
    tokio::fs::write(&second, "changed dependency")
        .await
        .unwrap();
    let after = memory
        .get_or_generate_summary(&first, "test_agent", "verify")
        .await
        .unwrap();
    assert_eq!(after.summary, "concise fake summary");
}

#[tokio::test]
async fn run_with_history_accepts_short_nonblank_observation() {
    let temp = TempDir::new().unwrap();
    tokio::fs::write(temp.path().join("sample.txt"), "file memory input")
        .await
        .unwrap();
    let generator = generator(false);
    let memory = facet_service(&temp, generator.clone(), 40).await;
    let observation = "The `sample.txt` parser preserves a durable invariant for later callers.";
    let runner = agentic_loop(
        vec![
            LlmResponse::tool_calls(vec![read_call("read-1")], None),
            LlmResponse::tool_calls(vec![], Some("short".into())),
            LlmResponse::text(observation),
        ],
        memory.clone(),
        3,
    );
    let ctx = runner_context(&temp, "history-run");

    let summary = runner
        .run_with_history("system", "inspect the file", Vec::new(), &ctx)
        .await
        .unwrap();
    assert!(matches!(summary.outcome, LoopOutcome::Response(_)));
    memory.wait_idle().await;

    let facets = generator.facet_prompts();
    assert_eq!(facets.len(), 1);
    assert!(facets[0].contains("short"));
    assert!(!facets[0].contains(observation));
    assert!(memory.recent_reads(&ctx.run_id).await.is_empty());
}

#[tokio::test]
async fn max_iterations_clears_unconsumed_reads() {
    let temp = TempDir::new().unwrap();
    tokio::fs::write(temp.path().join("sample.txt"), "file memory input")
        .await
        .unwrap();
    let generator = generator(false);
    let memory = facet_service(&temp, generator.clone(), 20).await;
    let runner = agentic_loop(
        vec![LlmResponse::tool_calls(vec![read_call("read-1")], None)],
        memory.clone(),
        1,
    );
    let ctx = runner_context(&temp, "max-iterations-run");

    let summary = runner
        .run_with_messages(vec![ChatMessage::user("inspect the file")], &ctx)
        .await
        .unwrap();
    assert!(matches!(summary.outcome, LoopOutcome::MaxIterations));
    memory.wait_idle().await;

    assert_eq!(
        generator.prompt_count("artifacttrace.prism.path_aware_extractor.v4"),
        0
    );
    assert!(memory.recent_reads(&ctx.run_id).await.is_empty());
}

#[tokio::test]
async fn facets_disabled_adds_no_observation_work() {
    let temp = TempDir::new().unwrap();
    tokio::fs::write(temp.path().join("sample.txt"), "file memory input")
        .await
        .unwrap();
    let generator = generator(false);
    let memory = service(&temp, generator.clone()).await;
    let runner = agentic_loop(
        vec![
            LlmResponse::tool_calls(vec![read_call("read-1")], None),
            LlmResponse::text(
                "The `sample.txt` parser preserves a durable invariant for later callers.",
            ),
        ],
        memory.clone(),
        2,
    );
    let ctx = runner_context(&temp, "facets-disabled-run");

    runner
        .run_with_messages(vec![ChatMessage::user("inspect the file")], &ctx)
        .await
        .unwrap();
    memory.wait_idle().await;

    assert_eq!(
        generator.prompt_count("artifacttrace.prism.path_aware_extractor.v4"),
        0
    );
    assert!(memory.recent_reads(&ctx.run_id).await.is_empty());
}

#[tokio::test]
async fn cancelled_run_clears_unconsumed_reads() {
    let temp = TempDir::new().unwrap();
    tokio::fs::write(temp.path().join("sample.txt"), "file memory input")
        .await
        .unwrap();
    let generator = generator(false);
    let memory = facet_service(&temp, generator.clone(), 20).await;
    memory
        .record_read(
            temp.path().join("sample.txt"),
            "test_agent",
            "cancelled-run",
        )
        .await
        .unwrap();
    let cancelled = Arc::new(AtomicBool::new(true));
    let registry = Arc::new(ToolRegistry::new());
    register_builtin_tools(&registry, Some(memory.clone()));
    let runner = AgenticLoop::new(Arc::new(FakeProvider::new(Vec::new())), registry)
        .with_file_memory(Some(memory.clone()))
        .with_cancelled(Some(cancelled));
    let ctx = runner_context(&temp, "cancelled-run");

    let summary = runner
        .run_with_messages(vec![ChatMessage::user("inspect the file")], &ctx)
        .await
        .unwrap();
    assert!(matches!(summary.outcome, LoopOutcome::Stopped));
    memory.wait_idle().await;

    assert_eq!(
        generator.prompt_count("artifacttrace.prism.path_aware_extractor.v4"),
        0
    );
    assert!(memory.recent_reads(&ctx.run_id).await.is_empty());
}

#[tokio::test]
async fn llm_error_clears_unconsumed_reads() {
    let temp = TempDir::new().unwrap();
    tokio::fs::write(temp.path().join("sample.txt"), "file memory input")
        .await
        .unwrap();
    let generator = generator(false);
    let memory = facet_service(&temp, generator.clone(), 20).await;
    memory
        .record_read(temp.path().join("sample.txt"), "test_agent", "error-run")
        .await
        .unwrap();
    let runner = agentic_loop(Vec::new(), memory.clone(), 1);
    let ctx = runner_context(&temp, "error-run");

    assert!(runner
        .run_with_history("system", "inspect the file", Vec::new(), &ctx)
        .await
        .is_err());
    memory.wait_idle().await;

    assert_eq!(
        generator.prompt_count("artifacttrace.prism.path_aware_extractor.v4"),
        0
    );
    assert!(memory.recent_reads(&ctx.run_id).await.is_empty());
}

#[tokio::test]
async fn read_hook_failure_does_not_fail_read() {
    let temp = TempDir::new().unwrap();
    tokio::fs::write(temp.path().join("sample.txt"), "read succeeds")
        .await
        .unwrap();
    let generator = Arc::new(FakeGenerator {
        calls: AtomicUsize::new(0),
        fail: true,
        prompts: Mutex::new(Vec::new()),
    });
    let memory = service(&temp, generator.clone()).await;
    let registry = Arc::new(ToolRegistry::new());
    register_builtin_tools(&registry, Some(memory.clone()));
    let ctx = context(&temp);

    registry
        .get("read_file")
        .await
        .unwrap()
        .execute(serde_json::json!({"path": "sample.txt"}), Arc::clone(&ctx))
        .await;
    wait_for_call(&generator).await;
    memory.wait_idle().await;

    assert_eq!(*ctx.status.lock().unwrap(), ToolCallStatus::Completed);
    assert_eq!(result(&ctx)["content"], "read succeeds");
}

#[tokio::test]
async fn partial_read_preserves_original_evidence_line_numbers() {
    let temp = TempDir::new().unwrap();
    tokio::fs::write(
        temp.path().join("sample.txt"),
        "UNSEEN_FIRST\nVISIBLE_SECOND\nUNSEEN_THIRD",
    )
    .await
    .unwrap();
    let generator = generator(false);
    let memory = facet_service(&temp, generator.clone(), 20).await;
    let registry = Arc::new(ToolRegistry::new());
    register_builtin_tools(&registry, Some(memory.clone()));
    let ctx = context(&temp);

    registry
        .get("read_file")
        .await
        .unwrap()
        .execute(
            serde_json::json!({"path": "sample.txt", "start_line": 2, "limit": 1}),
            Arc::clone(&ctx),
        )
        .await;
    memory.wait_idle().await;
    memory
        .record_observation(
            "The visible second line establishes a sufficiently durable behavior for later work.",
            "test_agent",
            "test_run",
        )
        .await
        .unwrap();
    memory.wait_idle().await;

    let prompts = generator.prompts.lock().unwrap();
    let extractor = prompts
        .iter()
        .find(|prompt| prompt.contains("artifacttrace.prism.path_aware_extractor.v4"))
        .expect("extractor prompt");
    assert!(extractor.contains("- sample.txt"));
    assert!(!extractor.contains("VISIBLE_SECOND"));
    assert!(!extractor.contains("UNSEEN_FIRST"));
    assert!(!extractor.contains("UNSEEN_THIRD"));
    drop(prompts);

    let summary = memory
        .get_or_generate_summary(temp.path().join("sample.txt"), "test_agent", "audit")
        .await
        .unwrap();
    assert!(matches!(
        summary.source,
        SummarySource::Cache | SummarySource::Generated
    ));
    assert_eq!(
        generator.prompt_count("artifacttrace.prism.path_aware_extractor.v4"),
        1
    );
}

#[tokio::test]
async fn run_executor_timeout_clears_pending_file_memory_reads() {
    let temp = TempDir::new().unwrap();
    tokio::fs::write(temp.path().join("sample.txt"), "contents")
        .await
        .unwrap();
    let generator = Arc::new(FakeGenerator {
        calls: AtomicUsize::new(0),
        fail: false,
        prompts: Mutex::new(Vec::new()),
    });
    let memory = facet_service(&temp, generator, 0).await;
    memory
        .record_read(temp.path().join("sample.txt"), "test_agent", "timeout-run")
        .await
        .unwrap();
    memory.wait_idle().await;
    assert_eq!(memory.recent_reads("timeout-run").await.len(), 1);

    let executor = RunExecutor::new(Arc::new(PendingProvider), Arc::new(ToolRegistry::new()))
        .with_file_memory(Some(memory.clone()))
        .with_config(RunExecutorConfig {
            run_timeout: std::time::Duration::from_secs(1),
            ..Default::default()
        });
    let execute = executor.execute_with_messages(
        "timeout-run",
        "test-task",
        "test-agent",
        vec![ChatMessage::user("wait forever")],
        Some(temp.path().to_path_buf()),
        temp.path().to_path_buf(),
        ToolPermissions::default(),
        None,
        0,
        None,
        None,
        4,
        4,
        None,
        None,
        None,
        None,
        None,
        None,
        None,
    );
    let result = tokio::time::timeout(std::time::Duration::from_secs(30), execute)
        .await
        .expect("activity timeout should complete")
        .unwrap();

    assert_eq!(result.status, artifacttrace_core::RunStatus::Failed);
    assert!(result.error.unwrap().contains("Run timed out"));
    assert!(memory.recent_reads("timeout-run").await.is_empty());
}
