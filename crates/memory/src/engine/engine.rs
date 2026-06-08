//! MemoryEngine core type.

use std::sync::Arc;

use artifacttrace_llm::LlmProvider;
use tokio::sync::{Mutex, RwLock};

use super::components::{
    BackgroundTaskRegistry, CheckpointStore, L0Index, L0Store, PipelineManager,
};
use super::types::{EngineState, MemoryEngineConfig};
use crate::l1::{
    DefaultL1Extractor, L1Extractor, L1Runner, L1RunnerConfig, L1Store, LlmL1Extractor,
};

/// Memory engine facade.
///
/// The engine owns lifecycle, readiness gates, and component wiring. Concrete
/// L0/checkpoint/index/pipeline behavior is implemented in dedicated modules.
pub struct MemoryEngine {
    pub(super) config: MemoryEngineConfig,
    pub(super) state: RwLock<EngineState>,
    pub(super) degraded_reason: RwLock<Option<String>>,
    pub(super) start_lock: Mutex<()>,
    pub(super) ingest_lock: Mutex<()>,
    pub(super) bg_tasks: Arc<BackgroundTaskRegistry>,
    pub(super) checkpoint_store: Arc<CheckpointStore>,
    pub(super) l0_store: Arc<L0Store>,
    pub(super) l0_index: Arc<L0Index>,
    pub(super) l1_store: Arc<L1Store>,
    pub(super) pipeline_manager: Arc<PipelineManager>,
}

impl MemoryEngine {
    /// Create a new MemoryEngine.
    pub fn new(config: MemoryEngineConfig) -> Self {
        Self::with_l1_extractor(config, Arc::new(DefaultL1Extractor))
    }

    /// Create a new MemoryEngine with an LLM-backed L1 extractor.
    pub fn new_with_l1_llm(config: MemoryEngineConfig, l1_llm: Arc<dyn LlmProvider>) -> Self {
        Self::with_l1_extractor(config, Arc::new(LlmL1Extractor::new(l1_llm)))
    }

    fn with_l1_extractor(config: MemoryEngineConfig, extractor: Arc<dyn L1Extractor>) -> Self {
        let checkpoint_store = Arc::new(CheckpointStore::new(config.memory_root.clone()));
        let l0_store = Arc::new(L0Store::new(config.l0_jsonl_dir.clone()));
        let l0_index = Arc::new(L0Index::new(config.sqlite_path.clone()));
        let l1_store = Arc::new(L1Store::new(
            config.l1_jsonl_dir.clone(),
            config.sqlite_path.clone(),
        ));
        let l1_runner = Arc::new(L1Runner::new(
            L1RunnerConfig {
                l1_round_threshold: config.l1_round_threshold,
                max_l0_messages_per_batch: config.max_l0_messages_per_batch,
                new_messages_per_window: config.l1_new_messages_per_window,
                background_messages_per_window: config.l1_background_messages,
            },
            checkpoint_store.clone(),
            l0_index.clone(),
            l1_store.clone(),
            extractor,
        ));

        Self {
            checkpoint_store,
            l0_store,
            l0_index,
            l1_store,
            pipeline_manager: Arc::new(PipelineManager::new(l1_runner)),
            config,
            state: RwLock::new(EngineState::NotStarted),
            degraded_reason: RwLock::new(None),
            start_lock: Mutex::new(()),
            ingest_lock: Mutex::new(()),
            bg_tasks: Arc::new(BackgroundTaskRegistry::default()),
        }
    }

    pub(super) async fn state(&self) -> EngineState {
        *self.state.read().await
    }

    pub(super) async fn set_state(&self, state: EngineState) {
        *self.state.write().await = state;
    }

    pub(super) async fn set_degraded_reason(&self, reason: Option<String>) {
        *self.degraded_reason.write().await = reason;
    }
}
