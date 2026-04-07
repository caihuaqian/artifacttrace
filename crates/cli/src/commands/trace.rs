//! trace 命令 - 查看 trace

pub fn show(run_id: &str) -> anyhow::Result<()> {
    println!("🔍 Trace for run: {}", run_id);
    println!();

    // TODO: 从 workspace 读取 trace.jsonl
    println!("No trace events found.");

    Ok(())
}