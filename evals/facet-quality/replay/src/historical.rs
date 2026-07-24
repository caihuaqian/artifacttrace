use anyhow::{bail, Context, Result};
use artifacttrace_file_memory::prompt::{self, LegacyPrimaryFile, EXTRACTOR_PROMPT_VERSION};
use artifacttrace_llm::{ChatMessage, LlmError, LlmProvider, OpenAiProvider};
use clap::Parser;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

const MODEL: &str = "deepseek-v4-pro-tencent";
const PROFILE: &str = "literature";
const CASES: [&str; 8] = ["D01", "D02", "D03", "D04", "D06", "D07", "D09", "D10"];
const ENDPOINT: &str = "https://aigc.sankuai.com/v1/openai/native";

#[derive(Parser)]
#[command(about = "Audit-first facet-only replay of historical literature-memory extractor calls")]
struct Args {
    #[arg(long)]
    run: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    live: bool,
    #[arg(long)]
    case_id: Vec<String>,
    #[arg(long, default_value = ENDPOINT)]
    endpoint: String,
}

#[derive(Deserialize)]
struct RunRecord {
    stage: String,
    run_id: String,
    output_path: String,
    tool_steps: Vec<ToolStep>,
}

#[derive(Deserialize)]
struct ToolStep {
    tool_name: String,
    result: Value,
}

#[derive(Clone, Deserialize)]
struct MemoryCall {
    task_id: Option<String>,
    phase: String,
    model: String,
    prompt_chars: usize,
    prompt_sha256: String,
    response: Option<Value>,
    input_tokens: Option<u32>,
    output_tokens: Option<u32>,
    reasoning_tokens: Option<u32>,
}

#[derive(Clone)]
struct HistoricalFacet {
    ordinal: i64,
    path: String,
    text: String,
    run_id: String,
}

#[derive(Serialize)]
struct PerFileCall {
    primary_path: String,
    supporting_paths: Vec<String>,
    prompt_chars: usize,
    prompt_sha256: String,
    response_text: Option<String>,
    response_json: Option<Value>,
    input_tokens: Option<u32>,
    output_tokens: Option<u32>,
    error: Option<String>,
    outcome: &'static str,
}

#[derive(Serialize)]
struct AuditRecord {
    schema: &'static str,
    case_id: String,
    historical_run_id: String,
    model: &'static str,
    prompt_builder: &'static str,
    ordered_recent_paths: Vec<String>,
    base_summaries: BTreeMap<String, String>,
    existing_facets: BTreeMap<String, Vec<String>>,
    observation: String,
    old_prompt_chars: usize,
    old_prompt_sha256: String,
    expected_old_prompt_chars: usize,
    expected_old_prompt_sha256: String,
    old_prompt_match: bool,
    per_file_calls: Vec<PerFileCall>,
    old_response: Option<Value>,
    old_input_tokens: Option<u32>,
    old_output_tokens: Option<u32>,
    old_reasoning_tokens: Option<u32>,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    if args.output.exists() {
        bail!("output directory already exists: {}", args.output.display());
    }
    fs::create_dir_all(&args.output)?;
    let run = absolute(&args.run)?;
    let selected = selected_cases(&args.case_id)?;
    let runs = load_runs(&run.join("runs.jsonl"))?;
    let calls = load_calls(&run.join("memory_calls.jsonl"))?;
    let (summaries, facets) = load_database(&run.join("file-memory.sqlite3"))?;
    let mut records = Vec::new();
    for case_id in selected {
        records.push(reconstruct(
            &run, case_id, &runs, &calls, &summaries, &facets,
        )?);
    }
    let verified = records
        .iter()
        .filter(|record| record.old_prompt_match)
        .count();
    let manifest = serde_json::json!({
        "schema": "artifacttrace.historical-facet-replay.manifest.v1",
        "source_run": run,
        "model": MODEL,
        "prompt_builder": EXTRACTOR_PROMPT_VERSION,
        "case_ids": records.iter().map(|record| record.case_id.as_str()).collect::<Vec<_>>(),
        "case_count": records.len(),
        "old_prompt_verified": verified,
        "summary_calls": 0,
        "live": args.live,
        "status": if verified == records.len() { "reconstructed" } else { "blocked" }
    });
    write_pretty(args.output.join("manifest.json"), &manifest)?;
    write_jsonl(args.output.join("cases.jsonl"), &records)?;
    if verified != records.len() {
        bail!(
            "old prompt verification failed: {verified}/{}",
            records.len()
        );
    }
    if args.live {
        let key = std::env::var("ARTIFACTTRACE_API_KEY")
            .or_else(|_| std::env::var("ANTHROPIC_API_KEY"))
            .context("ARTIFACTTRACE_API_KEY or gateway-injected ANTHROPIC_API_KEY is required for --live")?;
        if key.trim().is_empty() {
            bail!("injected API key is empty");
        }
        let provider = OpenAiProvider::new(args.endpoint, key, MODEL.into())
            .with_max_tokens(Some(artifacttrace_file_memory::AIGC_COMPAT_MAX_TOKENS));
        for record in &mut records {
            let prompts = record
                .per_file_calls
                .iter()
                .map(|call| build_per_file_prompt(record, &call.primary_path))
                .collect::<Vec<_>>();
            for (call, prompt) in record.per_file_calls.iter_mut().zip(prompts) {
                match provider.respond(&[ChatMessage::user(&prompt)], &[]).await {
                    Ok(response) => {
                        let usage = response.token_usage.clone();
                        call.input_tokens = usage.as_ref().map(|value| value.input);
                        call.output_tokens = usage.as_ref().map(|value| value.output);
                        call.response_text = response.as_text().map(str::to_string);
                        call.response_json = call
                            .response_text
                            .as_deref()
                            .and_then(|text| serde_json::from_str(text.trim()).ok());
                        call.outcome = if emitted(call.response_json.as_ref()) {
                            "emit"
                        } else {
                            "skip"
                        };
                    }
                    Err(error) => {
                        call.error = Some(match error {
                            LlmError::EmptyResponse => "empty response".into(),
                            other => other.to_string(),
                        });
                        call.outcome = "error";
                    }
                }
            }
        }
        write_jsonl(args.output.join("cases.jsonl"), &records)?;
    }
    let manifest = serde_json::json!({
        "schema": "artifacttrace.historical-facet-replay.manifest.v1",
        "source_run": run,
        "model": MODEL,
        "prompt_builder": EXTRACTOR_PROMPT_VERSION,
        "case_ids": records.iter().map(|record| record.case_id.as_str()).collect::<Vec<_>>(),
        "case_count": records.len(),
        "per_file_call_count": records.iter().map(|record| record.per_file_calls.len()).sum::<usize>(),
        "old_prompt_verified": verified,
        "summary_calls": 0,
        "live": args.live,
        "status": if verified == records.len() { "completed" } else { "blocked" }
    });
    write_pretty(args.output.join("manifest.json"), &manifest)?;
    Ok(())
}

fn reconstruct(
    root: &Path,
    case_id: &str,
    runs: &BTreeMap<String, RunRecord>,
    calls: &BTreeMap<String, MemoryCall>,
    summaries: &BTreeMap<String, String>,
    facets: &[HistoricalFacet],
) -> Result<AuditRecord> {
    let run = runs
        .get(case_id)
        .with_context(|| format!("missing run {case_id}"))?;
    let call = calls
        .get(case_id)
        .with_context(|| format!("missing call {case_id}"))?;
    if call.model != MODEL {
        bail!("{case_id}: historical model is {}", call.model);
    }
    let ordered_recent_paths = infer_recent_paths(run, call, summaries, facets, root)?;
    let stage = stage_ordinal(case_id)?;
    let base_summaries = ordered_recent_paths
        .iter()
        .map(|path| {
            Ok((
                path.clone(),
                summaries.get(path).context("summary missing")?.clone(),
            ))
        })
        .collect::<Result<BTreeMap<_, _>>>()?;
    let existing_facets = existing_for(&ordered_recent_paths, stage, facets);
    let observation = fs::read_to_string(root.join("workspace").join(&run.output_path))?;
    let old_prompt = old_prompt(
        &observation,
        &ordered_recent_paths,
        &base_summaries,
        &existing_facets,
    );
    let runtime_paths = runtime_read_paths(run, &ordered_recent_paths);
    let per_file_calls = runtime_paths
        .iter()
        .map(|path| {
            let supporting_paths = runtime_paths
                .iter()
                .filter(|other| *other != path)
                .cloned()
                .collect::<Vec<_>>();
            let new_prompt = prompt::legacy_per_file_facets(
                PROFILE,
                &observation,
                LegacyPrimaryFile {
                    path,
                    summary: &base_summaries[path],
                    facets: &existing_facets[path],
                },
                &supporting_paths,
            );
            PerFileCall {
                primary_path: path.clone(),
                supporting_paths,
                prompt_chars: new_prompt.chars().count(),
                prompt_sha256: sha256(&new_prompt),
                response_text: None,
                response_json: None,
                input_tokens: None,
                output_tokens: None,
                error: None,
                outcome: "not-called",
            }
        })
        .collect();
    Ok(AuditRecord {
        schema: "artifacttrace.historical-facet-replay.case.v1",
        case_id: case_id.into(),
        historical_run_id: run.run_id.clone(),
        model: MODEL,
        prompt_builder: EXTRACTOR_PROMPT_VERSION,
        ordered_recent_paths,
        base_summaries,
        existing_facets,
        observation,
        old_prompt_chars: old_prompt.chars().count(),
        old_prompt_sha256: sha256(&old_prompt),
        expected_old_prompt_chars: call.prompt_chars,
        expected_old_prompt_sha256: call.prompt_sha256.clone(),
        old_prompt_match: old_prompt.chars().count() == call.prompt_chars
            && sha256(&old_prompt) == call.prompt_sha256,
        per_file_calls,
        old_response: call.response.clone(),
        old_input_tokens: call.input_tokens,
        old_output_tokens: call.output_tokens,
        old_reasoning_tokens: call.reasoning_tokens,
    })
}

fn runtime_read_paths(run: &RunRecord, reconstructed: &[String]) -> Vec<String> {
    let allowed = reconstructed.iter().cloned().collect::<BTreeSet<_>>();
    let mut paths = Vec::new();
    for step in &run.tool_steps {
        if step.tool_name != "read_file" {
            continue;
        }
        let Some(path) = step.result.get("path").and_then(Value::as_str) else {
            continue;
        };
        if allowed.contains(path) {
            if let Some(index) = paths.iter().position(|value| value == path) {
                paths.remove(index);
            }
            paths.push(path.to_string());
        }
    }
    paths
}

fn infer_recent_paths(
    run: &RunRecord,
    call: &MemoryCall,
    summaries: &BTreeMap<String, String>,
    facets: &[HistoricalFacet],
    root: &Path,
) -> Result<Vec<String>> {
    let mut candidates = Vec::new();
    for step in &run.tool_steps {
        if !matches!(step.tool_name.as_str(), "read_file" | "read_summary") {
            continue;
        }
        let Some(path) = step.result.get("path").and_then(Value::as_str) else {
            continue;
        };
        if summaries.contains_key(path) {
            if let Some(index) = candidates.iter().position(|value| value == path) {
                candidates.remove(index);
            }
            candidates.push(path.to_string());
        }
    }
    let observation = fs::read_to_string(root.join("workspace").join(&run.output_path))?;
    let stage = stage_ordinal(&run.stage)?;
    let mut matches = Vec::new();
    for mask in 1usize..(1usize << candidates.len()) {
        let paths = candidates
            .iter()
            .enumerate()
            .filter(|(index, _)| mask & (1 << index) != 0)
            .map(|(_, path)| path.clone())
            .collect::<Vec<_>>();
        let base = paths
            .iter()
            .map(|path| (path.clone(), summaries[path].clone()))
            .collect::<BTreeMap<_, _>>();
        let existing = existing_for(&paths, stage, facets);
        let prompt = old_prompt(&observation, &paths, &base, &existing);
        if prompt.chars().count() == call.prompt_chars && sha256(&prompt) == call.prompt_sha256 {
            matches.push(paths);
        }
    }
    if matches.len() != 1 {
        bail!(
            "{}: expected one mechanical recent-path reconstruction, found {}",
            run.stage,
            matches.len()
        );
    }
    Ok(matches.remove(0))
}

fn existing_for(
    paths: &[String],
    stage: usize,
    facets: &[HistoricalFacet],
) -> BTreeMap<String, Vec<String>> {
    paths
        .iter()
        .map(|path| {
            let values = facets
                .iter()
                .filter(|facet| facet.path == *path && facet_stage(&facet.run_id) < stage)
                .map(|facet| facet.text.clone())
                .collect();
            (path.clone(), values)
        })
        .collect()
}

fn old_prompt(
    observation: &str,
    paths: &[String],
    summaries: &BTreeMap<String, String>,
    facets: &BTreeMap<String, Vec<String>>,
) -> String {
    let files = paths
        .iter()
        .map(|path| {
            let prior = if facets[path].is_empty() {
                "(none)".into()
            } else {
                facets[path]
                    .iter()
                    .map(|value| format!("- {value}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            format!(
                "PATH: {path}\nBASE SUMMARY:\n{}\nEXISTING FACETS:\n{prior}",
                summaries[path]
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    format!(
        "SCHEMA: artifacttrace.prism.extractor.v2\nPROFILE: literature\nSelect at most one primary file from the exact PATH allowlist and extract new durable document-owned observations such as findings, conditions, definitions, limitations, and cross-document relationships. Do not repeat an existing facet. Facet text must be non-empty. A dependency_paths array may contain any unique supporting exact PATH values from RECENT FILES; do not include primary_path there. Return strict JSON only, with no unknown fields, markdown, or trailing text. If no durable observation exists, set primary_path to null and facets to []. Non-empty facets require a non-null primary_path.\n\nRECENT FILES:\n{files}\n\nOBSERVATION:\n{observation}\n\nReturn exactly: {{\"schema\":\"artifacttrace.prism.extractor.v2\",\"primary_path\":\"path/or/null\",\"facets\":[{{\"text\":\"One durable observation.\",\"dependency_paths\":[\"supporting/path\"]}}]}}\nJSON:"
    )
}

fn build_per_file_prompt(record: &AuditRecord, primary_path: &str) -> String {
    let supporting_paths = record
        .ordered_recent_paths
        .iter()
        .filter(|path| path.as_str() != primary_path)
        .cloned()
        .collect::<Vec<_>>();
    prompt::legacy_per_file_facets(
        PROFILE,
        &record.observation,
        LegacyPrimaryFile {
            path: primary_path,
            summary: &record.base_summaries[primary_path],
            facets: &record.existing_facets[primary_path],
        },
        &supporting_paths,
    )
}

fn selected_cases(values: &[String]) -> Result<Vec<&'static str>> {
    if values.is_empty() {
        return Ok(CASES.to_vec());
    }
    let requested = values.iter().map(String::as_str).collect::<BTreeSet<_>>();
    for value in &requested {
        if !CASES.contains(value) {
            bail!("unsupported case_id {value}");
        }
    }
    Ok(CASES
        .into_iter()
        .filter(|value| requested.contains(value))
        .collect())
}

fn load_runs(path: &Path) -> Result<BTreeMap<String, RunRecord>> {
    load_jsonl(path)?
        .into_iter()
        .map(|record: RunRecord| Ok((record.stage.clone(), record)))
        .collect()
}

fn load_calls(path: &Path) -> Result<BTreeMap<String, MemoryCall>> {
    load_jsonl(path)?
        .into_iter()
        .filter(|record: &MemoryCall| record.phase == "facet_extractor_v2")
        .map(|record| {
            Ok((
                record
                    .task_id
                    .clone()
                    .context("extractor task_id missing")?,
                record,
            ))
        })
        .collect()
}

fn load_database(path: &Path) -> Result<(BTreeMap<String, String>, Vec<HistoricalFacet>)> {
    let connection = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let summaries = connection
        .prepare("SELECT path,summary FROM file_summaries")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<BTreeMap<_, _>>>()?;
    let facets = connection
        .prepare("SELECT id,path,facet,run_id FROM file_facets ORDER BY id")?
        .query_map([], |row| {
            Ok(HistoricalFacet {
                ordinal: row.get(0)?,
                path: row.get(1)?,
                text: row.get(2)?,
                run_id: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for pair in facets.windows(2) {
        if pair[0].ordinal >= pair[1].ordinal {
            bail!("facet SQLite order is not strictly increasing");
        }
    }
    Ok((summaries, facets))
}

fn load_jsonl<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<Vec<T>> {
    BufReader::new(File::open(path)?)
        .lines()
        .enumerate()
        .map(|(index, line)| {
            serde_json::from_str(&line?)
                .with_context(|| format!("parse {} line {}", path.display(), index + 1))
        })
        .collect()
}

fn stage_ordinal(value: &str) -> Result<usize> {
    value
        .strip_prefix('D')
        .context("invalid stage")?
        .parse()
        .context("invalid stage ordinal")
}

fn facet_stage(run_id: &str) -> usize {
    run_id
        .rsplit_once('D')
        .and_then(|(_, value)| value.parse().ok())
        .unwrap_or(usize::MAX)
}

fn emitted(value: Option<&Value>) -> bool {
    value
        .and_then(|value| value.get("facets"))
        .and_then(Value::as_array)
        .is_some_and(|values| !values.is_empty())
}

fn sha256(value: &str) -> String {
    format!("{:x}", Sha256::digest(value.as_bytes()))
}

fn absolute(path: &Path) -> Result<PathBuf> {
    Ok(if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    })
}

fn write_pretty(path: PathBuf, value: &impl Serialize) -> Result<()> {
    fs::write(path, serde_json::to_vec_pretty(value)?)?;
    Ok(())
}

fn write_jsonl(path: PathBuf, values: &[impl Serialize]) -> Result<()> {
    let mut writer = BufWriter::new(File::create(path)?);
    for value in values {
        serde_json::to_writer(&mut writer, value)?;
        writer.write_all(b"\n")?;
    }
    writer.flush()?;
    Ok(())
}
