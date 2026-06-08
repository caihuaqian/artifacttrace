use std::collections::HashSet;
use std::sync::Arc;

use artifacttrace_llm::{ChatMessage, LlmProvider, LlmResponseContent, ToolDefinition};
use async_trait::async_trait;

use super::types::{L0MessageForL1, L1ExtractionInput, L1ExtractionOutput, L1ExtractionScene};
use crate::engine::{MemoryEngineError, Result};

const DEFAULT_LLM_RETRY_COUNT: usize = 2;

/// L1 extractor boundary.
///
/// The default implementation is intentionally a no-op. L1 memories should be
/// created by a semantic extractor, not by mapping each L0 message to one L1
/// record.
#[async_trait]
pub(crate) trait L1Extractor: Send + Sync {
    async fn extract(&self, input: L1ExtractionInput) -> Result<L1ExtractionOutput>;
}

#[derive(Debug, Default)]
pub(crate) struct DefaultL1Extractor;

#[async_trait]
impl L1Extractor for DefaultL1Extractor {
    async fn extract(&self, input: L1ExtractionInput) -> Result<L1ExtractionOutput> {
        Ok(L1ExtractionOutput {
            scenes: Vec::new(),
            raw_response: "default_noop_extractor".to_string(),
            retry_count: 0,
            input_message_count: input.background_messages.len() + input.new_messages.len(),
            candidate_count: 0,
        })
    }
}

pub(crate) struct LlmL1Extractor {
    provider: Arc<dyn LlmProvider>,
    max_retries: usize,
}

impl LlmL1Extractor {
    pub(crate) fn new(provider: Arc<dyn LlmProvider>) -> Self {
        Self {
            provider,
            max_retries: DEFAULT_LLM_RETRY_COUNT,
        }
    }
}

#[async_trait]
impl L1Extractor for LlmL1Extractor {
    async fn extract(&self, input: L1ExtractionInput) -> Result<L1ExtractionOutput> {
        if input.new_messages.is_empty() {
            return Ok(L1ExtractionOutput {
                scenes: Vec::new(),
                raw_response: "empty_window".to_string(),
                retry_count: 0,
                input_message_count: input.background_messages.len(),
                candidate_count: 0,
            });
        }

        let messages = vec![
            ChatMessage::system(l1_extraction_system_prompt()),
            ChatMessage::user(build_l1_extraction_user_prompt(&input)),
        ];
        let tools: Vec<ToolDefinition> = Vec::new();
        let mut last_error = None;

        for attempt in 0..=self.max_retries {
            let response = self
                .provider
                .respond(&messages, &tools)
                .await
                .map_err(|err| {
                    MemoryEngineError::EngineFailed(format!("L1 extractor LLM failed: {}", err))
                })?;
            let raw_response = response_text(response.content);

            match parse_and_validate_output(&raw_response, &input) {
                Ok(scenes) => {
                    let candidate_count = scenes.iter().map(|scene| scene.memories.len()).sum();
                    return Ok(L1ExtractionOutput {
                        scenes,
                        raw_response,
                        retry_count: attempt,
                        input_message_count: input.background_messages.len()
                            + input.new_messages.len(),
                        candidate_count,
                    });
                }
                Err(err) => {
                    tracing::warn!(
                        "L1 extractor output validation failed: attempt={}, error={}",
                        attempt + 1,
                        err
                    );
                    last_error = Some(err);
                }
            }
        }

        Err(MemoryEngineError::EngineFailed(format!(
            "L1 extractor output validation failed after retries: {}",
            last_error.unwrap_or_else(|| "unknown validation error".to_string())
        )))
    }
}

fn response_text(content: LlmResponseContent) -> String {
    match content {
        LlmResponseContent::Text(text) => text,
        LlmResponseContent::ToolCalls { content, .. } => content.unwrap_or_default(),
    }
}

fn parse_and_validate_output(
    raw_response: &str,
    input: &L1ExtractionInput,
) -> std::result::Result<Vec<L1ExtractionScene>, String> {
    let json_payload = extract_json_array(raw_response)?;
    let mut scenes: Vec<L1ExtractionScene> =
        serde_json::from_str(&json_payload).map_err(|err| err.to_string())?;

    let new_ids: HashSet<String> = input
        .new_messages
        .iter()
        .map(|message| message.message_id.clone())
        .collect();
    let background_ids: HashSet<String> = input
        .background_messages
        .iter()
        .map(|message| message.message_id.clone())
        .collect();

    for scene in &mut scenes {
        scene.scene_name = scene.scene_name.trim().to_string();
        if scene.scene_name.is_empty() {
            return Err("scene_name must not be empty".to_string());
        }

        dedupe_strings(&mut scene.message_ids);
        if !scene.message_ids.iter().all(|id| new_ids.contains(id)) {
            return Err("scene message_ids must only reference new messages".to_string());
        }
        if scene.message_ids.is_empty() && !scene.memories.is_empty() {
            return Err(
                "scene message_ids must not be empty when memories are present".to_string(),
            );
        }

        for memory in &mut scene.memories {
            memory.content = memory.content.trim().to_string();
            if memory.content.is_empty() {
                return Err("memory content must not be empty".to_string());
            }
            if memory.priority > 100 {
                return Err("memory priority must be in 0..=100".to_string());
            }

            dedupe_strings(&mut memory.source_message_ids);
            if memory.source_message_ids.is_empty() {
                return Err("memory source_message_ids must not be empty".to_string());
            }
            for message_id in &memory.source_message_ids {
                if background_ids.contains(message_id) {
                    return Err("background messages cannot be used as L1 evidence".to_string());
                }
                if !new_ids.contains(message_id) {
                    return Err(
                        "memory source_message_ids must only reference new messages".to_string()
                    );
                }
            }
        }
    }

    scenes.retain(|scene| !scene.memories.is_empty());
    Ok(scenes)
}

fn dedupe_strings(values: &mut Vec<String>) {
    let mut seen = HashSet::new();
    values.retain(|value| seen.insert(value.clone()));
}

fn extract_json_array(raw_response: &str) -> std::result::Result<String, String> {
    let trimmed = strip_code_fence(raw_response.trim());
    if trimmed.starts_with('[') && trimmed.ends_with(']') {
        return Ok(trimmed.to_string());
    }

    let start = trimmed
        .find('[')
        .ok_or_else(|| "LLM response does not contain a JSON array".to_string())?;
    let end = trimmed
        .rfind(']')
        .ok_or_else(|| "LLM response does not contain a complete JSON array".to_string())?;
    if end <= start {
        return Err("LLM response JSON array is malformed".to_string());
    }

    Ok(trimmed[start..=end].to_string())
}

fn strip_code_fence(text: &str) -> &str {
    let Some(rest) = text.strip_prefix("```") else {
        return text;
    };
    let rest = rest
        .strip_prefix("json")
        .or_else(|| rest.strip_prefix("JSON"))
        .unwrap_or(rest)
        .trim_start_matches(|ch| ch == '\n' || ch == '\r');
    rest.strip_suffix("```").unwrap_or(rest).trim()
}

fn l1_extraction_system_prompt() -> &'static str {
    r#"你是 ArtifactTrace 的 L0 到 L1 记忆提取器。

任务：把一小段对话窗口总结为少量稳定、可复用、原子化的 L1 记忆。

规则：
- 只从“待提取的新消息”中提取记忆；背景消息只用于理解上下文，不能作为 evidence。
- 不要逐条复述消息；能不提取就返回空数组 []。
- 每条记忆应表达一个稳定事实、偏好、约束、任务目标、决定、长期上下文或重要阶段性事件。
- 临时寒暄、空白、纯格式噪声、普通助手回答、无长期价值的信息不要提取。
- 同一事实不要重复输出。
- priority 取 0 到 100：越长期、越影响后续协作越高。
- memory_type 只能是 persona、episodic、instruction。

必须只输出 JSON 数组，不要输出解释文字。格式：
[
  {
    "scene_name": "简短场景名",
    "message_ids": ["只允许引用待提取的新消息 id"],
    "memories": [
      {
        "content": "原子化记忆内容",
        "memory_type": "episodic",
        "priority": 50,
        "source_message_ids": ["只允许引用待提取的新消息 id"],
        "metadata": {}
      }
    ]
  }
]
"#
}

fn build_l1_extraction_user_prompt(input: &L1ExtractionInput) -> String {
    let previous_scene = input.previous_scene_name.as_deref().unwrap_or("无上一场景");
    let background = format_messages(&input.background_messages);
    let new_messages = format_messages(&input.new_messages);

    format!(
        r#"source_type: {source_type}
conversation_id: {conversation_id}

上一场景名：
{previous_scene}

背景消息（仅用于理解上下文，不能作为 source_message_ids）：
{background}

待提取的新消息（只能从这里提取，并只能引用这里的 id）：
{new_messages}

请输出 JSON 数组。"#,
        source_type = input.source_type,
        conversation_id = input.conversation_id,
        previous_scene = previous_scene,
        background = if background.is_empty() {
            "无".to_string()
        } else {
            background
        },
        new_messages = new_messages,
    )
}

fn format_messages(messages: &[L0MessageForL1]) -> String {
    messages
        .iter()
        .map(|message| {
            format!(
                "[{}] [{}] [{}]: {}",
                message.message_id,
                message.role,
                message.recorded_at,
                compact_content(&message.content)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn compact_content(content: &str) -> String {
    const MAX_CHARS: usize = 2000;

    let trimmed = content.trim();
    if trimmed.chars().count() <= MAX_CHARS {
        return trimmed.to_string();
    }

    let mut compacted: String = trimmed.chars().take(MAX_CHARS).collect();
    compacted.push_str("...");
    compacted
}
