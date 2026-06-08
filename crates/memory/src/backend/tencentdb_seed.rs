use crate::config::TencentDbConfig;
use crate::import::{ExternalConversation, MemoryImportError};
use crate::tencentdb::types::SeedRequest;
use crate::tencentdb::{SeedResponse, TencentDbMemoryClient};

pub struct TencentDbSeedBackend {
    client: TencentDbMemoryClient,
}

impl TencentDbSeedBackend {
    pub fn new(config: TencentDbConfig) -> Result<Self, MemoryImportError> {
        Ok(Self {
            client: TencentDbMemoryClient::new(config)?,
        })
    }

    pub async fn seed_conversations(
        &self,
        source_type: &str,
        conversations: &[ExternalConversation],
    ) -> Result<SeedResponse, MemoryImportError> {
        let request = SeedRequest::from_external_conversations(source_type, conversations);
        self.client.seed(&request).await
    }
}
