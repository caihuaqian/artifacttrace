//! MemoryEngine lifecycle methods.

use super::engine::MemoryEngine;
use super::error::{MemoryEngineError, Result};
use super::types::{EngineState, MemoryHealth};

impl MemoryEngine {
    /// Start the engine and initialize storage components.
    pub async fn start(&self) -> Result<()> {
        let _start_guard = self.start_lock.lock().await;

        match self.state().await {
            EngineState::Ready | EngineState::Degraded | EngineState::Starting => {
                return Ok(());
            }
            EngineState::ShuttingDown => return Err(MemoryEngineError::ShuttingDown),
            _ => {}
        }

        self.set_state(EngineState::Starting).await;

        let result = async {
            std::fs::create_dir_all(&self.config.memory_root)?;
            std::fs::create_dir_all(&self.config.l0_jsonl_dir)?;

            self.checkpoint_store.start().await?;
            self.l0_store.start().await?;
            self.l0_index.start().await?;
            self.l1_store.start().await?;
            self.pipeline_manager.start().await?;

            Ok::<(), MemoryEngineError>(())
        }
        .await;

        match result {
            Ok(()) => {
                self.set_degraded_reason(None).await;
                self.set_state(EngineState::Ready).await;
                tracing::info!(
                    "MemoryEngine started: memory_root={}",
                    self.config.memory_root.display()
                );
                Ok(())
            }
            Err(err) => {
                let message = err.to_string();
                self.set_degraded_reason(Some(message.clone())).await;
                self.set_state(EngineState::Failed).await;
                Err(MemoryEngineError::EngineFailed(message))
            }
        }
    }

    /// Return the current engine health snapshot.
    pub async fn health(&self) -> MemoryHealth {
        MemoryHealth {
            state: self.state().await,
            memory_root: self.config.memory_root.display().to_string(),
            l0_jsonl_dir: self.config.l0_jsonl_dir.display().to_string(),
            sqlite_path: self.config.sqlite_path.display().to_string(),
            degraded_reason: self.degraded_reason.read().await.clone(),
            background_task_count: self.bg_tasks.len(),
        }
    }

    /// Shutdown the engine in a defined order.
    pub async fn shutdown(&self) -> Result<()> {
        match self.state().await {
            EngineState::NotStarted | EngineState::Stopped => return Ok(()),
            EngineState::ShuttingDown => return Ok(()),
            _ => {}
        }

        self.set_state(EngineState::ShuttingDown).await;

        // Wait for any active ingest call to finish before closing components.
        let _ingest_guard = self.ingest_lock.lock().await;

        self.pipeline_manager.shutdown().await?;
        self.bg_tasks
            .drain_with_timeout(self.config.shutdown_timeout)
            .await?;
        self.l1_store.shutdown().await?;
        self.l0_index.shutdown().await?;
        self.l0_store.shutdown().await?;
        self.checkpoint_store.shutdown().await?;

        self.set_state(EngineState::Stopped).await;
        tracing::info!("MemoryEngine stopped");

        Ok(())
    }
}
