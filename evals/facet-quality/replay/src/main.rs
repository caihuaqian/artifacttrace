use anyhow::{anyhow, bail, Context, Result};
use artifacttrace_core::{FileMemoryConfig, Settings};
use artifacttrace_file_memory::{FileMemoryError, FileMemoryService, SummaryGenerator};
use artifacttrace_llm::{ChatMessage, LlmError, LlmProvider, OpenAiProvider};
use async_trait::async_trait;
use clap::Parser;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tempfile::TempDir;

const MODEL_ID: &str = "deepseek-v4-pro-tencent";
const AGENT: &str = "facet-quality-replay";

#[derive(Debug, Parser)]
#[command(about = "Replay facet-quality fixtures through the real FileMemoryService producer")]
struct Args {
    /// Non-canonical calibration fixture JSONL.
    #[arg(
        long,
        default_value = "evals/facet-quality/fixtures/calibration/cases.jsonl"
    )]
    input: PathBuf,
    /// Directory receiving cases.jsonl, protocol_failures.jsonl, and generator_calls.jsonl.
    #[arg(long, default_value = "evals/facet-quality/runs/replay")]
    output: PathBuf,
    #[arg(long)]
    case_id: Option<String>,
    #[arg(long)]
    limit: Option<usize>,
    /// Keep per-case workspaces below this directory instead of using auto-deleted tempdirs.
    #[arg(long)]
    workspace: Option<PathBuf>,
    /// ArtifactTrace settings.json. Required by --live.
    #[arg(long)]
    settings: Option<PathBuf>,
    /// Use the configured provider. Without this flag a deterministic fake is used.
    #[arg(long)]
    live: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct FixtureCase {
    case_id: String,
    target_file: String,
    observed_reads: Vec<ObservedRead>,
    observation: String,
    #[serde(default)]
    prior_facets: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct ObservedRead {
    path: String,
    #[allow(dead_code)]
    necessary: bool,
}

#[derive(Debug, Clone, Serialize)]
struct GeneratorCall {
    case_id: String,
    ordinal: usize,
    phase: String,
    max_tokens: usize,
    prompt: String,
    response: Option<String>,
    error: Option<String>,
    input_tokens: Option<u32>,
    output_tokens: Option<u32>,
}

#[derive(Debug, Clone)]
struct DbFacet {
    id: i64,
    facet: String,
    run_id: String,
    agent: String,
    dependencies: Vec<DbDependency>,
    claims: Vec<DbClaim>,
}

#[derive(Debug, Clone)]
struct DbClaim {
    text: String,
    spans: Vec<DbSpan>,
}

#[derive(Debug, Clone)]
struct DbSpan {
    dependency_ordinal: usize,
    start_line: usize,
    end_line: usize,
    quote_sha256: String,
}

#[derive(Debug, Clone)]
struct DbDependency {
    path: String,
    content_hash: String,
    workspace_relative_path: String,
}

struct RecordingGenerator {
    case_id: String,
    inner: Arc<dyn SummaryGenerator>,
    calls: Arc<Mutex<Vec<GeneratorCall>>>,
}

#[async_trait]
impl SummaryGenerator for RecordingGenerator {
    async fn generate(&self, prompt: &str) -> artifacttrace_file_memory::Result<String> {
        let ordinal = self.calls.lock().expect("call lock").len() + 1;
        let phase = prompt_phase(prompt);
        let max_tokens = replay_max_tokens(prompt);
        let result = self.inner.generate(prompt).await;
        let (response, error) = match &result {
            Ok(value) => (Some(value.clone()), None),
            Err(error) => (None, Some(error.to_string())),
        };
        self.calls.lock().expect("call lock").push(GeneratorCall {
            case_id: self.case_id.clone(),
            ordinal,
            phase: phase.into(),
            max_tokens,
            prompt: prompt.into(),
            response,
            error,
            input_tokens: None,
            output_tokens: None,
        });
        result
    }
}

type ReplayProviderFactory =
    dyn Fn(usize) -> artifacttrace_file_memory::Result<Arc<dyn LlmProvider>> + Send + Sync;

struct RecordingLlmGenerator {
    case_id: String,
    provider_factory: Arc<ReplayProviderFactory>,
    calls: Arc<Mutex<Vec<GeneratorCall>>>,
}

#[async_trait]
impl SummaryGenerator for RecordingLlmGenerator {
    async fn generate(&self, prompt: &str) -> artifacttrace_file_memory::Result<String> {
        let ordinal = self.calls.lock().expect("call lock").len() + 1;
        let phase = prompt_phase(prompt);
        let max_tokens = replay_max_tokens(prompt);
        let result = async {
            let provider = (self.provider_factory)(max_tokens)?;
            let response = provider
                .respond(&[ChatMessage::user(prompt)], &[])
                .await
                .map_err(|error| match error {
                    LlmError::EmptyResponse => FileMemoryError::EmptyResponse,
                    error => FileMemoryError::Llm(error.to_string()),
                })?;
            let usage = response.token_usage.clone();
            let text = response
                .as_text()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_string)
                .ok_or(FileMemoryError::EmptyResponse)?;
            Ok::<_, FileMemoryError>((text, usage))
        }
        .await;
        let (value, response, error, input_tokens, output_tokens) = match result {
            Ok((text, usage)) => {
                let input = usage.as_ref().map(|usage| usage.input);
                let output = usage.as_ref().map(|usage| usage.output);
                (Ok(text.clone()), Some(text), None, input, output)
            }
            Err(error) => {
                let message = error.to_string();
                (Err(error), None, Some(message), None, None)
            }
        };
        self.calls.lock().expect("call lock").push(GeneratorCall {
            case_id: self.case_id.clone(),
            ordinal,
            phase: phase.into(),
            max_tokens,
            prompt: prompt.into(),
            response,
            error,
            input_tokens,
            output_tokens,
        });
        value
    }
}

fn replay_max_tokens(prompt: &str) -> usize {
    if prompt.contains("SCHEMA: artifacttrace.facet.verifier.v5") {
        8_000
    } else {
        2_000
    }
}

fn prompt_phase(prompt: &str) -> &'static str {
    if prompt.contains("Provide a concise summary") {
        "base_summary"
    } else if prompt.contains("SCHEMA: artifacttrace.facet.verifier.v5") {
        "facet_verifier_v5"
    } else if prompt.contains("SCHEMA: artifacttrace.facet.extractor.v5") {
        "facet_extractor_v5"
    } else if prompt.contains("SCHEMA: artifacttrace.prism.path_aware_extractor.v4") {
        "prism_extractor_v4"
    } else {
        "aggregate"
    }
}

fn fake_candidates(_prompt: &str) -> String {
    json!({
        "schema": "artifacttrace.facet.extractor.v5",
        "candidates": [{
            "candidate_id": "C0",
            "facet": "The primary file preserves a durable behavior observed by the replay fixture.",
            "claims": [{"claim_id": "C0K0", "text": "the primary file has the observed durable behavior"}]
        }]
    }).to_string()
}

fn accept_all_evidence(prompt: &str) -> String {
    let candidate = prompt
        .lines()
        .find_map(|line| line.strip_prefix("C0: "))
        .unwrap_or("The primary file has a durable behavior observed by the replay fixture.");
    let mut evidence_id = "D0";
    let mut line_no = 1usize;
    let mut quote = "";
    for line in prompt.lines() {
        if let Some(id) = line
            .strip_prefix('[')
            .and_then(|value| value.split(']').next())
        {
            if id.starts_with('D') {
                evidence_id = id;
            }
        }
        if let Some((number, text)) = line.split_once(": ") {
            if let Ok(number) = number.parse::<usize>() {
                line_no = number;
                quote = text;
                break;
            }
        }
    }
    let hash = hash_text(quote);
    json!({
        "schema": "artifacttrace.facet.verifier.v5",
        "results": [{
            "candidate_id": "C0", "decision": "accept", "facet": candidate,
            "claims": [{"claim_id": "C0K0", "text": "the primary file has the observed durable behavior", "spans": [{
                "evidence_id": evidence_id, "start_line": line_no, "end_line": line_no,
                "quote_sha256": hash
            }]}],
            "dependencies": [evidence_id], "transformation": "unchanged"
        }]
    }).to_string()
}

struct FakeGenerator;

#[async_trait]
impl SummaryGenerator for FakeGenerator {
    async fn generate(&self, prompt: &str) -> artifacttrace_file_memory::Result<String> {
        if prompt.contains("Provide a concise summary") {
            let path = prompt
                .lines()
                .find_map(|line| line.strip_prefix("File: "))
                .unwrap_or("file");
            return Ok(format!(
                "Base summary for `{path}` generated by the replay fake."
            ));
        }
        if prompt.contains("SCHEMA: artifacttrace.facet.verifier.v5") {
            return Ok(accept_all_evidence(prompt));
        }
        if prompt.contains("SCHEMA: artifacttrace.facet.extractor.v5") {
            return Ok(fake_candidates(prompt));
        }
        if prompt.contains("SCHEMA: artifacttrace.prism.path_aware_extractor.v4") {
            let primary = prompt
                .split("RECENT FILE PATH ALLOWLIST:\n")
                .nth(1)
                .and_then(|section| section.lines().find_map(|line| line.strip_prefix("- ")))
                .unwrap_or("target.rs");
            return Ok(json!({
                "schema": "artifacttrace.prism.path_aware_extractor.v4",
                "facets": [{
                    "primary_path": primary,
                    "text": "The primary file preserves a durable behavior observed by the replay fixture.",
                    "dependency_paths": []
                }]
            })
            .to_string());
        }
        Ok("Aggregated replay summary containing the generated observations.".into())
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    if args.live && args.settings.is_none() {
        bail!("--settings is required with --live");
    }
    let input = absolute(&args.input)?;
    let fixture_root = input.parent().context("input has no parent")?.to_path_buf();
    let mut fixtures = load_fixtures(&input)?;
    if let Some(id) = &args.case_id {
        fixtures.retain(|case| &case.case_id == id);
        if fixtures.is_empty() {
            bail!("case_id {id:?} was not found");
        }
    }
    if let Some(limit) = args.limit {
        fixtures.truncate(limit);
    }
    fs::create_dir_all(&args.output)?;
    let mut cases = jsonl_writer(args.output.join("cases.jsonl"))?;
    let mut failures = jsonl_writer(args.output.join("protocol_failures.jsonl"))?;
    let mut calls_out = jsonl_writer(args.output.join("generator_calls.jsonl"))?;
    let settings = args
        .settings
        .as_ref()
        .map(|path| Settings::from_file(path))
        .transpose()?;

    for fixture in fixtures {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let result = replay_case(
            &args,
            &fixture_root,
            &fixture,
            settings.as_ref(),
            calls.clone(),
        )
        .await;
        match result {
            Ok(produced) => {
                for case in produced {
                    write_jsonl(&mut cases, &case)?
                }
            }
            Err(error) => write_jsonl(
                &mut failures,
                &json!({
                    "case_id": fixture.case_id,
                    "stage": "producer_replay",
                    "error": format!("{error:#}")
                }),
            )?,
        }
        let recorded = calls.lock().expect("call lock").clone();
        for call in recorded {
            write_jsonl(&mut calls_out, &call)?;
        }
    }
    cases.flush()?;
    failures.flush()?;
    calls_out.flush()?;
    Ok(())
}

async fn replay_case(
    args: &Args,
    fixture_root: &Path,
    fixture: &FixtureCase,
    settings: Option<&Settings>,
    calls: Arc<Mutex<Vec<GeneratorCall>>>,
) -> Result<Vec<Value>> {
    let owned_temp;
    let workspace = if let Some(root) = &args.workspace {
        let path = root.join(safe_case_id(&fixture.case_id));
        if path.exists() {
            bail!("case workspace already exists: {}", path.display());
        }
        fs::create_dir_all(&path)?;
        path
    } else {
        owned_temp = TempDir::new().context("create case tempdir")?;
        owned_temp.path().to_path_buf()
    };
    let source_root = fixture_root;
    let snapshots = materialize_reads(source_root, &workspace, &fixture.observed_reads)?;
    let target = snapshots.get(&fixture.target_file).with_context(|| {
        format!(
            "target {} is absent from observed_reads",
            fixture.target_file
        )
    })?;
    let db = workspace.join("file-memory.sqlite");
    let mut config = settings
        .map(|value| value.file_memory.clone())
        .unwrap_or_default();
    configure_replay(&mut config, settings, args.live)?;
    let generator: Arc<dyn SummaryGenerator> = if args.live {
        live_generator(settings, &config, &fixture.case_id, calls)?
    } else {
        Arc::new(RecordingGenerator {
            case_id: fixture.case_id.clone(),
            inner: Arc::new(FakeGenerator),
            calls,
        })
    };
    let service = FileMemoryService::new(&workspace, &db, config, generator).await?;
    let run_id = format!("replay:{}", fixture.case_id);
    for read in &fixture.observed_reads {
        let content = snapshots
            .get(&read.path)
            .context("materialized snapshot missing")?;
        service
            .record_read_snapshot(
                workspace.join(&read.path),
                content.as_bytes(),
                AGENT,
                &run_id,
            )
            .await
            .with_context(|| format!("record snapshot {}", read.path))?;
    }
    service.wait_idle().await;

    let summary_fingerprint = service.summary_fingerprint().to_string();
    let base_summary = query_summary(&db, &fixture.target_file, &summary_fingerprint)?;
    let pipeline = service.facet_pipeline_fingerprint().to_string();
    seed_prior_facets(
        &db,
        &fixture.target_file,
        target,
        &fixture.prior_facets,
        &summary_fingerprint,
        Some(&pipeline),
    )?;
    let existing_facets = query_facets(&db, &fixture.target_file)?
        .into_iter()
        .map(|facet| facet.facet)
        .collect::<Vec<_>>();
    service
        .record_observation(&fixture.observation, AGENT, &run_id)
        .await?;
    service.wait_idle().await;

    let facets = query_facets(&db, &fixture.target_file)?;
    let emitted = facets
        .iter()
        .filter(|facet| facet.run_id == run_id && facet.agent == AGENT)
        .collect::<Vec<_>>();
    let associated_snapshots = fixture
        .observed_reads
        .iter()
        .filter(|read| read.path != fixture.target_file)
        .map(|read| snapshot_json(&read.path, snapshots.get(&read.path).expect("snapshot")))
        .collect::<Vec<_>>();
    let emitted_values = emitted.iter().map(|facet| {
        let dependencies = facet.dependencies.iter().map(|dependency| {
            let content = snapshots.get(&dependency.workspace_relative_path).cloned().unwrap_or_default();
            json!({"path": dependency.path, "content_hash": dependency.content_hash,
                "snapshot": snapshot_json(&dependency.workspace_relative_path, &content),
                "provenance": {"source": "FileMemoryService SQLite facet_dependencies",
                    "facet_id": facet.id, "workspace_relative_path": dependency.workspace_relative_path}})
        }).collect::<Vec<_>>();
        let claims = facet.claims.iter().map(|claim| json!({
            "text": claim.text,
            "spans": claim.spans.iter().map(|span| json!({
                "dependency_ordinal": span.dependency_ordinal,
                "start_line": span.start_line,
                "end_line": span.end_line,
                "quote_sha256": span.quote_sha256,
            })).collect::<Vec<_>>()
        })).collect::<Vec<_>>();
        json!({"facet": facet.facet, "dependencies": dependencies, "claims": claims,
            "memory_metadata": {"facet_id": facet.id, "database": "isolated-per-case",
                "producer": "artifacttrace_file_memory::FileMemoryService"}})
    }).collect::<Vec<_>>();
    let first = emitted_values.first();
    Ok(vec![json!({
        "case_id": fixture.case_id, "logical_case_id": fixture.case_id, "run_id": run_id,
        "primary_path": fixture.target_file, "primary_snapshot": snapshot_json(&fixture.target_file, target),
        "associated_snapshots": associated_snapshots, "observation": fixture.observation,
        "base_summary": base_summary, "existing_facets": existing_facets,
        "existing_facets_status": "known", "emitted": !emitted_values.is_empty(),
        "facets": emitted_values, "facet": first.map(|value| value["facet"].clone()),
        "dependencies": first.and_then(|value| value["dependencies"].as_array()).cloned().unwrap_or_default(),
        "downstream_events": [], "agent_id": AGENT, "reasoning_epoch": 1,
        "memory_metadata": first.map(|value| value["memory_metadata"].clone())
    })])
}

fn configure_replay(
    config: &mut FileMemoryConfig,
    settings: Option<&Settings>,
    live: bool,
) -> Result<()> {
    config.enabled = true;
    config.facets = true;
    config.max_recent = config.max_recent.max(32);
    if live {
        let settings = settings.context("live settings missing")?;
        config.model = choose_model_key(settings, &config.model)?;
    } else {
        config.model = format!("fake/{MODEL_ID}");
    }
    Ok(())
}

fn choose_model_key(settings: &Settings, configured: &str) -> Result<String> {
    if let Some((provider, model)) = configured.split_once('/') {
        if model == MODEL_ID && settings.get_model(provider, model).is_some() {
            return Ok(configured.into());
        }
    }
    settings
        .model_providers
        .iter()
        .find(|(_, provider)| provider.models.iter().any(|model| model.id == MODEL_ID))
        .map(|(provider, _)| format!("{provider}/{MODEL_ID}"))
        .ok_or_else(|| anyhow!("settings do not define producer model {MODEL_ID}"))
}

fn live_generator(
    settings: Option<&Settings>,
    config: &FileMemoryConfig,
    case_id: &str,
    calls: Arc<Mutex<Vec<GeneratorCall>>>,
) -> Result<Arc<dyn SummaryGenerator>> {
    let settings = settings.context("live settings missing")?;
    let (provider_name, model) = config.model.split_once('/').context("invalid model key")?;
    let provider = settings
        .get_provider(provider_name)
        .context("provider missing")?;
    let base_url = provider.base_url.clone();
    let settings_key = provider.api_key.clone();
    let model = model.to_string();
    let factory: Arc<ReplayProviderFactory> = Arc::new(move |max_tokens| {
        let key = std::env::var("ARTIFACTTRACE_API_KEY")
            .or_else(|_| std::env::var("OPENAI_API_KEY"))
            .unwrap_or_else(|_| settings_key.clone());
        if key.trim().is_empty() {
            return Err(FileMemoryError::Llm("provider API key is empty".into()));
        }
        let llm = OpenAiProvider::new(base_url.clone(), key, model.clone())
            .with_max_tokens(Some(max_tokens as u64));
        Ok(Arc::new(llm) as Arc<dyn LlmProvider>)
    });
    Ok(Arc::new(RecordingLlmGenerator {
        case_id: case_id.into(),
        provider_factory: factory,
        calls,
    }))
}

fn load_fixtures(path: &Path) -> Result<Vec<FixtureCase>> {
    BufReader::new(File::open(path)?)
        .lines()
        .enumerate()
        .map(|(index, line)| {
            let line = line?;
            serde_json::from_str(&line).with_context(|| format!("parse fixture line {}", index + 1))
        })
        .collect()
}

fn materialize_reads(
    source: &Path,
    workspace: &Path,
    reads: &[ObservedRead],
) -> Result<HashMap<String, String>> {
    let mut snapshots = HashMap::new();
    for read in reads {
        validate_relative(&read.path)?;
        let from = source.join(&read.path);
        let content = fs::read_to_string(&from)
            .with_context(|| format!("read fixture source {}", from.display()))?;
        let to = workspace.join(&read.path);
        fs::create_dir_all(to.parent().context("read path has no parent")?)?;
        fs::write(&to, &content)?;
        snapshots.insert(read.path.clone(), content);
    }
    Ok(snapshots)
}

fn validate_relative(value: &str) -> Result<()> {
    let path = Path::new(value);
    if path.is_absolute()
        || path
            .components()
            .any(|part| !matches!(part, std::path::Component::Normal(_)))
    {
        bail!("fixture path is not a safe relative path: {value}");
    }
    Ok(())
}

fn query_summary(db: &Path, path: &str, summary_fingerprint: &str) -> Result<String> {
    let conn = Connection::open(db)?;
    conn.query_row(
        "SELECT summary FROM file_summaries WHERE path=?1 AND generator_fingerprint=?2",
        params![path, summary_fingerprint],
        |row| row.get(0),
    )
    .map_err(Into::into)
}

fn seed_prior_facets(
    db: &Path,
    path: &str,
    content: &str,
    facets: &[String],
    summary_fingerprint: &str,
    pipeline: Option<&str>,
) -> Result<()> {
    if facets.is_empty() {
        return Ok(());
    }
    let mut conn = Connection::open(db)?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    let pipeline = pipeline.context("missing probed facet pipeline fingerprint")?;
    let (repo, hash): (String, String) = conn.query_row(
        "SELECT repo,content_hash FROM file_summaries WHERE path=?1 AND generator_fingerprint=?2",
        params![path, summary_fingerprint],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let expected = hash_text(content);
    if hash != expected {
        bail!("summary hash mismatch while seeding prior facets");
    }
    let tx = conn.transaction()?;
    for facet in facets {
        tx.execute(
            "INSERT INTO file_facets(repo,path,content_hash,summary_fingerprint,facet_pipeline_fingerprint,facet,dependency_digest,run_id,agent,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,'fixture-prior','facet-quality-fixture',0)",
            params![repo, path, hash, summary_fingerprint, pipeline, facet, format!("fixture:{}", hash)],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute("INSERT INTO facet_dependencies(facet_id,ordinal,dependency_repo,dependency_path,dependency_content_hash,workspace_relative_path) VALUES(?1,0,?2,?3,?4,?5)", params![id, repo, path, hash, path])?;
        if table_exists(&tx, "facet_claims")? {
            let claim_column = if table_has_column(&tx, "facet_claims", "claim_text")? {
                "claim_text"
            } else {
                "text"
            };
            tx.execute(
                &format!(
                    "INSERT INTO facet_claims(facet_id,ordinal,{claim_column}) VALUES(?1,0,?2)"
                ),
                params![id, facet],
            )?;
            tx.execute("INSERT INTO facet_claim_spans(facet_id,claim_ordinal,ordinal,dependency_ordinal,start_line,end_line,quote_sha256) VALUES(?1,0,0,0,1,1,?2)", params![id, hash_text(content.lines().next().unwrap_or(""))])?;
        }
    }
    tx.commit()?;
    Ok(())
}

fn table_exists(conn: &Connection, table: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
        [table],
        |row| row.get(0),
    )?)
}

fn table_has_column(conn: &Connection, table: &str, column: &str) -> Result<bool> {
    let mut statement = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let names = statement
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(names.iter().any(|name| name == column))
}

fn query_facets(db: &Path, path: &str) -> Result<Vec<DbFacet>> {
    let conn = Connection::open(db)?;
    let mut statement =
        conn.prepare("SELECT id,facet,run_id,agent FROM file_facets WHERE path=?1 ORDER BY id")?;
    let roots = statement
        .query_map([path], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut dependency = conn.prepare("SELECT dependency_path,dependency_content_hash,workspace_relative_path FROM facet_dependencies WHERE facet_id=?1 ORDER BY ordinal")?;
    let has_claims = table_exists(&conn, "facet_claims")?;
    let claim_column = if has_claims && table_has_column(&conn, "facet_claims", "claim_text")? {
        "claim_text"
    } else {
        "text"
    };
    roots
        .into_iter()
        .map(|(id, facet, run_id, agent)| {
            let dependencies = dependency
                .query_map([id], |row| {
                    Ok(DbDependency {
                        path: row.get(0)?,
                        content_hash: row.get(1)?,
                        workspace_relative_path: row.get(2)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let claims = if has_claims {
                let mut claim = conn.prepare(&format!(
                    "SELECT ordinal,{claim_column} FROM facet_claims WHERE facet_id=?1 ORDER BY ordinal"
                ))?;
                let mut span = conn.prepare("SELECT dependency_ordinal,start_line,end_line,quote_sha256 FROM facet_claim_spans WHERE facet_id=?1 AND claim_ordinal=?2 ORDER BY ordinal")?;
                let claim_rows = claim
                    .query_map([id], |row| {
                        Ok((row.get::<_, usize>(0)?, row.get::<_, String>(1)?))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                claim_rows
                    .into_iter()
                    .map(|(ordinal, text)| {
                        let spans = span
                            .query_map(params![id, ordinal], |row| {
                                Ok(DbSpan {
                                    dependency_ordinal: row.get(0)?,
                                    start_line: row.get(1)?,
                                    end_line: row.get(2)?,
                                    quote_sha256: row.get(3)?,
                                })
                            })?
                            .collect::<rusqlite::Result<Vec<_>>>()?;
                        Ok(DbClaim { text, spans })
                    })
                    .collect::<rusqlite::Result<Vec<_>>>()?
            } else {
                Vec::new()
            };
            Ok(DbFacet {
                id,
                facet,
                run_id,
                agent,
                dependencies,
                claims,
            })
        })
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(Into::into)
}

fn snapshot_json(path: &str, content: &str) -> Value {
    json!({ "path": path, "content": content, "content_hash": hash_text(content) })
}

fn hash_text(content: &str) -> String {
    format!("{:x}", Sha256::digest(content.as_bytes()))
}

fn safe_case_id(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

fn absolute(path: &Path) -> Result<PathBuf> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(std::env::current_dir()?.join(path))
    }
}

fn jsonl_writer(path: PathBuf) -> Result<BufWriter<File>> {
    Ok(BufWriter::new(File::create(path)?))
}

fn write_jsonl(writer: &mut BufWriter<File>, value: &impl Serialize) -> Result<()> {
    serde_json::to_writer(&mut *writer, value)?;
    writer.write_all(b"\n")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_parent_traversal() {
        assert!(validate_relative("../secret").is_err());
        assert!(validate_relative("sources/app.py").is_ok());
    }

    #[test]
    fn chooses_requested_deepseek_model() {
        let settings: Settings = serde_json::from_value(json!({
            "token":"x", "workspacePath":".", "api":{"host":"127.0.0.1","port":1},
            "modelProviders":{"corp":{"baseUrl":"https://example.invalid","apiKey":"", "api":"openai-completions", "models":[{
                "id":MODEL_ID,"name":"DeepSeek","api":"openai-completions","reasoning":true,"input":[],
                "cost":{"input":0,"output":0},"contextWindow":1000,"maxTokens":500
            }]}}
        })).unwrap();
        assert_eq!(
            choose_model_key(&settings, "").unwrap(),
            format!("corp/{MODEL_ID}")
        );
    }

    struct UsageProvider;

    #[async_trait]
    impl LlmProvider for UsageProvider {
        async fn respond(
            &self,
            _messages: &[ChatMessage],
            _tools: &[artifacttrace_llm::ToolDefinition],
        ) -> artifacttrace_llm::Result<artifacttrace_llm::LlmResponse> {
            Ok(artifacttrace_llm::LlmResponse::text_with_usage(
                "recorded response",
                17,
                5,
            ))
        }

        async fn respond_stream(
            &self,
            _messages: &[ChatMessage],
            _tools: &[artifacttrace_llm::ToolDefinition],
        ) -> artifacttrace_llm::Result<
            std::pin::Pin<
                Box<dyn futures::Stream<Item = artifacttrace_llm::LlmStreamChunk> + Send>,
            >,
        > {
            unimplemented!("recording test only exercises respond")
        }

        fn model_name(&self) -> &str {
            "usage-test"
        }
    }

    #[tokio::test]
    async fn replay_case_v5_canary_emits_with_schema_v4_prior() {
        let fixture_root = TempDir::new().unwrap();
        let source = fixture_root.path().join("src/main.rs");
        fs::create_dir_all(source.parent().unwrap()).unwrap();
        fs::write(&source, "pub fn durable() -> bool { true }\n").unwrap();
        let workspaces = TempDir::new().unwrap();
        let args = Args {
            input: PathBuf::new(),
            output: PathBuf::new(),
            case_id: None,
            limit: None,
            workspace: Some(workspaces.path().to_path_buf()),
            settings: None,
            live: false,
        };
        let fixture = FixtureCase {
            case_id: "v5-canary".into(),
            target_file: "src/main.rs".into(),
            observed_reads: vec![ObservedRead {
                path: "src/main.rs".into(),
                necessary: true,
            }],
            observation: "The durable function returns true and exposes a stable behavior.".into(),
            prior_facets: vec!["The primary file already has a separate valid prior fact.".into()],
        };
        let calls = Arc::new(Mutex::new(Vec::new()));
        let cases = replay_case(&args, fixture_root.path(), &fixture, None, calls.clone())
            .await
            .unwrap();
        assert_eq!(cases.len(), 1);
        assert_eq!(cases[0]["emitted"], true);
        assert_eq!(cases[0]["logical_case_id"], "v5-canary");
        assert_eq!(cases[0]["existing_facets"].as_array().unwrap().len(), 1);
        let recorded = calls.lock().unwrap();
        let phases = recorded
            .iter()
            .map(|call| call.phase.as_str())
            .collect::<Vec<_>>();
        assert!(phases.contains(&"prism_extractor_v4"));
        assert!(!phases.contains(&"facet_verifier_v5"));
    }

    #[tokio::test]
    async fn live_recorder_captures_provider_usage() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let generator = RecordingLlmGenerator {
            case_id: "usage-case".into(),
            provider_factory: Arc::new(|_| Ok(Arc::new(UsageProvider))),
            calls: calls.clone(),
        };
        assert_eq!(
            generator
                .generate("Provide a concise summary")
                .await
                .unwrap(),
            "recorded response"
        );
        let calls = calls.lock().unwrap();
        assert_eq!(calls[0].input_tokens, Some(17));
        assert_eq!(calls[0].output_tokens, Some(5));
        assert_eq!(calls[0].max_tokens, 2_000);
    }
}
