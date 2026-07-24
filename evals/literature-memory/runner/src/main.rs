use anyhow::{bail, Result};
use clap::{Parser, ValueEnum};
use literature_memory_runner::{
    latin_square_order, run, Condition, RunOptions, DEFAULT_BASE_URL, MODEL_ID,
};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, ValueEnum)]
enum ConditionArg {
    Off,
    Summary,
    Prism,
    All,
}

#[derive(Debug, Parser)]
#[command(about = "Run the frozen ArtifactTrace literature-memory workload")]
struct Args {
    #[arg(long, value_enum)]
    condition: ConditionArg,
    #[arg(long, default_value_t = 1)]
    replicate: usize,
    #[arg(long, default_value = "evals/literature-memory/corpus")]
    corpus_root: PathBuf,
    #[arg(long, default_value = "evals/literature-memory/corpus/manifest.json")]
    corpus_manifest: PathBuf,
    #[arg(long, default_value = "evals/literature-memory/tasks/stages.json")]
    stages: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    stage_limit: Option<usize>,
    #[arg(long, conflicts_with = "paper_ids")]
    paper_limit: Option<usize>,
    /// Comma-separated exact paper IDs (for example P01,P04,P07).
    #[arg(long, value_delimiter = ',', conflicts_with = "paper_limit")]
    paper_ids: Option<Vec<String>>,
    #[arg(long)]
    live: bool,
    #[arg(long, default_value = DEFAULT_BASE_URL)]
    base_url: String,
    #[arg(long, default_value = MODEL_ID)]
    model: String,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    if args.replicate == 0 {
        bail!("replicate is 1-indexed");
    }
    let conditions = match args.condition {
        ConditionArg::Off => vec![Condition::Off],
        ConditionArg::Summary => vec![Condition::Summary],
        ConditionArg::Prism => vec![Condition::Prism],
        ConditionArg::All => latin_square_order(args.replicate).to_vec(),
    };
    for condition in conditions {
        let output = if matches!(args.condition, ConditionArg::All) {
            args.output.join(condition.as_str())
        } else {
            args.output.clone()
        };
        run(RunOptions {
            condition,
            replicate: args.replicate,
            corpus_root: args.corpus_root.clone(),
            corpus_manifest: args.corpus_manifest.clone(),
            stages: args.stages.clone(),
            output,
            stage_limit: args.stage_limit,
            paper_limit: args.paper_limit,
            paper_ids: args.paper_ids.clone(),
            live: args.live,
            base_url: args.base_url.clone(),
            model: args.model.clone(),
        })
        .await?;
    }
    Ok(())
}
