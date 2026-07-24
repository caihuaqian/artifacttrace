use crate::error::{FileMemoryError, Result};
use artifacttrace_llm::{ChatMessage, LlmError, LlmProvider, LlmResponse};
use async_trait::async_trait;
use std::sync::Arc;

/// AIGC omitted-default compatibility ceiling. This is deliberately not a
/// summary or extractor business budget: omitting `max_tokens` makes the AIGC
/// gateway apply a 1024-token default that truncates otherwise valid output.
pub const AIGC_COMPAT_MAX_TOKENS: u64 = 32_768;

#[async_trait]
pub trait SummaryGenerator: Send + Sync {
    async fn generate(&self, prompt: &str) -> Result<String>;
}

/// Creates a provider for one file-memory generation.
pub type ProviderFactory = dyn Fn() -> Result<Arc<dyn LlmProvider>> + Send + Sync + 'static;

/// Summary generator backed by ArtifactTrace's LLM abstraction.
pub struct LlmSummaryGenerator {
    provider_factory: Arc<ProviderFactory>,
    model: String,
}

impl LlmSummaryGenerator {
    pub fn new<F>(provider_factory: F, model: impl Into<String>) -> Self
    where
        F: Fn() -> Result<Arc<dyn LlmProvider>> + Send + Sync + 'static,
    {
        Self {
            provider_factory: Arc::new(provider_factory),
            model: model.into(),
        }
    }

    pub fn model(&self) -> &str {
        &self.model
    }
}

pub fn response_text(response: &LlmResponse) -> Result<String> {
    if matches!(
        response.finish_reason.as_deref(),
        Some("length" | "content_filter")
    ) {
        return Err(FileMemoryError::Llm(format!(
            "file-memory generation stopped with finish_reason={}",
            response.finish_reason.as_deref().unwrap_or_default()
        )));
    }
    response
        .as_text()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
        .ok_or(FileMemoryError::EmptyResponse)
}

#[async_trait]
impl SummaryGenerator for LlmSummaryGenerator {
    async fn generate(&self, prompt: &str) -> Result<String> {
        let provider = (self.provider_factory)()?;
        let messages = [ChatMessage::user(prompt)];
        let response = provider
            .respond(&messages, &[])
            .await
            .map_err(|error| match error {
                LlmError::EmptyResponse => FileMemoryError::EmptyResponse,
                error => FileMemoryError::Llm(error.to_string()),
            })?;
        response_text(&response)
    }
}
