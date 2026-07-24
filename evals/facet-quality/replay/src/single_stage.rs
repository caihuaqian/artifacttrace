use anyhow::{bail, Context, Result};
use artifacttrace_file_memory::prompt::{self, EXTRACTOR_PROMPT_VERSION, FACET_EXTRACTOR_SCHEMA};
use artifacttrace_file_memory::AIGC_COMPAT_MAX_TOKENS;
use artifacttrace_llm::{ChatMessage, LlmProvider, OpenAiProvider, TokenUsage};
use clap::Parser;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

const DEFAULT_MODEL: &str = "gpt-5.5";
const DEFAULT_ENDPOINT: &str = "https://aigc.sankuai.com/v1/openai/native";
const PROFILE: &str = "literature";

#[derive(Debug, Parser)]
#[command(about = "Replay completed runs through the production single-stage facet prompt")]
struct Args {
    #[arg(long)]
    run: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    live: bool,
    #[arg(long)]
    case_id: Vec<String>,
    #[arg(long, default_value = DEFAULT_MODEL)]
    model: String,
    #[arg(long, default_value = DEFAULT_ENDPOINT)]
    endpoint: String,
}

#[derive(Debug, Deserialize)]
struct RunRecord {
    stage: String,
    run_id: String,
    status: Value,
    output_path: String,
    tool_steps: Vec<ToolStep>,
}

#[derive(Debug, Deserialize)]
struct ToolStep {
    tool_name: String,
    result: Value,
}

#[derive(Debug, Serialize)]
struct ReplayCase {
    schema: &'static str,
    case_id: String,
    historical_run_id: String,
    ordered_recent_paths: Vec<String>,
    observation_path: String,
    observation_chars: usize,
    observation_sha256: String,
    prompt: String,
    prompt_chars: usize,
    prompt_sha256: String,
    base_summary_included: bool,
    existing_facets_included: bool,
    response: Option<String>,
    response_chars: Option<usize>,
    response_sha256: Option<String>,
    usage: Option<TokenUsage>,
    finish_reason: Option<String>,
    parse: ParseAudit,
    error: Option<String>,
}

#[derive(Debug, Default, Serialize)]
struct ParseAudit {
    strict_schema_valid: bool,
    parse_error: Option<String>,
    candidate_count: Option<usize>,
    candidates: Vec<CandidateAudit>,
    mechanically_valid_count: usize,
    mechanically_invalid_count: usize,
}

#[derive(Debug, Serialize)]
struct CandidateAudit {
    ordinal: usize,
    primary_path: Option<String>,
    text: Option<String>,
    dependency_paths: Option<Vec<String>>,
    primary_valid: bool,
    text_valid: bool,
    dependencies_valid: bool,
    mechanically_valid: bool,
    violations: Vec<&'static str>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtractorOutput {
    schema: String,
    facets: Vec<ExtractorCandidate>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtractorCandidate {
    primary_path: String,
    text: String,
    dependency_paths: Vec<String>,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    if args.output.exists() {
        bail!("output directory already exists: {}", args.output.display());
    }
    let run = absolute(&args.run)?;
    let records = select_records(load_jsonl(&run.join("runs.jsonl"))?, &args.case_id)?;
    if records.is_empty() {
        bail!("no completed run records selected");
    }
    fs::create_dir_all(&args.output)?;

    let provider = if args.live {
        let key = std::env::var("ARTIFACTTRACE_API_KEY")
            .context("ARTIFACTTRACE_API_KEY is required for --live")?;
        if key.trim().is_empty() {
            bail!("ARTIFACTTRACE_API_KEY is empty");
        }
        Some(
            OpenAiProvider::new(args.endpoint.clone(), key, args.model.clone())
                .with_max_tokens(Some(AIGC_COMPAT_MAX_TOKENS)),
        )
    } else {
        None
    };

    let mut cases = Vec::with_capacity(records.len());
    for record in records {
        let mut case = reconstruct(&run, record)?;
        if let Some(provider) = &provider {
            call_live(provider, &mut case).await;
        }
        cases.push(case);
    }
    write_jsonl(args.output.join("cases.jsonl"), &cases)?;
    let valid = cases
        .iter()
        .map(|case| case.parse.mechanically_valid_count)
        .sum::<usize>();
    let invalid = cases
        .iter()
        .map(|case| case.parse.mechanically_invalid_count)
        .sum::<usize>();
    let manifest = serde_json::json!({
        "schema": "artifacttrace.single-stage-facet-replay.manifest.v1",
        "source_run": run,
        "model": args.model,
        "endpoint": args.endpoint,
        "live": args.live,
        "prompt_builder": EXTRACTOR_PROMPT_VERSION,
        "extractor_schema": FACET_EXTRACTOR_SCHEMA,
        "max_tokens": AIGC_COMPAT_MAX_TOKENS,
        "summary_calls": 0,
        "base_summaries_included": false,
        "existing_facets_included": false,
        "case_ids": cases.iter().map(|case| case.case_id.as_str()).collect::<Vec<_>>(),
        "case_count": cases.len(),
        "prompt_count": cases.len(),
        "strict_schema_valid_count": cases.iter().filter(|case| case.parse.strict_schema_valid).count(),
        "mechanically_valid_candidate_count": valid,
        "mechanically_invalid_candidate_count": invalid,
        "error_count": cases.iter().filter(|case| case.error.is_some()).count(),
    });
    write_pretty(args.output.join("manifest.json"), &manifest)?;
    Ok(())
}

fn reconstruct(root: &Path, record: RunRecord) -> Result<ReplayCase> {
    let ordered_recent_paths = successful_read_paths(&record.tool_steps);
    if ordered_recent_paths.is_empty() {
        bail!(
            "{} has no successful read_file/read_summary paths",
            record.stage
        );
    }
    let observation_path = root.join("workspace").join(&record.output_path);
    let observation = fs::read_to_string(&observation_path)
        .with_context(|| format!("read observation {}", observation_path.display()))?;
    let prompt = prompt::facets(PROFILE, &observation, &ordered_recent_paths);
    Ok(ReplayCase {
        schema: "artifacttrace.single-stage-facet-replay.case.v1",
        case_id: record.stage,
        historical_run_id: record.run_id,
        ordered_recent_paths,
        observation_path: record.output_path,
        observation_chars: observation.chars().count(),
        observation_sha256: sha256(&observation),
        prompt_chars: prompt.chars().count(),
        prompt_sha256: sha256(&prompt),
        base_summary_included: false,
        existing_facets_included: false,
        prompt,
        response: None,
        response_chars: None,
        response_sha256: None,
        usage: None,
        finish_reason: None,
        parse: ParseAudit::default(),
        error: None,
    })
}

async fn call_live(provider: &OpenAiProvider, case: &mut ReplayCase) {
    match provider
        .respond(&[ChatMessage::user(&case.prompt)], &[])
        .await
    {
        Ok(raw) => {
            case.usage = raw.token_usage.clone();
            case.finish_reason = raw.finish_reason.clone();
            let Some(response) = raw.as_text().map(str::to_string) else {
                case.error = Some("provider returned a non-text response".into());
                return;
            };
            case.response_chars = Some(response.chars().count());
            case.response_sha256 = Some(sha256(&response));
            case.parse = audit_response(&response, &case.ordered_recent_paths);
            case.response = Some(response);
        }
        Err(error) => case.error = Some(error.to_string()),
    }
}

fn successful_read_paths(steps: &[ToolStep]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut paths = Vec::new();
    for step in steps {
        if !matches!(step.tool_name.as_str(), "read_file" | "read_summary") {
            continue;
        }
        let Some(result) = step.result.as_object() else {
            continue;
        };
        if result.get("error").is_some_and(|value| !value.is_null())
            || result.get("success") == Some(&Value::Bool(false))
        {
            continue;
        }
        let Some(path) = result.get("path").and_then(Value::as_str) else {
            continue;
        };
        if seen.insert(path.to_string()) {
            paths.push(path.to_string());
        }
    }
    paths
}

fn audit_response(text: &str, allowlist: &[String]) -> ParseAudit {
    let parsed = strict_parse::<ExtractorOutput>(text);
    let output = match parsed {
        Ok(output) if output.schema == FACET_EXTRACTOR_SCHEMA => output,
        Ok(output) => {
            return ParseAudit {
                parse_error: Some(format!("unexpected schema {:?}", output.schema)),
                ..Default::default()
            };
        }
        Err(error) => {
            return ParseAudit {
                parse_error: Some(error),
                ..Default::default()
            };
        }
    };
    let allowed = allowlist
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    let candidates = output
        .facets
        .into_iter()
        .enumerate()
        .map(|(ordinal, candidate)| audit_candidate(ordinal, candidate, &allowed))
        .collect::<Vec<_>>();
    let valid = candidates
        .iter()
        .filter(|candidate| candidate.mechanically_valid)
        .count();
    ParseAudit {
        strict_schema_valid: true,
        parse_error: None,
        candidate_count: Some(candidates.len()),
        mechanically_valid_count: valid,
        mechanically_invalid_count: candidates.len() - valid,
        candidates,
    }
}

fn audit_candidate(
    ordinal: usize,
    candidate: ExtractorCandidate,
    allowed: &BTreeSet<&str>,
) -> CandidateAudit {
    let primary_valid = allowed.contains(candidate.primary_path.as_str());
    let text_valid = !candidate
        .text
        .split_whitespace()
        .collect::<String>()
        .is_empty();
    let mut seen = BTreeSet::new();
    let dependencies_known = candidate
        .dependency_paths
        .iter()
        .all(|path| allowed.contains(path.as_str()));
    let primary_not_dependency = candidate
        .dependency_paths
        .iter()
        .all(|path| path != &candidate.primary_path);
    let dependencies_unique = candidate
        .dependency_paths
        .iter()
        .all(|path| seen.insert(path));
    let dependencies_valid = dependencies_known && primary_not_dependency && dependencies_unique;
    let mut violations = Vec::new();
    if !primary_valid {
        violations.push("unknown_primary");
    }
    if !text_valid {
        violations.push("empty_text");
    }
    if !dependencies_known {
        violations.push("unknown_dependency");
    }
    if !primary_not_dependency {
        violations.push("primary_as_dependency");
    }
    if !dependencies_unique {
        violations.push("duplicate_dependency");
    }
    CandidateAudit {
        ordinal,
        primary_path: Some(candidate.primary_path),
        text: Some(candidate.text),
        dependency_paths: Some(candidate.dependency_paths),
        primary_valid,
        text_valid,
        dependencies_valid,
        mechanically_valid: primary_valid && text_valid && dependencies_valid,
        violations,
    }
}

fn strict_parse<T: for<'de> Deserialize<'de>>(text: &str) -> std::result::Result<T, String> {
    let mut deserializer = serde_json::Deserializer::from_str(text);
    let value = T::deserialize(&mut deserializer).map_err(|error| error.to_string())?;
    deserializer.end().map_err(|error| error.to_string())?;
    Ok(value)
}

fn select_records(records: Vec<RunRecord>, requested: &[String]) -> Result<Vec<RunRecord>> {
    let requested = requested
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    let mut selected = records
        .into_iter()
        .filter(|record| is_completed(&record.status))
        .filter(|record| requested.is_empty() || requested.contains(record.stage.as_str()))
        .collect::<Vec<_>>();
    selected.sort_by_key(|record| stage_ordinal(&record.stage).unwrap_or(usize::MAX));
    if !requested.is_empty() {
        let found = selected
            .iter()
            .map(|record| record.stage.as_str())
            .collect::<BTreeSet<_>>();
        let missing = requested.difference(&found).copied().collect::<Vec<_>>();
        if !missing.is_empty() {
            bail!(
                "requested completed case_id values not found: {}",
                missing.join(", ")
            );
        }
    }
    Ok(selected)
}

fn is_completed(status: &Value) -> bool {
    status.as_str() == Some("completed")
        || status.get("status").and_then(Value::as_str) == Some("completed")
}

fn stage_ordinal(value: &str) -> Option<usize> {
    value.strip_prefix('D')?.parse().ok()
}

fn load_jsonl<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<Vec<T>> {
    BufReader::new(File::open(path).with_context(|| format!("open {}", path.display()))?)
        .lines()
        .enumerate()
        .map(|(index, line)| {
            serde_json::from_str(&line?)
                .with_context(|| format!("parse {} line {}", path.display(), index + 1))
        })
        .collect()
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

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn successful_reads_are_first_seen_ordered_and_deduplicated() {
        let steps = vec![
            step("read_summary", serde_json::json!({"path":"b.rs"})),
            step("read_file", serde_json::json!({"path":"a.rs"})),
            step("read_summary", serde_json::json!({"path":"b.rs"})),
            step(
                "read_file",
                serde_json::json!({"path":"bad.rs","error":"no"}),
            ),
            step(
                "read_file",
                serde_json::json!({"path":"c.rs","success":false}),
            ),
        ];
        assert_eq!(successful_read_paths(&steps), vec!["b.rs", "a.rs"]);
    }

    #[test]
    fn ten_completed_rounds_make_ten_summary_free_prompts() {
        let root = TempDir::new().unwrap();
        fs::create_dir_all(root.path().join("workspace/artifacts")).unwrap();
        let mut records = Vec::new();
        for ordinal in 1..=10 {
            let stage = format!("D{ordinal:02}");
            fs::write(
                root.path().join(format!("workspace/artifacts/{stage}.md")),
                format!("observation {ordinal}"),
            )
            .unwrap();
            records.push(RunRecord {
                stage: stage.clone(),
                run_id: format!("run-{stage}"),
                status: Value::String("completed".into()),
                output_path: format!("artifacts/{stage}.md"),
                tool_steps: vec![
                    step("read_summary", serde_json::json!({"path":"CORPUS.md"})),
                    step("read_file", serde_json::json!({"path":"papers/P01.txt"})),
                ],
            });
        }
        let selected = select_records(records, &[]).unwrap();
        let cases = selected
            .into_iter()
            .map(|record| reconstruct(root.path(), record).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(cases.len(), 10);
        for case in cases {
            assert_eq!(
                case.ordered_recent_paths,
                vec!["CORPUS.md", "papers/P01.txt"]
            );
            assert!(case.prompt.contains(FACET_EXTRACTOR_SCHEMA));
            assert!(!case.prompt.contains("BASE SUMMARY"));
            assert!(!case.prompt.contains("EXISTING FACETS"));
            assert!(!case.base_summary_included);
            assert!(!case.existing_facets_included);
        }
    }

    #[test]
    fn strict_parse_and_candidate_validation_are_independent() {
        let response = serde_json::json!({
            "schema": FACET_EXTRACTOR_SCHEMA,
            "facets": [
                {"primary_path":"a.rs","text":"valid","dependency_paths":["b.rs"]},
                {"primary_path":"missing.rs","text":"bad","dependency_paths":[]},
                {"primary_path":"b.rs","text":" ","dependency_paths":["b.rs","x.rs","x.rs"]}
            ]
        })
        .to_string();
        let audit = audit_response(&response, &["a.rs".into(), "b.rs".into()]);
        assert!(audit.strict_schema_valid);
        assert_eq!(audit.candidate_count, Some(3));
        assert_eq!(audit.mechanically_valid_count, 1);
        assert_eq!(audit.mechanically_invalid_count, 2);
        assert_eq!(
            audit.candidates[2].violations,
            vec![
                "empty_text",
                "unknown_dependency",
                "primary_as_dependency",
                "duplicate_dependency"
            ]
        );
    }

    #[test]
    fn rejects_unknown_fields_and_trailing_data() {
        let unknown =
            format!("{{\"schema\":\"{FACET_EXTRACTOR_SCHEMA}\",\"facets\":[],\"extra\":1}}");
        assert!(!audit_response(&unknown, &[]).strict_schema_valid);
        let trailing =
            format!("{{\"schema\":\"{FACET_EXTRACTOR_SCHEMA}\",\"facets\":[]}} trailing");
        assert!(!audit_response(&trailing, &[]).strict_schema_valid);
    }

    fn step(tool_name: &str, result: Value) -> ToolStep {
        ToolStep {
            tool_name: tool_name.into(),
            result,
        }
    }
}
