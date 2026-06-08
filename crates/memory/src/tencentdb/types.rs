use serde::{Deserialize, Serialize};

use crate::import::{ExternalConversation, ExternalMessageRole};

#[derive(Debug, Clone, Deserialize)]
pub struct TencentApiResponse<T> {
    pub success: bool,
    pub payload: Option<T>,
    pub error: Option<TencentApiError>,
    #[allow(dead_code)]
    pub timestamp: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TencentApiError {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SeedRequest {
    pub data: SeedData,
    pub strict_round_role: bool,
    pub auto_fill_timestamps: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SeedData {
    pub sessions: Vec<SeedSession>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SeedSession {
    #[serde(rename = "sessionKey")]
    pub session_key: String,

    #[serde(rename = "sessionId")]
    pub session_id: String,

    pub conversations: Vec<Vec<SeedMessage>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SeedMessage {
    pub role: String,
    pub content: String,
    pub timestamp: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SeedResponse {
    pub sessions_processed: usize,
    pub rounds_processed: usize,
    pub messages_processed: usize,
    pub l0_recorded: usize,
    pub duration_ms: u64,
    pub output_dir: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GatewayErrorResponse {
    pub error: String,
    #[serde(default)]
    pub code: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ListMarkdownFilesPayload {
    pub files: Vec<MarkdownFileInfo>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct MarkdownFileInfo {
    pub file_id: String,
    pub view: String,
    pub title: String,
    pub updated_at: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heat: Option<u64>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct MarkdownFileDetail {
    pub file_id: String,
    pub view: String,
    pub title: String,
    pub updated_at: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heat: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene_navigation: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct UpdateMarkdownFileRequest {
    pub expected_version: String,
    pub content: String,
}

impl SeedRequest {
    pub fn from_external_conversations(
        source_type: &str,
        conversations: &[ExternalConversation],
    ) -> Self {
        Self {
            data: SeedData {
                sessions: conversations
                    .iter()
                    .map(|conversation| {
                        let session_key = format!(
                            "artifacttrace:{}:{}",
                            source_type, conversation.conversation_id
                        );
                        let mut last_timestamp = None;
                        let rounds = conversation
                            .rounds
                            .iter()
                            .map(|round| {
                                round
                                    .messages
                                    .iter()
                                    .map(|message| SeedMessage {
                                        role: external_role_to_seed_role(&message.role).to_string(),
                                        content: message.content.clone(),
                                        timestamp: next_seed_timestamp(
                                            &mut last_timestamp,
                                            message.timestamp_ms,
                                        ),
                                    })
                                    .collect()
                            })
                            .collect();

                        SeedSession {
                            session_key,
                            session_id: conversation.conversation_id.clone(),
                            conversations: rounds,
                        }
                    })
                    .collect(),
            },
            strict_round_role: false,
            auto_fill_timestamps: false,
        }
    }
}

fn next_seed_timestamp(last_timestamp: &mut Option<i64>, candidate: i64) -> i64 {
    let timestamp = match *last_timestamp {
        Some(last) if candidate <= last => last.saturating_add(1),
        _ => candidate,
    };
    *last_timestamp = Some(timestamp);
    timestamp
}

fn external_role_to_seed_role(role: &ExternalMessageRole) -> &'static str {
    match role {
        ExternalMessageRole::User => "user",
        ExternalMessageRole::Assistant => "assistant",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::{ExternalConversationRound, ExternalMessage, ExternalMessageRole};

    #[test]
    fn seed_timestamps_are_monotonic_within_each_session() {
        let conversations = vec![ExternalConversation {
            conversation_id: "conversation-a".to_string(),
            title: None,
            rounds: vec![
                round(1, 1_000, 1_000),
                round(2, 1_000, 1_000),
                round(3, 999, 2_000),
            ],
        }];

        let request = SeedRequest::from_external_conversations("qwen", &conversations);
        let session = &request.data.sessions[0];
        let timestamps = session
            .conversations
            .iter()
            .flat_map(|round| round.iter().map(|message| message.timestamp))
            .collect::<Vec<_>>();

        assert_eq!(timestamps, vec![1_000, 1_001, 1_002, 1_003, 1_004, 2_000]);
    }

    fn round(
        round_index: usize,
        user_timestamp_ms: i64,
        assistant_timestamp_ms: i64,
    ) -> ExternalConversationRound {
        ExternalConversationRound {
            round_index,
            messages: vec![
                ExternalMessage {
                    message_id: Some(format!("round_{}_user", round_index)),
                    role: ExternalMessageRole::User,
                    content: format!("user {}", round_index),
                    timestamp_ms: user_timestamp_ms,
                },
                ExternalMessage {
                    message_id: Some(format!("round_{}_assistant", round_index)),
                    role: ExternalMessageRole::Assistant,
                    content: format!("assistant {}", round_index),
                    timestamp_ms: assistant_timestamp_ms,
                },
            ],
        }
    }
}
