//! Compact run management - Special run for history compression.
//!
//! Compact is registered as a special run with agent_id = "compact".
//! It blocks other runs in the same task using the existing queue mechanism.

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use artifacttrace_core::{TraceEvent, TraceEventType};
use artifacttrace_trace::{FileTracer, Tracer};
use tokio::sync::broadcast;

use super::{CompactState, CompactStatus, RunningRun, RunRegistry, TaskMessage};

impl RunRegistry {
    /// Start a compact run (register as "compact" agent).
    ///
    /// This will:
    /// 1. Register the compact run in runs HashMap
    /// 2. Send compact_started event to subscribers
    /// 3. Block other runs from starting (they will queue)
    ///
    /// Returns compact_id if successfully started.
    /// Returns error if task is already compacting.
    pub async fn start_compact(
        &self,
        task_id: &str,
        keep_recent: usize,
    ) -> Result<String, String> {
        let compact_id = format!("compact_{}", chrono::Utc::now().format("%Y%m%d_%H%M%S"));
        let key = (task_id.to_string(), "compact".to_string());

        // Check if already compacting
        {
            let runs = self.runs.read().await;
            if runs.contains_key(&key) {
                return Err("Task is already compacting".into());
            }
        }

        // Create trace path for compact
        let trace_path = self.workspace_root
            .join("tasks")
            .join(task_id)
            .join(".at")
            .join("history")
            .join(&compact_id)
            .join("trace.jsonl");

        // Ensure directory exists
        if let Err(e) = std::fs::create_dir_all(trace_path.parent().unwrap()) {
            return Err(format!("Failed to create compact directory: {}", e));
        }

        // Create resources
        let (event_tx, cancelled, tracer) = {
            let mut runs = self.runs.write().await;
            let (tx, _) = broadcast::channel(256);
            let cancelled = Arc::new(AtomicBool::new(false));
            let tracer = Arc::new(FileTracer::new(&trace_path));

            runs.insert(key.clone(), RunningRun {
                run_id: compact_id.clone(),
                task_id: task_id.to_string(),
                agent_id: "compact".to_string(),
                event_tx: tx.clone(),
                history: Vec::new(),
                cancelled: cancelled.clone(),
                tracer: tracer.clone(),
                current_tool_call_id: None,
                pending_side_effects: HashMap::new(),
                streaming_content: String::new(),
                compact_state: Some(CompactState {
                    compact_id: compact_id.clone(),
                    status: CompactStatus::Pending,
                    progress: 0,
                    message: Some("准备压缩...".into()),
                }),
                call_from: None,
                parent_run_id: None,
                root_run_id: None,
                depth: 0,
                run_mode: None,
                parent_agent_id: None,
                callagent_count: 0,
            });

            tracing::info!("Registered compact run {} for task {}", compact_id, task_id);
            (tx, cancelled, tracer)
        };

        // Setup forwarding
        self.setup_forwarding_for_new_run(task_id, "compact", &compact_id, &event_tx).await;

        // Send compact_started event
        let event = TraceEvent::compact_started(&compact_id, task_id, keep_recent);
        self.publish_compact_event(task_id, event.clone()).await;

        // Persist to trace
        if let Err(e) = tracer.as_ref().append(&event).await {
            tracing::warn!("Failed to write compact_started to trace: {:?}", e);
        }

        Ok(compact_id)
    }

    /// Update compact progress.
    ///
    /// This will:
    /// 1. Update compact_state in RunningRun
    /// 2. Send compact_progress event (not persisted)
    pub async fn update_compact_progress(
        &self,
        task_id: &str,
        compact_id: &str,
        progress: u8,
        message: Option<&str>,
    ) {
        let key = (task_id.to_string(), "compact".to_string());

        {
            let mut runs = self.runs.write().await;
            if let Some(run) = runs.get_mut(&key) {
                if run.run_id == compact_id {
                    if let Some(ref mut state) = run.compact_state {
                        state.status = CompactStatus::Running;
                        state.progress = progress;
                        state.message = message.map(|s| s.into());
                    }
                }
            }
        }

        // Send progress event (not persisted)
        let event = TraceEvent::compact_progress(compact_id, task_id, progress, message);
        self.publish_compact_event(task_id, event).await;

        tracing::debug!("Compact {} progress: {}%, {:?}", compact_id, progress, message);
    }

    /// Complete a compact run.
    ///
    /// This will:
    /// 1. Update compact_state to Completed
    /// 2. Send compact_completed event (persisted)
    /// 3. Delay unregister (5 seconds) to allow frontend to receive the event on refresh
    /// 4. Trigger scheduler to process queued runs
    pub async fn complete_compact(
        &self,
        task_id: &str,
        compact_id: &str,
        summary_id: &str,
        compacted_runs: usize,
        saved_tokens: usize,
    ) {
        let key = (task_id.to_string(), "compact".to_string());

        // Get tracer before updating state
        let tracer = {
            let runs = self.runs.read().await;
            runs.get(&key).and_then(|r| {
                if r.run_id == compact_id {
                    Some(r.tracer.clone())
                } else {
                    None
                }
            })
        };

        // Update state to Completed (but keep compact_state for frontend recovery)
        {
            let mut runs = self.runs.write().await;
            if let Some(run) = runs.get_mut(&key) {
                if run.run_id == compact_id {
                    if let Some(ref mut state) = run.compact_state {
                        state.status = CompactStatus::Completed;
                        state.progress = 100;
                        state.message = Some("压缩完成".into());
                    }
                }
            }
        }

        // Send completed event
        let event = TraceEvent::compact_completed(compact_id, task_id, summary_id, compacted_runs, saved_tokens);
        self.publish_compact_event(task_id, event.clone()).await;

        // Persist to trace
        if let Some(tracer) = tracer {
            if let Err(e) = tracer.as_ref().append(&event).await {
                tracing::warn!("Failed to write compact_completed to trace: {:?}", e);
            }
        }

        // Trigger scheduler to process queued runs immediately
        self.wakeup.notify_one();

        tracing::info!("Compact {} completed for task {}", compact_id, task_id);

        // Delay unregister to allow frontend to recover state on refresh
        let task_id_delay = task_id.to_string();
        tokio::spawn(async move {
            tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
            super::get_run_registry().unregister(&task_id_delay, "compact").await;
            tracing::info!("Compact run unregistered after delay for task {}", task_id_delay);
        });
    }

    /// Fail a compact run.
    ///
    /// This will:
    /// 1. Update compact_state to Failed
    /// 2. Send compact_failed event (persisted)
    /// 3. Delay unregister (5 seconds) to allow frontend to receive the event on refresh
    /// 4. Trigger scheduler to process queued runs
    pub async fn fail_compact(
        &self,
        task_id: &str,
        compact_id: &str,
        error: &str,
    ) {
        let key = (task_id.to_string(), "compact".to_string());

        // Get tracer before updating state
        let tracer = {
            let runs = self.runs.read().await;
            runs.get(&key).and_then(|r| {
                if r.run_id == compact_id {
                    Some(r.tracer.clone())
                } else {
                    None
                }
            })
        };

        // Update state to Failed (but keep compact_state for frontend recovery)
        {
            let mut runs = self.runs.write().await;
            if let Some(run) = runs.get_mut(&key) {
                if run.run_id == compact_id {
                    if let Some(ref mut state) = run.compact_state {
                        state.status = CompactStatus::Failed;
                        state.progress = 0;
                        state.message = Some(error.into());
                    }
                }
            }
        }

        // Send failed event
        let event = TraceEvent::compact_failed(compact_id, task_id, error);
        self.publish_compact_event(task_id, event.clone()).await;

        // Persist to trace
        if let Some(tracer) = tracer {
            if let Err(e) = tracer.as_ref().append(&event).await {
                tracing::warn!("Failed to write compact_failed to trace: {:?}", e);
            }
        }

        // Trigger scheduler to process queued runs immediately
        self.wakeup.notify_one();

        tracing::info!("Compact {} failed for task {}: {}", compact_id, task_id, error);

        // Delay unregister to allow frontend to recover state on refresh
        let task_id_delay = task_id.to_string();
        tokio::spawn(async move {
            tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
            super::get_run_registry().unregister(&task_id_delay, "compact").await;
            tracing::info!("Compact run unregistered after delay for task {}", task_id_delay);
        });
    }

    /// Check if a task is currently compacting.
    pub async fn is_compacting(&self, task_id: &str) -> bool {
        let key = (task_id.to_string(), "compact".to_string());
        let runs = self.runs.read().await;
        runs.contains_key(&key)
    }

    /// Get compact state for a task (if compacting).
    pub async fn get_compact_state(&self, task_id: &str) -> Option<CompactState> {
        let key = (task_id.to_string(), "compact".to_string());
        let runs = self.runs.read().await;
        runs.get(&key).and_then(|r| r.compact_state.clone())
    }

    /// Publish compact event to task subscribers.
    async fn publish_compact_event(&self, task_id: &str, event: TraceEvent) {
        let subscribers = self.task_subscribers.read().await;
        if let Some(subs) = subscribers.get(task_id) {
            for sub in subs {
                let _ = sub.event_tx.try_send(TaskMessage::TraceEvent(event.clone()));
            }
        }
    }

    /// Cancel a compact run.
    pub async fn cancel_compact(&self, task_id: &str) -> bool {
        let key = (task_id.to_string(), "compact".to_string());
        let runs = self.runs.read().await;
        if let Some(run) = runs.get(&key) {
            run.cancelled.store(true, std::sync::atomic::Ordering::SeqCst);
            tracing::info!("Cancelled compact for task {}", task_id);
            true
        } else {
            false
        }
    }

    /// Check if compact was cancelled.
    pub async fn is_compact_cancelled(&self, task_id: &str) -> bool {
        let key = (task_id.to_string(), "compact".to_string());
        let runs = self.runs.read().await;
        runs.get(&key)
            .map(|r| r.cancelled.load(std::sync::atomic::Ordering::SeqCst))
            .unwrap_or(false)
    }
}