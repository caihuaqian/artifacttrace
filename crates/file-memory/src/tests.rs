use crate::store::Store;
use crate::{
    hash_bytes, FileMemoryConfig, FileMemoryError, FileMemoryService, Result, SummaryGenerator,
    SummarySource,
};
use async_trait::async_trait;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tempfile::TempDir;
use tokio::sync::{Barrier, Notify};

struct Fixture {
    _temp: TempDir,
    workspace: PathBuf,
    file: PathBuf,
    other: PathBuf,
    db: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let temp = TempDir::new().unwrap();
        let workspace = temp.path().join("repo");
        fs::create_dir_all(workspace.join("src")).unwrap();
        let file = workspace.join("src/lib.rs");
        let other = workspace.join("src/config.rs");
        fs::write(&file, "pub fn value() -> u8 { 1 }\n").unwrap();
        fs::write(&other, "pub const LIMIT: u8 = 8;\n").unwrap();
        let db = temp.path().join("memory.db");
        Self {
            _temp: temp,
            workspace,
            file,
            other,
            db,
        }
    }
}
#[derive(Default)]
struct Generator {
    calls: AtomicUsize,
    prompts: Mutex<Vec<String>>,
    extractor: Mutex<Option<String>>,
}
impl Generator {
    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
    fn set(&self, value: serde_json::Value) {
        *self.extractor.lock().unwrap() = Some(value.to_string())
    }
}
#[async_trait]
impl SummaryGenerator for Generator {
    async fn generate(&self, prompt: &str) -> Result<String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.prompts.lock().unwrap().push(prompt.into());
        if prompt.contains(crate::prompt::FACET_EXTRACTOR_SCHEMA) {
            Ok(self.extractor.lock().unwrap().clone().unwrap_or_else(|| {
                serde_json::json!({"schema":crate::prompt::FACET_EXTRACTOR_SCHEMA,"facets":[]})
                    .to_string()
            }))
        } else {
            Ok("base summary".into())
        }
    }
}
fn config() -> FileMemoryConfig {
    FileMemoryConfig {
        enabled: true,
        facets: true,
        model: "fake".into(),
        ..Default::default()
    }
}
async fn service(f: &Fixture, g: Arc<Generator>) -> FileMemoryService {
    FileMemoryService::new(&f.workspace, &f.db, config(), g)
        .await
        .unwrap()
}

struct FailingGenerator;

#[async_trait]
impl SummaryGenerator for FailingGenerator {
    async fn generate(&self, _prompt: &str) -> Result<String> {
        Err(FileMemoryError::Llm("intentional summary failure".into()))
    }
}

#[test]
fn extractor_strict_parse_rejects_unknown_and_trailing() {
    let unknown = format!(
        r#"{{"schema":"{}","facets":[],"x":1}}"#,
        crate::prompt::FACET_EXTRACTOR_SCHEMA
    );
    assert!(crate::service::parse_strict::<crate::service::ExtractorOutput>(&unknown).is_err());
    let valid = format!(
        r#"{{"schema":"{}","facets":[]}} trailing"#,
        crate::prompt::FACET_EXTRACTOR_SCHEMA
    );
    assert!(crate::service::parse_strict::<crate::service::ExtractorOutput>(&valid).is_err());
}
#[test]
fn extractor_prompt_enforces_primary_ownership() {
    let prompt = crate::prompt::facets(
        "literature",
        "I propose a new taxonomy synthesizing the indexed papers.",
        &["manifest.md".into(), "paper.md".into()],
    );
    assert_eq!(
        crate::prompt::EXTRACTOR_PROMPT_VERSION,
        "extractor-prompt-v8-path-aware-owner-safe"
    );
    assert!(prompt.contains("RECENT FILE PATH ALLOWLIST"));
    assert!(prompt.contains("Agent's derived reasoning"));
    assert!(prompt.contains("Do not extract direct document facts"));
    assert!(prompt.contains("persistent base summary already owns those"));
    assert!(prompt.contains("only summarizes source documents"));
    assert!(prompt.contains("smallest set of independently useful conclusions"));
    assert!(prompt.contains("Do not emit both a general conclusion and narrower facets"));
    assert!(prompt.contains("deployment recommendations"));
    assert!(prompt.contains("do not belong in per-file memory"));
    assert!(prompt.contains("never a valid primary for a substantive facet"));
    assert!(prompt.contains("phrase it narrowly"));
    assert!(prompt.contains("project-level or agent-authored protocols, proposals, decisions"));
    assert!(prompt.contains("does not own either the content of files it indexes"));
    assert!(prompt.contains("primary_path"));
    assert!(prompt.contains("dependency_paths"));
    assert!(!prompt.contains("BASE SUMMARY"));
    assert!(!prompt.contains("EXISTING FACETS"));
}

#[tokio::test]
async fn successful_summary_generated_and_cache_hits_become_recent_reads() {
    let f = Fixture::new();
    let g = Arc::new(Generator::default());
    let s = service(&f, g.clone()).await;

    let generated = s
        .get_or_generate_summary(&f.file, "a", "generated-run")
        .await
        .unwrap();
    assert_eq!(generated.source, SummarySource::Generated);
    assert_eq!(
        s.recent_reads("generated-run").await,
        vec![fs::canonicalize(&f.file).unwrap()]
    );

    let cached = s
        .get_or_generate_summary(&f.file, "a", "cache-run")
        .await
        .unwrap();
    assert_eq!(cached.source, SummarySource::Cache);
    assert_eq!(
        s.recent_reads("cache-run").await,
        vec![fs::canonicalize(&f.file).unwrap()]
    );
    assert_eq!(g.calls(), 1);
}

#[tokio::test]
async fn failed_summary_does_not_become_a_recent_read() {
    let f = Fixture::new();
    let s = FileMemoryService::new(&f.workspace, &f.db, config(), Arc::new(FailingGenerator))
        .await
        .unwrap();

    assert!(s
        .get_or_generate_summary(&f.file, "a", "failed-run")
        .await
        .is_err());
    assert!(s.recent_reads("failed-run").await.is_empty());
}

#[tokio::test]
async fn summary_and_current_facets_persist_across_restart() {
    let f = Fixture::new();
    let g = Arc::new(Generator::default());
    let s = service(&f, g.clone()).await;
    let first = s.get_or_generate_summary(&f.file, "a", "r").await.unwrap();
    assert_eq!(first.source, SummarySource::Generated);
    s.record_read(&f.file, "a", "facet").await.unwrap();
    s.wait_idle().await;
    g.set(serde_json::json!({"schema":crate::prompt::FACET_EXTRACTOR_SCHEMA,"facets":[{"primary_path":"src/lib.rs","text":"facet survives restart","dependency_paths":[]}]}));
    s.record_observation("durable observation", "a", "facet")
        .await
        .unwrap();
    s.wait_idle().await;
    assert_eq!(
        s.valid_facets(&f.file).await.unwrap(),
        vec!["facet survives restart"]
    );
    drop(s);
    let s = service(&f, g.clone()).await;
    let second = s.get_or_generate_summary(&f.file, "a", "r2").await.unwrap();
    assert_eq!(second.source, SummarySource::Cache);
    assert_eq!(second.facet_count, 1);
    assert_eq!(g.calls(), 2);
}
#[tokio::test]
async fn v5_upgrade_reuses_summary_without_generation() {
    let f = Fixture::new();
    let config = config();
    let fingerprint = crate::service::summary_fingerprint(&config);
    let identity = crate::identity::identify(&f.workspace, &f.file).unwrap();
    let hash = hash_bytes(&fs::read(&f.file).unwrap());
    Store::new(f.db.clone())
        .create_v5_for_test(
            &identity.repo,
            &identity.path,
            &hash,
            &fingerprint,
            "persisted v5 summary",
        )
        .unwrap();
    let generator = Arc::new(Generator::default());
    let service = FileMemoryService::new(&f.workspace, &f.db, config, generator.clone())
        .await
        .unwrap();
    let result = service
        .get_or_generate_summary(&f.file, "agent", "run")
        .await
        .unwrap();
    assert_eq!(result.source, SummarySource::Cache);
    assert_eq!(result.summary, "persisted v5 summary");
    assert_eq!(generator.calls(), 0);
    assert_eq!(
        Store::new(f.db.clone()).schema_version_for_test().unwrap(),
        6
    );
}

#[tokio::test]
async fn feature_like_partial_v2_to_v6_schemas_fail_closed_without_mutation() {
    for version in 2..=6 {
        let f = Fixture::new();
        let store = Store::new(f.db.clone());
        store.create_partial_version_for_test(version).unwrap();
        let before_summary = store.raw_table_count_for_test("file_summaries").unwrap();
        let before_facets = store.raw_table_count_for_test("file_facets").unwrap();
        let error = match FileMemoryService::new(
            &f.workspace,
            &f.db,
            config(),
            Arc::new(Generator::default()),
        )
        .await
        {
            Ok(_) => panic!("partial schema v{version} unexpectedly initialized"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("unknown or partial shape"));
        assert_eq!(store.schema_version_for_test().unwrap(), version);
        assert_eq!(
            store.raw_table_count_for_test("file_summaries").unwrap(),
            before_summary
        );
        assert_eq!(
            store.raw_table_count_for_test("file_facets").unwrap(),
            before_facets
        );
    }
}

#[tokio::test]
async fn recent_window_uses_read_time_not_path_order() {
    let f = Fixture::new();
    let a = f.workspace.join("src/a.rs");
    let z = f.workspace.join("src/z.rs");
    fs::write(&a, "pub fn a() {}\n").unwrap();
    fs::write(&z, "pub fn z() {}\n").unwrap();
    let generator = Arc::new(Generator::default());
    let mut config = config();
    config.max_recent = 2;
    let service = FileMemoryService::new(&f.workspace, &f.db, config, generator.clone())
        .await
        .unwrap();
    service.record_read(&z, "a", "r").await.unwrap();
    service.record_read(&f.file, "a", "r").await.unwrap();
    service.record_read(&a, "a", "r").await.unwrap();
    service.wait_idle().await;
    service
        .record_observation(
            "A durable observation spanning the two most recent files.",
            "a",
            "r",
        )
        .await
        .unwrap();
    service.wait_idle().await;
    let prompts = generator
        .prompts
        .lock()
        .unwrap()
        .iter()
        .filter(|prompt| prompt.contains(crate::prompt::FACET_EXTRACTOR_SCHEMA))
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(prompts.len(), 1);
    let prompt = &prompts[0];
    assert!(!prompt.contains("src/z.rs"));
    assert!(prompt.contains("- src/lib.rs\n- src/a.rs"));
    assert!(prompt.contains("\"facets\":[]"));
    assert!(prompt.contains("primary_path"));
    assert!(!prompt.contains("BASE SUMMARY:"));
    assert!(!prompt.contains("EXISTING FACETS:"));
    assert!(!prompt.contains("BASE SUMMARY:\nbase summary"));
}

#[tokio::test]
async fn cross_service_summary_cas_generates_one_canonical_row() {
    let f = Fixture::new();
    let first_generator = Arc::new(Generator::default());
    let second_generator = Arc::new(Generator::default());
    let first = FileMemoryService::new(&f.workspace, &f.db, config(), first_generator.clone())
        .await
        .unwrap();
    let second = FileMemoryService::new(&f.workspace, &f.db, config(), second_generator.clone())
        .await
        .unwrap();
    let (left, right) = tokio::join!(
        first.get_or_generate_summary(&f.file, "a", "left"),
        second.get_or_generate_summary(&f.file, "b", "right")
    );
    assert_eq!(left.unwrap().summary, right.unwrap().summary);
    assert_eq!(Store::new(f.db.clone()).counts().unwrap().0, 1);
}

#[tokio::test]
async fn one_observation_uses_one_path_aware_extractor() {
    let f = Fixture::new();
    let g = Arc::new(Generator::default());
    let s = service(&f, g.clone()).await;
    s.record_read(&f.file, "a", "r").await.unwrap();
    s.record_read(&f.other, "a", "r").await.unwrap();
    s.wait_idle().await;
    let before = g.calls();
    s.record_observation(
        "A durable cross-file observation that is sufficiently long.",
        "a",
        "r",
    )
    .await
    .unwrap();
    s.wait_idle().await;
    assert_eq!(g.calls() - before, 1);
    let prompts = g.prompts.lock().unwrap();
    let prompts = prompts
        .iter()
        .filter(|prompt| prompt.contains(crate::prompt::FACET_EXTRACTOR_SCHEMA))
        .collect::<Vec<_>>();
    assert_eq!(prompts.len(), 1);
    assert!(prompts[0].contains("- src/lib.rs\n- src/config.rs"));
    assert!(prompts[0].contains("primary_path"));
    assert!(!prompts[0].contains("BASE SUMMARY"));
    assert!(!prompts[0].contains("EXISTING FACETS"));
}
#[tokio::test]
async fn extractor_writes_two_facets_with_primary_first_and_dependencies() {
    let f = Fixture::new();
    let g = Arc::new(Generator::default());
    let s = service(&f, g.clone()).await;
    s.record_read(&f.file, "a", "r").await.unwrap();
    s.record_read(&f.other, "a", "r").await.unwrap();
    s.wait_idle().await;
    g.set(serde_json::json!({"schema":crate::prompt::FACET_EXTRACTOR_SCHEMA,"facets":[{"primary_path":"src/lib.rs","text":"The value function returns a stable constant for callers.","dependency_paths":[]},{"primary_path":"src/lib.rs","text":"The value behavior is constrained by the shared configured limit.","dependency_paths":["src/config.rs"]}]}));
    s.record_observation(
        "The implementation and configuration establish durable behavior.",
        "a",
        "r",
    )
    .await
    .unwrap();
    s.wait_idle().await;
    let rows = s.facet_rows(&f.file).await.unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].dependencies[0].path, "src/lib.rs");
    assert_eq!(rows[1].dependencies[0].path, "src/lib.rs");
    assert_eq!(rows[1].dependencies[1].path, "src/config.rs");
}
#[tokio::test]
async fn one_response_writes_multiple_primaries_with_independent_caps() {
    let f = Fixture::new();
    let g = Arc::new(Generator::default());
    let mut c = config();
    c.max_facets = 2;
    let s = FileMemoryService::new(&f.workspace, &f.db, c, g.clone())
        .await
        .unwrap();
    s.record_read(&f.file, "a", "multi").await.unwrap();
    s.record_read(&f.other, "a", "multi").await.unwrap();
    s.wait_idle().await;
    g.set(serde_json::json!({
        "schema": crate::prompt::FACET_EXTRACTOR_SCHEMA,
        "facets": [
            {"primary_path":"src/lib.rs","text":"lib facet one","dependency_paths":[]},
            {"primary_path":"src/config.rs","text":"config facet one","dependency_paths":[]},
            {"primary_path":"src/lib.rs","text":"lib facet two","dependency_paths":[]},
            {"primary_path":"src/config.rs","text":"config facet two","dependency_paths":[]},
            {"primary_path":"src/lib.rs","text":"lib over cap","dependency_paths":[]},
            {"primary_path":"src/config.rs","text":"config over cap","dependency_paths":[]}
        ]
    }));
    let before = g.calls();
    s.record_observation("durable multi-primary observation", "a", "multi")
        .await
        .unwrap();
    s.wait_idle().await;
    assert_eq!(g.calls() - before, 1);
    assert_eq!(
        s.valid_facets(&f.file).await.unwrap(),
        vec!["lib facet one", "lib facet two"]
    );
    assert_eq!(
        s.valid_facets(&f.other).await.unwrap(),
        vec!["config facet one", "config facet two"]
    );
}

#[tokio::test]
async fn invalid_candidates_do_not_block_valid_candidates() {
    let f = Fixture::new();
    let g = Arc::new(Generator::default());
    let s = service(&f, g.clone()).await;
    s.record_read(&f.file, "a", "validation").await.unwrap();
    s.record_read(&f.other, "a", "validation").await.unwrap();
    s.wait_idle().await;
    g.set(serde_json::json!({
        "schema": crate::prompt::FACET_EXTRACTOR_SCHEMA,
        "facets": [
            {"primary_path":"unknown.rs","text":"unknown primary","dependency_paths":[]},
            {"primary_path":"src/lib.rs","text":"primary dependency","dependency_paths":["src/lib.rs"]},
            {"primary_path":"src/lib.rs","text":"unknown dependency","dependency_paths":["src/missing.rs"]},
            {"primary_path":"src/lib.rs","text":"duplicate dependency","dependency_paths":["src/config.rs","src/config.rs"]},
            {"primary_path":"src/lib.rs","text":"  \n\t ","dependency_paths":[]},
            {"primary_path":"src/lib.rs","text":"valid lib candidate","dependency_paths":["src/config.rs"]},
            {"primary_path":"src/config.rs","text":"valid config candidate","dependency_paths":[]}
        ]
    }));
    s.record_observation("mixed valid and invalid candidates", "a", "validation")
        .await
        .unwrap();
    s.wait_idle().await;
    assert_eq!(
        s.valid_facets(&f.file).await.unwrap(),
        vec!["valid lib candidate"]
    );
    assert_eq!(
        s.valid_facets(&f.other).await.unwrap(),
        vec!["valid config candidate"]
    );
}

#[tokio::test]
async fn normalized_exact_duplicates_collapse_but_semantic_near_duplicates_append() {
    let f = Fixture::new();
    let g = Arc::new(Generator::default());
    let s = service(&f, g.clone()).await;
    s.record_read(&f.file, "a", "dedupe").await.unwrap();
    s.wait_idle().await;
    g.set(serde_json::json!({
        "schema": crate::prompt::FACET_EXTRACTOR_SCHEMA,
        "facets": [
            {"primary_path":"src/lib.rs","text":"the parser keeps stable ordering","dependency_paths":[]},
            {"primary_path":"src/lib.rs","text":"  the parser   keeps stable ordering  ","dependency_paths":[]},
            {"primary_path":"src/lib.rs","text":"stable ordering is preserved by the parser","dependency_paths":[]}
        ]
    }));
    s.record_observation("durable ordering behavior", "a", "dedupe")
        .await
        .unwrap();
    s.wait_idle().await;
    assert_eq!(
        s.valid_facets(&f.file).await.unwrap(),
        vec![
            "the parser keeps stable ordering",
            "stable ordering is preserved by the parser"
        ]
    );
}

#[tokio::test]
async fn extractor_accepts_more_than_two_facets_up_to_capacity() {
    let f = Fixture::new();
    let g = Arc::new(Generator::default());
    let s = service(&f, g.clone()).await;
    s.record_read(&f.file, "a", "r").await.unwrap();
    s.wait_idle().await;
    g.set(serde_json::json!({"schema":crate::prompt::FACET_EXTRACTOR_SCHEMA,"facets":[{"primary_path":"src/lib.rs","text":"This is a sufficiently durable first observation for the file.","dependency_paths":[]},{"primary_path":"src/lib.rs","text":"This is a sufficiently durable second observation for the file.","dependency_paths":[]},{"primary_path":"src/lib.rs","text":"This is a sufficiently durable third observation for the file.","dependency_paths":[]}]}));
    let before = g.calls();
    s.record_observation("durable observation", "a", "r")
        .await
        .unwrap();
    s.wait_idle().await;
    assert_eq!(g.calls() - before, 1);
    assert_eq!(s.valid_facets(&f.file).await.unwrap().len(), 3);
}
#[tokio::test]
async fn duplicate_before_new_facet_does_not_consume_remaining_capacity() {
    let f = Fixture::new();
    let g = Arc::new(Generator::default());
    let s = service(&f, g.clone()).await;
    s.record_read(&f.file, "a", "seed").await.unwrap();
    s.wait_idle().await;
    let seeded = (0..7)
        .map(|index| {
            serde_json::json!({
                "primary_path": "src/lib.rs",
                "text": format!("seed facet {index}"),
                "dependency_paths": []
            })
        })
        .collect::<Vec<_>>();
    g.set(serde_json::json!({
        "schema": crate::prompt::FACET_EXTRACTOR_SCHEMA,
        "facets": seeded
    }));
    s.record_observation("seed seven facets", "a", "seed")
        .await
        .unwrap();
    s.wait_idle().await;
    assert_eq!(s.valid_facets(&f.file).await.unwrap().len(), 7);

    s.record_read(&f.file, "a", "fill").await.unwrap();
    s.wait_idle().await;
    g.set(serde_json::json!({
        "schema": crate::prompt::FACET_EXTRACTOR_SCHEMA,
        "facets": [
            {"primary_path":"src/lib.rs","text": "seed facet 0", "dependency_paths": []},
            {"primary_path":"src/lib.rs","text": "new facet after duplicate", "dependency_paths": []}
        ]
    }));
    s.record_observation("fill remaining capacity", "a", "fill")
        .await
        .unwrap();
    s.wait_idle().await;
    let facets = s.valid_facets(&f.file).await.unwrap();
    assert_eq!(facets.len(), 8);
    assert_eq!(
        facets.last().map(String::as_str),
        Some("new facet after duplicate")
    );
}
#[tokio::test]
async fn read_summary_is_deterministic_and_stale_dependency_disappears() {
    let f = Fixture::new();
    let g = Arc::new(Generator::default());
    let s = service(&f, g.clone()).await;
    s.record_read(&f.file, "a", "r").await.unwrap();
    s.record_read(&f.other, "a", "r").await.unwrap();
    s.wait_idle().await;
    g.set(serde_json::json!({"schema":crate::prompt::FACET_EXTRACTOR_SCHEMA,"facets":[{"primary_path":"src/lib.rs","text":"The value behavior depends on the configured limit from config.","dependency_paths":["src/config.rs"]}]}));
    s.record_observation("durable observation", "a", "r")
        .await
        .unwrap();
    s.wait_idle().await;
    let before = g.calls();
    let result = s.get_or_generate_summary(&f.file, "a", "r2").await.unwrap();
    assert_eq!(result.facet_count, 1);
    assert!(result
        .summary
        .contains("Additional observations:\n- The value behavior"));
    assert_eq!(g.calls(), before);
    fs::write(&f.other, "pub const LIMIT: u8 = 9;\n").unwrap();
    let stale = s.get_or_generate_summary(&f.file, "a", "r3").await.unwrap();
    assert_eq!(stale.facet_count, 0);
    assert_eq!(stale.summary, "base summary");
}
#[tokio::test]
async fn nested_repo_same_paths_use_unique_workspace_dependency_locators() {
    struct NestedGenerator;
    #[async_trait]
    impl SummaryGenerator for NestedGenerator {
        async fn generate(&self, prompt: &str) -> Result<String> {
            if !prompt.contains(crate::prompt::FACET_EXTRACTOR_SCHEMA) {
                return Ok("base summary".into());
            }
            assert!(prompt.contains("- src/main.rs"));
            assert!(prompt.contains("- nested-a/src/lib.rs"));
            assert!(prompt.contains("- nested-b/src/lib.rs"));
            Ok(serde_json::json!({"schema":crate::prompt::FACET_EXTRACTOR_SCHEMA,"facets":[{"primary_path":"src/main.rs","text":"main depends on nested-a only","dependency_paths":["nested-a/src/lib.rs"]}]}).to_string())
        }
    }
    let temp = TempDir::new().unwrap();
    let workspace = temp.path().join("workspace");
    let primary = workspace.join("src/main.rs");
    let left = workspace.join("nested-a/src/lib.rs");
    let right = workspace.join("nested-b/src/lib.rs");
    for repo in [workspace.join("nested-a"), workspace.join("nested-b")] {
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(repo.join("src")).unwrap();
    }
    fs::create_dir_all(workspace.join("src")).unwrap();
    fs::write(&primary, "fn main() {}\n").unwrap();
    fs::write(&left, "pub fn value() -> u8 { 1 }\n").unwrap();
    fs::write(&right, "pub fn value() -> u8 { 2 }\n").unwrap();
    let service = FileMemoryService::new(
        &workspace,
        temp.path().join("nested.db"),
        config(),
        Arc::new(NestedGenerator),
    )
    .await
    .unwrap();
    for file in [&primary, &left, &right] {
        service.record_read(file, "a", "nested").await.unwrap();
    }
    service.wait_idle().await;
    service
        .record_observation("durable nested dependency", "a", "nested")
        .await
        .unwrap();
    service.wait_idle().await;
    let rows = service.facet_rows(&primary).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].dependencies.len(), 2);
    assert_eq!(rows[0].dependencies[1].path, "src/lib.rs");
    assert_eq!(
        rows[0].dependencies[1].workspace_relative_path,
        "nested-a/src/lib.rs"
    );
    assert_eq!(
        rows[0].dependencies[1].content_hash,
        hash_bytes(&fs::read(&left).unwrap())
    );
    fs::write(&right, "pub fn value() -> u8 { 3 }\n").unwrap();
    assert_eq!(
        service
            .get_or_generate_summary(&primary, "a", "check")
            .await
            .unwrap()
            .facet_count,
        1
    );
    fs::write(&left, "pub fn value() -> u8 { 4 }\n").unwrap();
    assert_eq!(
        service
            .get_or_generate_summary(&primary, "a", "check")
            .await
            .unwrap()
            .facet_count,
        0
    );
}

#[tokio::test]
async fn primary_or_supporting_hash_change_after_extraction_starts_prevents_write() {
    struct BlockingFacetGenerator {
        started: Arc<Notify>,
        release: Arc<Notify>,
    }
    #[async_trait]
    impl SummaryGenerator for BlockingFacetGenerator {
        async fn generate(&self, prompt: &str) -> Result<String> {
            if !prompt.contains(crate::prompt::FACET_EXTRACTOR_SCHEMA) {
                return Ok("base summary".into());
            }
            self.started.notify_one();
            self.release.notified().await;
            Ok(serde_json::json!({
                "schema": crate::prompt::FACET_EXTRACTOR_SCHEMA,
                "facets": [{
                    "primary_path": "src/lib.rs",
                    "text": "lib depends on the config snapshot",
                    "dependency_paths": ["src/config.rs"]
                }]
            })
            .to_string())
        }
    }

    for change_primary in [true, false] {
        let f = Fixture::new();
        let started = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        let generator = Arc::new(BlockingFacetGenerator {
            started: started.clone(),
            release: release.clone(),
        });
        let s = FileMemoryService::new(&f.workspace, &f.db, config(), generator)
            .await
            .unwrap();
        s.record_read(&f.file, "a", "hash-race").await.unwrap();
        s.record_read(&f.other, "a", "hash-race").await.unwrap();
        s.wait_idle().await;
        s.record_observation("durable dependent observation", "a", "hash-race")
            .await
            .unwrap();
        started.notified().await;
        if change_primary {
            fs::write(&f.file, "pub fn value() -> u8 { 2 }\n").unwrap();
        } else {
            fs::write(&f.other, "pub const LIMIT: u8 = 9;\n").unwrap();
        }
        release.notify_one();
        s.wait_idle().await;
        assert_eq!(s.counts().await.unwrap().1, 0);
    }
}

#[tokio::test]
async fn same_run_observation_epochs_commit_in_fifo_order() {
    struct OrderedGenerator {
        first_started: Arc<Barrier>,
        release_first: Arc<Notify>,
        calls: AtomicUsize,
    }
    #[async_trait]
    impl SummaryGenerator for OrderedGenerator {
        async fn generate(&self, prompt: &str) -> Result<String> {
            if !prompt.contains(crate::prompt::FACET_EXTRACTOR_SCHEMA) {
                return Ok("base summary".into());
            }
            let call = self.calls.fetch_add(1, Ordering::SeqCst);
            if call == 0 {
                self.first_started.wait().await;
                self.release_first.notified().await;
            }
            Ok(serde_json::json!({"schema":crate::prompt::FACET_EXTRACTOR_SCHEMA,"facets":[{"primary_path":"src/lib.rs","text":format!("epoch {}",call + 1),"dependency_paths":[]}]}).to_string())
        }
    }
    let f = Fixture::new();
    let first_started = Arc::new(Barrier::new(2));
    let release_first = Arc::new(Notify::new());
    let generator = Arc::new(OrderedGenerator {
        first_started: first_started.clone(),
        release_first: release_first.clone(),
        calls: AtomicUsize::new(0),
    });
    let service = FileMemoryService::new(&f.workspace, &f.db, config(), generator.clone())
        .await
        .unwrap();
    service.record_read(&f.file, "a", "fifo").await.unwrap();
    service.wait_idle().await;
    service
        .record_observation("epoch one", "a", "fifo")
        .await
        .unwrap();
    first_started.wait().await;
    service.record_read(&f.file, "a", "fifo").await.unwrap();
    service
        .record_observation("epoch two", "a", "fifo")
        .await
        .unwrap();
    tokio::task::yield_now().await;
    assert_eq!(
        generator.calls.load(Ordering::SeqCst),
        1,
        "epoch two must not overtake delayed epoch one"
    );
    release_first.notify_waiters();
    service.wait_idle().await;
    assert_eq!(
        service.valid_facets(&f.file).await.unwrap(),
        vec!["epoch 1", "epoch 2"]
    );
}

#[tokio::test]
async fn empty_extractor_is_not_retried() {
    struct Empty {
        calls: AtomicUsize,
    }
    #[async_trait]
    impl SummaryGenerator for Empty {
        async fn generate(&self, p: &str) -> Result<String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if p.contains(crate::prompt::FACET_EXTRACTOR_SCHEMA) {
                Err(FileMemoryError::EmptyResponse)
            } else {
                Ok("base".into())
            }
        }
    }
    let f = Fixture::new();
    let g = Arc::new(Empty {
        calls: AtomicUsize::new(0),
    });
    let s = FileMemoryService::new(&f.workspace, &f.db, config(), g.clone())
        .await
        .unwrap();
    s.record_read(&f.file, "a", "r").await.unwrap();
    s.wait_idle().await;
    let before = g.calls.load(Ordering::SeqCst);
    s.record_observation("durable observation", "a", "r")
        .await
        .unwrap();
    s.wait_idle().await;
    assert_eq!(g.calls.load(Ordering::SeqCst) - before, 1);
}
#[tokio::test]
async fn disabled_and_summary_only_modes_do_not_extract() {
    let f = Fixture::new();
    let g = Arc::new(Generator::default());
    let mut c = config();
    c.facets = false;
    let s = FileMemoryService::new(&f.workspace, &f.db, c, g.clone())
        .await
        .unwrap();
    s.record_read(&f.file, "a", "r").await.unwrap();
    s.wait_idle().await;
    s.record_observation("durable observation", "a", "r")
        .await
        .unwrap();
    s.wait_idle().await;
    assert_eq!(g.calls(), 1);
}
