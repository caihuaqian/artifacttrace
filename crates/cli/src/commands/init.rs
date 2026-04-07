//! init 命令 - 初始化工作区

use std::path::Path;
use artifacttrace_workspace::WorkspaceManager;

pub fn execute(path: &str) -> anyhow::Result<()> {
    let workspace_path = Path::new(path);

    println!("Initializing workspace at: {}", workspace_path.display());

    match WorkspaceManager::init(workspace_path) {
        Ok(workspace) => {
            println!("✅ Workspace initialized successfully!");
            println!("   Root: {}", workspace.root.display());
            println!();
            println!("Directory structure:");
            println!("  {}/agents/    - Agent definitions", workspace.root.display());
            println!("  {}/tasks/     - Task directories", workspace.root.display());
            println!("  {}/archived/  - Archived tasks", workspace.root.display());
            println!("  {}/trace/     - Global trace", workspace.root.display());
        }
        Err(e) => {
            eprintln!("❌ Failed to initialize workspace: {}", e);
            return Err(e.into());
        }
    }

    Ok(())
}