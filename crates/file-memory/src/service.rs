use crate::error::{FileMemoryError, Result};
use crate::generator::SummaryGenerator;
use crate::identity::{identify, resolve_persisted, FileIdentity};
use crate::prompt;
use crate::store::{FacetDependencyRow, FacetInsert, FacetRow, Store};
use artifacttrace_core::FileMemoryConfig;
use futures::FutureExt;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::future::Future;
use std::io::Read;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Weak};
use tokio::sync::{watch, Mutex, Notify};

pub const MAX_FILE_SIZE: u64 = 1024 * 1024;
pub(crate) const FACET_PIPELINE_IDENTITY_VERSION: &str = "prism-facet-pipeline-v13";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SummarySource {
    Cache,
    Generated,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryResult {
    pub summary: String,
    pub source: SummarySource,
    pub facet_count: usize,
}
#[derive(Debug, Clone)]
struct ReadRecord {
    identity: FileIdentity,
    hash: String,
    content: String,
}
#[derive(Debug, Clone)]
struct ValidFacets {
    rows: Vec<FacetRow>,
    stale_ids: Vec<i64>,
}
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct MemoryKey {
    repo: String,
    path: String,
    hash: String,
    fingerprint: String,
}
impl MemoryKey {
    fn new(record: &ReadRecord, fingerprint: &str) -> Self {
        Self {
            repo: record.identity.repo.clone(),
            path: record.identity.path.clone(),
            hash: record.hash.clone(),
            fingerprint: fingerprint.into(),
        }
    }
}
#[derive(Debug, Clone)]
struct SummaryWork {
    summary: String,
    generated: bool,
}
type SharedSummaryResult = std::result::Result<SummaryWork, String>;
type InflightSender = watch::Sender<Option<Arc<SharedSummaryResult>>>;
type InflightReceiver = watch::Receiver<Option<Arc<SharedSummaryResult>>>;
#[derive(Default)]
struct State {
    recent: HashMap<String, VecDeque<ReadRecord>>,
    inflight: HashMap<MemoryKey, InflightSender>,
    key_locks: HashMap<MemoryKey, Weak<Mutex<()>>>,
    run_orders: HashMap<String, RunOrder>,
}
#[derive(Clone)]
struct RunOrder {
    assigned: u64,
    next: u64,
    notify: Arc<Notify>,
}
struct Inner {
    config: FileMemoryConfig,
    summary_fingerprint: String,
    facet_pipeline_fingerprint: String,
    workspace: PathBuf,
    store: Option<Store>,
    generator: Arc<dyn SummaryGenerator>,
    state: Mutex<State>,
    active: AtomicUsize,
    idle: Notify,
}
struct ActiveTask {
    inner: Arc<Inner>,
}
impl Drop for ActiveTask {
    fn drop(&mut self) {
        if self.inner.active.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.inner.idle.notify_waiters();
        }
    }
}
#[derive(Clone)]
pub struct FileMemoryService {
    inner: Arc<Inner>,
}

impl FileMemoryService {
    pub async fn new(
        workspace: impl AsRef<Path>,
        database: impl Into<PathBuf>,
        config: FileMemoryConfig,
        generator: Arc<dyn SummaryGenerator>,
    ) -> Result<Self> {
        if config.enabled && config.max_recent == 0 {
            return Err(FileMemoryError::Task(
                "file-memory max_recent must be greater than zero".into(),
            ));
        }
        let workspace = workspace.as_ref().canonicalize()?;
        let summary_fingerprint = summary_fingerprint(&config);
        let facet_pipeline_fingerprint = facet_pipeline_fingerprint(&config);
        let store = if config.enabled {
            let store = Store::new(database.into());
            let clone = store.clone();
            blocking(move || clone.initialize()).await?;
            Some(store)
        } else {
            None
        };
        Ok(Self {
            inner: Arc::new(Inner {
                config,
                summary_fingerprint,
                facet_pipeline_fingerprint,
                workspace,
                store,
                generator,
                state: Mutex::new(State::default()),
                active: AtomicUsize::new(0),
                idle: Notify::new(),
            }),
        })
    }
    pub fn is_enabled(&self) -> bool {
        self.inner.store.is_some()
    }
    pub fn facets_enabled(&self) -> bool {
        self.is_enabled() && self.inner.config.facets
    }
    pub fn profile(&self) -> artifacttrace_core::FileMemoryProfile {
        self.inner.config.profile
    }
    pub fn summary_fingerprint(&self) -> &str {
        &self.inner.summary_fingerprint
    }
    pub fn facet_pipeline_fingerprint(&self) -> &str {
        &self.inner.facet_pipeline_fingerprint
    }
    pub async fn valid_facets(&self, file: impl AsRef<Path>) -> Result<Vec<String>> {
        if !self.is_enabled() {
            return Err(FileMemoryError::Disabled);
        }
        let record = self.read_record(file.as_ref()).await?;
        Ok(self
            .load_valid_facets(&record, self.inner.config.facet_limit())
            .await?
            .rows
            .into_iter()
            .map(|r| r.facet)
            .collect())
    }
    pub async fn record_read(
        &self,
        file: impl AsRef<Path>,
        agent: impl Into<String>,
        run_id: impl Into<String>,
    ) -> Result<()> {
        if !self.is_enabled() {
            return Ok(());
        }
        let record = self.read_record(file.as_ref()).await?;
        self.record(record, agent.into(), run_id.into()).await;
        Ok(())
    }
    pub async fn record_read_snapshot(
        &self,
        file: impl AsRef<Path>,
        content: impl AsRef<[u8]>,
        agent: impl Into<String>,
        run_id: impl Into<String>,
    ) -> Result<()> {
        self.record_visible_read_snapshot(
            file,
            content.as_ref(),
            content.as_ref(),
            1,
            std::str::from_utf8(content.as_ref())
                .map_err(|_| FileMemoryError::NonUtf8Content(PathBuf::new()))?
                .lines()
                .count(),
            agent,
            run_id,
        )
        .await
    }
    pub async fn record_visible_read_snapshot(
        &self,
        file: impl AsRef<Path>,
        full: impl AsRef<[u8]>,
        _visible: impl AsRef<[u8]>,
        _start: usize,
        count: usize,
        agent: impl Into<String>,
        run_id: impl Into<String>,
    ) -> Result<()> {
        if !self.is_enabled() || count == 0 {
            return Ok(());
        }
        let record = self.snapshot_record(file.as_ref(), full.as_ref()).await?;
        self.record(record, agent.into(), run_id.into()).await;
        Ok(())
    }
    pub async fn get_or_generate_summary(
        &self,
        file: impl AsRef<Path>,
        agent: impl AsRef<str>,
        run_id: impl AsRef<str>,
    ) -> Result<SummaryResult> {
        if !self.is_enabled() {
            return Err(FileMemoryError::Disabled);
        }
        let record = self.read_record(file.as_ref()).await?;
        let result = if let Some(base) = self.load_summary(&record).await? {
            self.result_with_facets(&record, base, SummarySource::Cache)
                .await?
        } else {
            let work = await_summary(
                self.summary_receiver(
                    record.clone(),
                    agent.as_ref().into(),
                    run_id.as_ref().into(),
                )
                .await,
            )
            .await?;
            self.result_with_facets(
                &record,
                work.summary,
                if work.generated {
                    SummarySource::Generated
                } else {
                    SummarySource::Cache
                },
            )
            .await?
        };
        self.remember_read(run_id.as_ref(), record).await;
        Ok(result)
    }
    pub async fn recent_reads(&self, run_id: &str) -> Vec<PathBuf> {
        self.inner
            .state
            .lock()
            .await
            .recent
            .get(run_id)
            .into_iter()
            .flat_map(|r| r.iter())
            .map(|r| r.identity.absolute_path.clone())
            .collect()
    }
    pub async fn record_observation(
        &self,
        observation: impl Into<String>,
        agent: impl Into<String>,
        run_id: impl Into<String>,
    ) -> Result<()> {
        if !self.facets_enabled() {
            return Ok(());
        }
        let observation = observation.into();
        if observation.trim().is_empty() {
            return Ok(());
        }
        let run_id = run_id.into();
        let reads = self
            .inner
            .state
            .lock()
            .await
            .recent
            .remove(&run_id)
            .unwrap_or_default();
        if reads.is_empty() {
            return Ok(());
        }
        // Walk newest-to-oldest so duplicate identities keep their most recent
        // snapshot, take the configured recent window, then restore chronology.
        let mut seen = BTreeSet::new();
        let mut reads = reads
            .into_iter()
            .rev()
            .filter(|record| {
                seen.insert((
                    record.identity.repo.clone(),
                    record.identity.path.clone(),
                    record.hash.clone(),
                ))
            })
            .take(self.inner.config.max_recent)
            .collect::<Vec<_>>();
        reads.reverse();
        let sequence = self.assign_run_sequence(&run_id).await;
        let service = self.clone();
        let agent = agent.into();
        self.spawn_background(async move {
            service.wait_run_turn(&run_id, sequence).await;
            if let Err(error) = service
                .generate_facets(reads, &observation, &agent, &run_id)
                .await
            {
                tracing::warn!(%error,"file-memory facet extraction failed");
            }
            service.finish_run_turn(&run_id, sequence).await;
        });
        Ok(())
    }
    pub async fn clear_run(&self, run_id: &str) {
        self.inner.state.lock().await.recent.remove(run_id);
    }
    pub async fn wait_idle(&self) {
        loop {
            let notified = self.inner.idle.notified();
            if self.inner.active.load(Ordering::Acquire) == 0 {
                return;
            }
            notified.await
        }
    }
    async fn record(&self, record: ReadRecord, agent: String, run_id: String) {
        self.remember_read(&run_id, record.clone()).await;
        let _ = self.summary_receiver(record, agent, run_id).await;
    }
    async fn remember_read(&self, run_id: &str, record: ReadRecord) {
        if !self.inner.config.facets {
            return;
        }
        let mut state = self.inner.state.lock().await;
        let reads = state.recent.entry(run_id.into()).or_default();
        if let Some(i) = reads
            .iter()
            .position(|r| r.identity.absolute_path == record.identity.absolute_path)
        {
            reads.remove(i);
        }
        reads.push_back(record);
        while reads.len() > self.inner.config.max_recent {
            reads.pop_front();
        }
    }
    async fn read_record(&self, file: &Path) -> Result<ReadRecord> {
        let workspace = self.inner.workspace.clone();
        let file = file.to_path_buf();
        blocking(move || {
            let identity = identify(&workspace, &file)?;
            let bytes = read_bytes(&identity.absolute_path)?;
            let hash = hash_bytes(&bytes);
            let content = String::from_utf8(bytes)
                .map_err(|_| FileMemoryError::NonUtf8Content(identity.absolute_path.clone()))?;
            Ok(ReadRecord {
                identity,
                hash,
                content,
            })
        })
        .await
    }
    async fn snapshot_record(&self, file: &Path, bytes: &[u8]) -> Result<ReadRecord> {
        if bytes.len() as u64 > MAX_FILE_SIZE {
            return Err(FileMemoryError::FileTooLarge {
                size: bytes.len() as u64,
                max: MAX_FILE_SIZE,
            });
        }
        let workspace = self.inner.workspace.clone();
        let file = file.to_path_buf();
        let bytes = bytes.to_vec();
        blocking(move || {
            let identity = identify(&workspace, &file)?;
            let hash = hash_bytes(&bytes);
            let content = String::from_utf8(bytes)
                .map_err(|_| FileMemoryError::NonUtf8Content(identity.absolute_path.clone()))?;
            Ok(ReadRecord {
                identity,
                hash,
                content,
            })
        })
        .await
    }
    async fn summary_receiver(
        &self,
        record: ReadRecord,
        agent: String,
        run_id: String,
    ) -> InflightReceiver {
        let key = self.key(&record);
        let mut state = self.inner.state.lock().await;
        if let Some(sender) = state.inflight.get(&key) {
            return sender.subscribe();
        }
        let (sender, receiver) = watch::channel(None);
        state.inflight.insert(key.clone(), sender.clone());
        drop(state);
        let service = self.clone();
        self.spawn_background(async move {
            let result = AssertUnwindSafe(service.ensure_summary(&record, &agent, &run_id))
                .catch_unwind()
                .await
                .map_err(panic_message)
                .and_then(|r| r.map_err(|e| e.to_string()));
            sender.send_replace(Some(Arc::new(result)));
            let mut state = service.inner.state.lock().await;
            if state
                .inflight
                .get(&key)
                .is_some_and(|s| s.same_channel(&sender))
            {
                state.inflight.remove(&key);
            }
        });
        receiver
    }
    async fn ensure_summary(
        &self,
        record: &ReadRecord,
        _agent: &str,
        _run_id: &str,
    ) -> Result<SummaryWork> {
        if let Some(summary) = self.load_summary(record).await? {
            return Ok(SummaryWork {
                summary,
                generated: false,
            });
        }
        Ok(SummaryWork {
            summary: self.generate_summary(record).await?,
            generated: true,
        })
    }
    async fn generate_summary(&self, record: &ReadRecord) -> Result<String> {
        let prompt = prompt::summary(
            self.inner.config.profile.as_str(),
            &record.identity.path,
            &record.content,
        );
        let summary = self
            .inner
            .generator
            .generate(&prompt)
            .await?
            .trim()
            .to_string();
        if summary.is_empty() {
            return Err(FileMemoryError::EmptyResponse);
        }
        let store = self.store()?.clone();
        let (repo, path, hash, fp, model, value) = (
            record.identity.repo.clone(),
            record.identity.path.clone(),
            record.hash.clone(),
            self.inner.summary_fingerprint.clone(),
            self.inner.config.model.clone(),
            summary.clone(),
        );
        let inserted =
            blocking(move || store.insert_summary(&repo, &path, &hash, &fp, &value, &model))
                .await?;
        if inserted {
            Ok(summary)
        } else {
            self.load_summary(record).await?.ok_or_else(|| {
                FileMemoryError::Task("summary conflict did not leave a canonical row".into())
            })
        }
    }
    async fn load_summary(&self, record: &ReadRecord) -> Result<Option<String>> {
        let store = self.store()?.clone();
        let (repo, path, hash, fp) = (
            record.identity.repo.clone(),
            record.identity.path.clone(),
            record.hash.clone(),
            self.inner.summary_fingerprint.clone(),
        );
        blocking(move || store.summary(&repo, &path, &hash, &fp)).await
    }
    async fn load_valid_facets(&self, record: &ReadRecord, limit: usize) -> Result<ValidFacets> {
        let store = self.store()?.clone();
        let (repo, path, hash, sfp, ffp) = (
            record.identity.repo.clone(),
            record.identity.path.clone(),
            record.hash.clone(),
            self.inner.summary_fingerprint.clone(),
            self.inner.facet_pipeline_fingerprint.clone(),
        );
        let rows = blocking(move || store.facets(&repo, &path, &hash, &sfp, &ffp)).await?;
        let workspace = self.inner.workspace.clone();
        blocking(move || {
            let (valid, stale): (Vec<_>, Vec<_>) = rows
                .into_iter()
                .partition(|row| validate_dependency_set(&workspace, &row.dependencies));
            let rows = valid.into_iter().take(limit).collect::<Vec<_>>();
            Ok(ValidFacets {
                rows,
                stale_ids: stale.into_iter().map(|r| r.id).collect(),
            })
        })
        .await
    }
    async fn result_with_facets(
        &self,
        record: &ReadRecord,
        base: String,
        source: SummarySource,
    ) -> Result<SummaryResult> {
        if !self.inner.config.facets {
            return Ok(SummaryResult {
                summary: base,
                source,
                facet_count: 0,
            });
        }
        let facets = self
            .load_valid_facets(record, self.inner.config.facet_limit())
            .await?;
        let count = facets.rows.len();
        if count == 0 {
            return Ok(SummaryResult {
                summary: base,
                source,
                facet_count: 0,
            });
        }
        let bullets = facets
            .rows
            .iter()
            .map(|r| format!("- {}", r.facet))
            .collect::<Vec<_>>()
            .join("\n");
        Ok(SummaryResult {
            summary: format!("{base}\n\nAdditional observations:\n{bullets}"),
            source,
            facet_count: count,
        })
    }
    async fn generate_facets(
        &self,
        records: Vec<ReadRecord>,
        observation: &str,
        agent: &str,
        run_id: &str,
    ) -> Result<()> {
        let paths = records
            .iter()
            .map(|record| record.identity.workspace_relative_path.clone())
            .collect::<Vec<_>>();
        let prompt = prompt::facets(self.inner.config.profile.as_str(), observation, &paths);
        let text = match self.inner.generator.generate(&prompt).await {
            Ok(value) => value,
            Err(error) => {
                tracing::warn!(%error, outcome="TransportError", "file-memory path-aware extractor failed closed");
                return Ok(());
            }
        };
        let output = match parse_strict::<ExtractorOutput>(text.trim()) {
            Ok(value) if value.schema == prompt::FACET_EXTRACTOR_SCHEMA => value,
            Ok(_) => return Ok(()),
            Err(error) => {
                tracing::warn!(%error, outcome="ExtractorMalformed", "file-memory path-aware extractor failed closed");
                return Ok(());
            }
        };
        let mut grouped = (0..records.len()).map(|_| Vec::new()).collect::<Vec<_>>();
        let mut seen = BTreeSet::new();
        for facet in output.facets {
            let Some((primary_index, facet)) = normalize_facet(facet, &records) else {
                continue;
            };
            if seen.insert((primary_index, facet.text.clone())) {
                grouped[primary_index].push(facet);
            }
        }
        for (primary_index, facets) in grouped.into_iter().enumerate() {
            if facets.is_empty() {
                continue;
            }
            if let Err(error) = self
                .commit_per_file(&records, primary_index, facets, agent, run_id)
                .await
            {
                tracing::warn!(%error, outcome="CommitError", "file-memory per-file commit failed closed");
            }
        }
        Ok(())
    }

    async fn commit_per_file(
        &self,
        records: &[ReadRecord],
        primary_index: usize,
        facets: Vec<ExtractedFacet>,
        agent: &str,
        run_id: &str,
    ) -> Result<()> {
        let primary = &records[primary_index];
        let limit = self.inner.config.facet_limit();
        let lock = self.key_lock(&self.key(primary)).await;
        let _guard = lock.lock().await;
        let current = self.load_valid_facets(primary, limit).await?;
        let remaining = limit.saturating_sub(current.rows.len());
        if remaining == 0 {
            return Ok(());
        }
        let inserts = facets
            .into_iter()
            .filter_map(|facet| {
                let row = |record: &ReadRecord, ordinal| FacetDependencyRow {
                    ordinal,
                    repo: record.identity.repo.clone(),
                    path: record.identity.path.clone(),
                    content_hash: record.hash.clone(),
                    workspace_relative_path: record.identity.workspace_relative_path.clone(),
                };
                let mut supporting = facet
                    .dependency_paths
                    .into_iter()
                    .filter_map(|path| {
                        records
                            .iter()
                            .find(|record| record.identity.workspace_relative_path == path)
                    })
                    .collect::<Vec<_>>();
                supporting.sort_by(|a, b| {
                    a.identity
                        .workspace_relative_path
                        .cmp(&b.identity.workspace_relative_path)
                });
                let dependencies = std::iter::once(row(primary, 0))
                    .chain(
                        supporting
                            .into_iter()
                            .enumerate()
                            .map(|(index, record)| row(record, index + 1)),
                    )
                    .collect::<Vec<_>>();
                validate_dependency_set(&self.inner.workspace, &dependencies).then(|| FacetInsert {
                    facet: facet.text,
                    dependency_digest: dependency_digest(&dependencies),
                    dependencies,
                })
            })
            .collect::<Vec<_>>();
        if inserts.is_empty() {
            return Ok(());
        }
        let store = self.store()?.clone();
        let (repo, path, hash, sfp, ffp) = (
            primary.identity.repo.clone(),
            primary.identity.path.clone(),
            primary.hash.clone(),
            self.inner.summary_fingerprint.clone(),
            self.inner.facet_pipeline_fingerprint.clone(),
        );
        let stale = current.stale_ids;
        let expected = current
            .rows
            .iter()
            .map(|row| (row.id, row.dependency_digest.clone()))
            .collect::<Vec<_>>();
        let agent = agent.to_string();
        let run_id = run_id.to_string();
        let inserted = blocking(move || {
            store.insert_facets(
                &repo, &path, &hash, &sfp, &ffp, &inserts, &run_id, &agent, limit, &stale,
                &expected,
            )
        })
        .await?;
        tracing::info!(outcome="Accepted", path=%primary.identity.path, facet_count=inserted, "file-memory per-file facets processed");
        Ok(())
    }
    async fn key_lock(&self, key: &MemoryKey) -> Arc<Mutex<()>> {
        let mut state = self.inner.state.lock().await;
        if let Some(lock) = state.key_locks.get(key).and_then(Weak::upgrade) {
            return lock;
        }
        state.key_locks.retain(|_, v| v.strong_count() > 0);
        let lock = Arc::new(Mutex::new(()));
        state.key_locks.insert(key.clone(), Arc::downgrade(&lock));
        lock
    }
    async fn assign_run_sequence(&self, run_id: &str) -> u64 {
        let mut state = self.inner.state.lock().await;
        let order = state
            .run_orders
            .entry(run_id.into())
            .or_insert_with(|| RunOrder {
                assigned: 0,
                next: 0,
                notify: Arc::new(Notify::new()),
            });
        let sequence = order.assigned;
        order.assigned += 1;
        sequence
    }
    async fn wait_run_turn(&self, run_id: &str, sequence: u64) {
        loop {
            let notify = {
                let state = self.inner.state.lock().await;
                let order = state.run_orders.get(run_id).expect("assigned run order");
                if order.next == sequence {
                    return;
                }
                order.notify.clone()
            };
            notify.notified().await;
        }
    }
    async fn finish_run_turn(&self, run_id: &str, sequence: u64) {
        let mut state = self.inner.state.lock().await;
        if let Some(order) = state.run_orders.get_mut(run_id) {
            if order.next == sequence {
                order.next += 1;
                order.notify.notify_waiters();
            }
            if order.next == order.assigned {
                state.run_orders.remove(run_id);
            }
        }
    }
    fn key(&self, record: &ReadRecord) -> MemoryKey {
        MemoryKey::new(record, &self.inner.summary_fingerprint)
    }
    fn spawn_background<F: Future<Output = ()> + Send + 'static>(&self, future: F) {
        self.inner.active.fetch_add(1, Ordering::AcqRel);
        let task = ActiveTask {
            inner: self.inner.clone(),
        };
        tokio::spawn(async move {
            let _task = task;
            future.await;
        });
    }
    fn store(&self) -> Result<&Store> {
        self.inner.store.as_ref().ok_or(FileMemoryError::Disabled)
    }
    #[cfg(test)]
    pub(crate) async fn counts(&self) -> Result<(usize, usize)> {
        let store = self.store()?.clone();
        blocking(move || store.counts()).await
    }
    #[cfg(test)]
    pub(crate) async fn facet_rows(&self, file: &Path) -> Result<Vec<FacetRow>> {
        let record = self.read_record(file).await?;
        let store = self.store()?.clone();
        let (repo, path, hash, sfp, ffp) = (
            record.identity.repo,
            record.identity.path,
            record.hash,
            self.inner.summary_fingerprint.clone(),
            self.inner.facet_pipeline_fingerprint.clone(),
        );
        blocking(move || store.facets(&repo, &path, &hash, &sfp, &ffp)).await
    }
    #[cfg(test)]
    pub(crate) fn active_tasks(&self) -> usize {
        self.inner.active.load(Ordering::Acquire)
    }
    #[cfg(test)]
    pub(crate) async fn inflight_receiver_count(&self) -> usize {
        self.inner
            .state
            .lock()
            .await
            .inflight
            .values()
            .next()
            .map(InflightSender::receiver_count)
            .unwrap_or_default()
    }
    #[cfg(test)]
    pub(crate) async fn inflight_count(&self) -> usize {
        self.inner.state.lock().await.inflight.len()
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExtractorOutput {
    schema: String,
    facets: Vec<ExtractedFacet>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExtractedFacet {
    primary_path: String,
    text: String,
    dependency_paths: Vec<String>,
}
pub(crate) fn parse_strict<T: DeserializeOwned>(text: &str) -> Result<T> {
    let mut d = serde_json::Deserializer::from_str(text);
    let value = T::deserialize(&mut d)
        .map_err(|e| FileMemoryError::Task(format!("malformed facet protocol: {e}")))?;
    d.end()
        .map_err(|e| FileMemoryError::Task(format!("trailing facet protocol data: {e}")))?;
    Ok(value)
}
fn normalize_facet(
    facet: ExtractedFacet,
    records: &[ReadRecord],
) -> Option<(usize, ExtractedFacet)> {
    let primary_index = records
        .iter()
        .position(|record| record.identity.workspace_relative_path == facet.primary_path)?;
    let text = facet.text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return None;
    }
    let mut seen = BTreeSet::new();
    if !facet.dependency_paths.iter().all(|path| {
        path != &facet.primary_path
            && seen.insert(path)
            && records
                .iter()
                .any(|record| &record.identity.workspace_relative_path == path)
    }) {
        return None;
    }
    Some((
        primary_index,
        ExtractedFacet {
            primary_path: facet.primary_path,
            text,
            dependency_paths: facet.dependency_paths,
        },
    ))
}
pub(crate) fn valid_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
pub(crate) fn dependency_digest(deps: &[FacetDependencyRow]) -> String {
    let mut h = Sha256::new();
    h.update(b"artifacttrace-file-memory-facet-dependencies-v6\0");
    for d in deps {
        h.update((d.ordinal as u64).to_be_bytes());
        for v in [
            &d.repo,
            &d.path,
            &d.workspace_relative_path,
            &d.content_hash,
        ] {
            h.update((v.len() as u64).to_be_bytes());
            h.update(v.as_bytes());
        }
    }
    format!("{:x}", h.finalize())
}
fn validate_dependency_set(workspace: &Path, deps: &[FacetDependencyRow]) -> bool {
    !deps.is_empty()
        && deps
            .iter()
            .enumerate()
            .all(|(i, d)| d.ordinal == i && validate_dependency(workspace, d))
}
fn validate_dependency(workspace: &Path, d: &FacetDependencyRow) -> bool {
    let result = (|| -> Result<bool> {
        let identity = resolve_persisted(workspace, &d.workspace_relative_path, &d.repo, &d.path)?;
        Ok(hash_bytes(&read_bytes(&identity.absolute_path)?) == d.content_hash)
    })();
    result.unwrap_or(false)
}
fn read_bytes(path: &Path) -> Result<Vec<u8>> {
    let metadata = std::fs::metadata(path)?;
    if metadata.len() > MAX_FILE_SIZE {
        return Err(FileMemoryError::FileTooLarge {
            size: metadata.len(),
            max: MAX_FILE_SIZE,
        });
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    std::fs::File::open(path)?
        .take(MAX_FILE_SIZE + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE_SIZE {
        return Err(FileMemoryError::FileTooLarge {
            size: bytes.len() as u64,
            max: MAX_FILE_SIZE,
        });
    }
    Ok(bytes)
}
async fn await_summary(mut receiver: InflightReceiver) -> Result<SummaryWork> {
    loop {
        if let Some(result) = receiver.borrow_and_update().clone() {
            return result.as_ref().clone().map_err(FileMemoryError::Task);
        }
        receiver.changed().await.map_err(|_| {
            FileMemoryError::Task("summary worker ended without publishing a result".into())
        })?
    }
}
fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    format!(
        "summary worker panicked: {}",
        payload
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
            .unwrap_or("unknown panic")
    )
}
pub fn hash_bytes(content: &[u8]) -> String {
    format!("{:x}", Sha256::digest(content))
}
pub(crate) fn summary_fingerprint(config: &FileMemoryConfig) -> String {
    hash_bytes(
        format!(
            "prism-summary-v3\n{}\n{}\n{}\nprovider-compat-max-tokens={}",
            prompt::SUMMARY_SCHEMA_VERSION,
            config.profile.as_str(),
            config.model,
            crate::generator::AIGC_COMPAT_MAX_TOKENS,
        )
        .as_bytes(),
    )
}
fn facet_pipeline_fingerprint(config: &FileMemoryConfig) -> String {
    hash_bytes(
        format!(
            "{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\nprovider-compat-max-tokens={}",
            FACET_PIPELINE_IDENTITY_VERSION,
            prompt::FACET_EXTRACTOR_SCHEMA,
            prompt::EXTRACTOR_PROMPT_VERSION,
            prompt::OBSERVATION_POLICY_VERSION,
            prompt::DEPENDENCY_ALLOWLIST_POLICY_VERSION,
            config.profile.as_str(),
            config.model,
            config.max_recent,
            config.facet_limit(),
            crate::generator::AIGC_COMPAT_MAX_TOKENS
        )
        .as_bytes(),
    )
}
async fn blocking<T: Send + 'static, F: FnOnce() -> Result<T> + Send + 'static>(
    operation: F,
) -> Result<T> {
    tokio::task::spawn_blocking(operation)
        .await
        .map_err(|e| FileMemoryError::Task(e.to_string()))?
}
