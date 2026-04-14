//! OpenAI Provider Streaming Tests
//!
//! Test 1 & 2: Simple tests with env vars
//!   OPENAI_BASE_URL="..." OPENAI_API_KEY="..." OPENAI_MODEL="..." \
//!   cargo test --package artifacttrace-llm --test openai_stream test_openai_stream -- --nocapture
//!
//! Test 3: Load request from JSON file
//!   OPENAI_API_KEY="..." \
//!   REQUEST_JSON="/path/to/request.json" \
//!   cargo test --package artifacttrace-llm --test openai_stream test_from_json -- --nocapture

use artifacttrace_llm::{ChatMessage, LlmProvider, LlmStreamChunk, ToolDefinition, ToolCallRequest};
use futures::StreamExt;

/// Request JSON format (matches OpenAI API)
#[derive(Debug, serde::Deserialize)]
struct RequestJson {
    model: String,
    messages: Vec<MessageJson>,
    #[serde(default)]
    tools: Vec<ToolJson>,
    #[serde(default)]
    stream: Option<bool>,
    #[serde(default)]
    stream_options: Option<StreamOptionsJson>,
}

#[derive(Debug, serde::Deserialize)]
struct MessageJson {
    role: String,
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    tool_calls: Option<Vec<ToolCallJson>>,
    #[serde(default)]
    tool_call_id: Option<String>,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
struct ToolCallJson {
    id: String,
    #[serde(rename = "type")]
    call_type: Option<String>,
    function: FunctionCallJson,
}

#[derive(Debug, serde::Deserialize)]
struct FunctionCallJson {
    name: String,
    arguments: String,
}

#[derive(Debug, serde::Deserialize)]
struct ToolJson {
    #[serde(rename = "type")]
    tool_type: String,
    function: ToolFunctionJson,
}

#[derive(Debug, serde::Deserialize)]
struct ToolFunctionJson {
    name: String,
    description: String,
    parameters: serde_json::Value,
}

#[derive(Debug, serde::Deserialize)]
struct StreamOptionsJson {
    include_usage: Option<bool>,
}

impl From<MessageJson> for ChatMessage {
    fn from(m: MessageJson) -> Self {
        ChatMessage {
            role: m.role,
            content: m.content,
            tool_calls: m.tool_calls.map(|tcs| {
                tcs.into_iter().map(|tc| ToolCallRequest {
                    id: tc.id,
                    name: tc.function.name,
                    arguments: serde_json::from_str(&tc.function.arguments)
                        .unwrap_or(serde_json::Value::Null),
                }).collect()
            }),
            tool_call_id: m.tool_call_id,
            name: m.name,
        }
    }
}

impl From<ToolJson> for ToolDefinition {
    fn from(t: ToolJson) -> Self {
        ToolDefinition {
            name: t.function.name,
            description: t.function.description,
            parameters: t.function.parameters,
        }
    }
}

/// Simple streaming test
/// Run with: cargo test --package artifacttrace-llm --test openai_stream test_openai_stream -- --nocapture
#[tokio::test]
async fn test_openai_stream() {
    // Read from environment
    let base_url = std::env::var("OPENAI_BASE_URL")
        .unwrap_or_else(|_| "https://api.openai.com/v1".to_string());
    let api_key = std::env::var("OPENAI_API_KEY")
        .expect("OPENAI_API_KEY must be set");
    let model = std::env::var("OPENAI_MODEL")
        .unwrap_or_else(|_| "gpt-4o-mini".to_string());

    println!("=== Testing OpenAI Stream ===");
    println!("Base URL: {}", base_url);
    println!("Model: {}", model);

    let provider = artifacttrace_llm::OpenAiProvider::new(base_url, api_key, model);

    let messages = vec![
        ChatMessage {
            role: "user".to_string(),
            content: Some("请用一句话回答：你好，你是谁？".to_string()),
            tool_calls: None,
            tool_call_id: None,
            name: None,
        },
    ];

    println!("Sending request...");

    let mut stream = provider.respond_stream(&messages, &[])
        .await
        .expect("Failed to create stream");

    println!("Stream created, receiving chunks...");

    let mut full_text = String::new();
    let mut chunks_count = 0;

    while let Some(chunk) = stream.next().await {
        chunks_count += 1;
        match &chunk {
            LlmStreamChunk::TextDelta(text) => {
                println!("Chunk {}: TextDelta: {}", chunks_count, text);
                full_text.push_str(text);
            }
            LlmStreamChunk::ToolCallDelta { id, name, arguments_delta } => {
                println!("Chunk {}: ToolCallDelta id={}, name={}, args={}",
                    chunks_count, id, name, arguments_delta);
            }
            LlmStreamChunk::Done { response } => {
                println!("Chunk {}: Done!", chunks_count);
                println!("Full response: {:?}", response);
            }
            LlmStreamChunk::Error(msg) => {
                println!("Chunk {}: ERROR: {}", chunks_count, msg);
                panic!("Stream error: {}", msg);
            }
        }
    }

    println!("\n=== Test Complete ===");
    println!("Total chunks: {}", chunks_count);
    println!("Full text: {}", full_text);
}

/// Test streaming with tool calls
/// Run with: cargo test --package artifacttrace-llm --test openai_stream test_openai_stream_with_tools -- --nocapture
#[tokio::test]
async fn test_openai_stream_with_tools() {
    // Read from environment
    let base_url = std::env::var("OPENAI_BASE_URL")
        .unwrap_or_else(|_| "https://api.openai.com/v1".to_string());
    let api_key = std::env::var("OPENAI_API_KEY")
        .expect("OPENAI_API_KEY must be set");
    let model = std::env::var("OPENAI_MODEL")
        .unwrap_or_else(|_| "gpt-4o-mini".to_string());

    println!("=== Testing OpenAI Stream with Tools ===");
    println!("Base URL: {}", base_url);
    println!("Model: {}", model);

    let provider = artifacttrace_llm::OpenAiProvider::new(base_url, api_key, model);

    let messages = vec![
        ChatMessage {
            role: "user".to_string(),
            content: Some("现在几点了？请使用get_current_time工具获取当前时间。".to_string()),
            tool_calls: None,
            tool_call_id: None,
            name: None,
        },
    ];

    let tools = vec![
        ToolDefinition {
            name: "get_current_time".to_string(),
            description: "获取当前时间".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {},
                "required": []
            }),
        },
    ];

    println!("Sending request with tools...");

    let mut stream = provider.respond_stream(&messages, &tools)
        .await
        .expect("Failed to create stream");

    println!("Stream created, receiving chunks...");

    let mut full_text = String::new();
    let mut tool_calls: Vec<(String, String, String)> = Vec::new(); // (id, name, args)
    let mut chunks_count = 0;

    while let Some(chunk) = stream.next().await {
        chunks_count += 1;
        match &chunk {
            LlmStreamChunk::TextDelta(text) => {
                println!("Chunk {}: TextDelta: {}", chunks_count, text);
                full_text.push_str(text);
            }
            LlmStreamChunk::ToolCallDelta { id, name, arguments_delta } => {
                println!("Chunk {}: ToolCallDelta id={}, name={}, args={}",
                    chunks_count, id, name, arguments_delta);
                // Find or create tool call entry
                if let Some(tc) = tool_calls.iter_mut().find(|t| t.0 == *id && !id.is_empty()) {
                    tc.2.push_str(arguments_delta);
                } else if !id.is_empty() {
                    tool_calls.push((id.clone(), name.clone(), arguments_delta.clone()));
                }
            }
            LlmStreamChunk::Done { response } => {
                println!("Chunk {}: Done!", chunks_count);
                println!("Full response: {:?}", response);
            }
            LlmStreamChunk::Error(msg) => {
                println!("Chunk {}: ERROR: {}", chunks_count, msg);
                panic!("Stream error: {}", msg);
            }
        }
    }

    println!("\n=== Test Complete ===");
    println!("Total chunks: {}", chunks_count);
    println!("Full text: {}", full_text);
    println!("Tool calls: {:?}", tool_calls);
}

/// Test streaming from JSON request file
/// Run with:
///   RUST_LOG=debug \
///   OPENAI_BASE_URL="..." OPENAI_API_KEY="..." REQUEST_JSON="/path/to/exjs.json" \
///   cargo test --package artifacttrace-llm --test openai_stream test_from_json -- --nocapture
#[tokio::test]
async fn test_from_json() {
    // Initialize logging
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_test_writer()
        .try_init();

    // Read config from environment
    let base_url = std::env::var("OPENAI_BASE_URL")
        .unwrap_or_else(|_| "https://api.openai.com/v1".to_string());
    let api_key = std::env::var("OPENAI_API_KEY")
        .expect("OPENAI_API_KEY must be set");
    let json_path = std::env::var("REQUEST_JSON")
        .expect("REQUEST_JSON must be set to path of request JSON file");

    println!("=== Testing from JSON File ===");
    println!("Base URL: {}", base_url);
    println!("JSON file: {}", json_path);

    // Read and parse JSON file
    let json_content = std::fs::read_to_string(&json_path)
        .expect("Failed to read JSON file");
    let request: RequestJson = serde_json::from_str(&json_content)
        .expect("Failed to parse JSON file");

    println!("Model: {}", request.model);
    println!("Messages count: {}", request.messages.len());
    println!("Tools count: {}", request.tools.len());

    // Convert to ChatMessage and ToolDefinition
    let messages: Vec<ChatMessage> = request.messages.into_iter()
        .map(|m| m.into())
        .collect();
    let tools: Vec<ToolDefinition> = request.tools.into_iter()
        .map(|t| t.into())
        .collect();

    // Create provider
    let provider = artifacttrace_llm::OpenAiProvider::new(base_url, api_key, request.model);

    println!("\nSending request...");
    println!("First 3 messages:");
    for (i, msg) in messages.iter().take(3).enumerate() {
        let content_preview = msg.content.as_ref()
            .map(|c| {
                let chars: String = c.chars().take(100).collect();
                if c.chars().count() > 100 {
                    format!("{}...", chars)
                } else {
                    chars
                }
            })
            .unwrap_or_else(|| "(no content)".to_string());
        println!("  [{}] {}: {}", i, msg.role, content_preview);
    }
    println!("...");

    let mut stream = provider.respond_stream(&messages, &tools)
        .await
        .expect("Failed to create stream");

    println!("\nStream created, receiving chunks...\n");

    let mut full_text = String::new();
    let mut tool_calls: Vec<(String, String, String)> = Vec::new();
    let mut chunks_count = 0;
    let mut error_occurred = false;

    while let Some(chunk) = stream.next().await {
        chunks_count += 1;
        match &chunk {
            LlmStreamChunk::TextDelta(text) => {
                print!("{}", text);
                full_text.push_str(text);
            }
            LlmStreamChunk::ToolCallDelta { id, name, arguments_delta } => {
                println!("\n[ToolCallDelta] id={}, name={}, args={}", id, name, arguments_delta);
                if let Some(tc) = tool_calls.iter_mut().find(|t| t.0 == *id && !id.is_empty()) {
                    tc.2.push_str(arguments_delta);
                } else if !id.is_empty() {
                    tool_calls.push((id.clone(), name.clone(), arguments_delta.clone()));
                }
            }
            LlmStreamChunk::Done { response } => {
                println!("\n\n=== Done ===");
                println!("Response: {:?}", response);
            }
            LlmStreamChunk::Error(msg) => {
                println!("\n[ERROR] {}", msg);
                error_occurred = true;
            }
        }
    }

    println!("\n=== Test Complete ===");
    println!("Total chunks: {}", chunks_count);
    println!("Full text length: {} chars", full_text.len());
    if !tool_calls.is_empty() {
        println!("Tool calls: {:#?}", tool_calls);
    }
    if error_occurred {
        panic!("Stream encountered errors");
    }
}