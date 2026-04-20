//! ArtifactTrace CLI - 服务端命令行入口
//!
//! 提供 init/task/run/trace/serve 等命令

use clap::{Parser, Subcommand};
use std::path::PathBuf;
use tracing_subscriber::EnvFilter;

mod commands;

/// ArtifactTrace CLI
#[derive(Parser)]
#[command(name = "at")]
#[command(about = "ArtifactTrace - Trace-native Agent Framework Server", long_about = None)]
#[command(version)]
struct Cli {
    /// settings.json 路径 (默认: 程序所在目录的 .at/settings.json)
    #[arg(short, long, global = true, env = "AT_SETTINGS")]
    settings: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// 初始化工作区
    Init {
        /// 工作区路径
        #[arg(default_value = ".")]
        path: String,
    },

    /// 任务管理
    Task {
        #[command(subcommand)]
        command: TaskCommands,
    },

    /// 运行管理
    Run {
        #[command(subcommand)]
        command: RunCommands,
    },

    /// 查看 trace
    Trace {
        /// Run ID
        run_id: String,
    },

    /// 启动 WebSocket API 服务器
    Serve {
        /// 监听地址 (默认从 settings.json 读取)
        #[arg(short = 'H', long)]
        host: Option<String>,
        /// 监听端口 (默认从 settings.json 读取)
        #[arg(short, long)]
        port: Option<u16>,
    },
}

#[derive(Subcommand)]
enum TaskCommands {
    /// 创建任务 (不再需要 agent_id)
    Create {
        /// 任务标题
        #[arg(short, long)]
        title: String,
    },
    /// 列出所有任务
    List,
    /// 查看任务详情
    Show {
        /// Task ID
        task_id: String,
    },
}

#[derive(Subcommand)]
enum RunCommands {
    /// 创建运行 (需要 agent_id)
    Create {
        /// Task ID
        #[arg(short, long)]
        task: String,
        /// Agent ID
        #[arg(short, long)]
        agent: String,
    },
    /// 启动运行
    Start {
        /// Run ID
        run_id: String,
    },
    /// 查看运行状态
    Status {
        /// Run ID
        run_id: String,
    },
    /// 列出所有运行
    List {
        /// Task ID (可选)
        #[arg(short, long)]
        task: Option<String>,
    },
}

/// 获取工作区根目录
fn get_workspace_root(cli: &Cli) -> PathBuf {
    // 尝试加载配置
    if let Some(settings_path) = &cli.settings {
        if artifacttrace_api::init_settings_from(settings_path).is_ok() {
            return artifacttrace_api::get_workspace_root();
        }
    }

    // 尝试默认路径
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));

    let default_settings = exe_dir.join(".at").join("settings.json");
    if default_settings.exists() {
        if artifacttrace_api::init_settings_from(&default_settings).is_ok() {
            return artifacttrace_api::get_workspace_root();
        }
    }

    // 默认使用当前目录
    PathBuf::from(".")
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // 初始化日志（从 RUST_LOG 环境变量读取，默认 INFO）
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::builder()
            .with_default_directive(tracing::Level::INFO.into())
            .from_env_lossy())
        .init();

    let cli = Cli::parse();

    match cli.command {
        Commands::Init { path } => {
            commands::init::execute(&path)?;
        }
        Commands::Task { ref command } => {
            let workspace_root = get_workspace_root(&cli);
            match command {
                TaskCommands::Create { title } => {
                    commands::task::create(title, &workspace_root)?;
                }
                TaskCommands::List => {
                    commands::task::list(&workspace_root)?;
                }
                TaskCommands::Show { task_id } => {
                    commands::task::show(task_id, &workspace_root)?;
                }
            }
        }
        Commands::Run { ref command } => {
            let workspace_root = get_workspace_root(&cli);
            match command {
                RunCommands::Create { task, agent } => {
                    commands::run::create(task, agent, &workspace_root)?;
                }
                RunCommands::Start { run_id } => {
                    commands::run::start(run_id, &workspace_root).await?;
                }
                RunCommands::Status { run_id } => {
                    commands::run::status(run_id, &workspace_root)?;
                }
                RunCommands::List { task } => {
                    commands::run::list(task.as_deref(), &workspace_root)?;
                }
            }
        }
        Commands::Trace { run_id } => {
            commands::trace::show(&run_id)?;
        }
        Commands::Serve { host, port } => {
            let settings_path: PathBuf = if let Some(s) = &cli.settings {
                s.clone()
            } else {
                let exe_dir = std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|p| p.to_path_buf()))
                    .unwrap_or_else(|| PathBuf::from("."));
                exe_dir.join(".at").join("settings.json")
            };

            println!("Settings path: {}", settings_path.display());

            if settings_path.exists() {
                match artifacttrace_api::init_settings_from(&settings_path) {
                    Ok(_) => println!("Loaded settings from: {}", settings_path.display()),
                    Err(e) => {
                        eprintln!("Failed to load settings: {}", e);
                        return Err(anyhow::anyhow!("Failed to load settings: {}", e));
                    }
                }
            } else {
                eprintln!("Settings file not found: {}", settings_path.display());
                return Err(anyhow::anyhow!("Settings file not found: {}", settings_path.display()));
            }

            // 从 settings 或 CLI 参数获取 host/port
            let settings = artifacttrace_core::settings()
                .ok_or_else(|| anyhow::anyhow!("Settings not available"))?;
            let host = host.clone().unwrap_or_else(|| settings.api.host.clone());
            let port = port.unwrap_or(settings.api.port);

            let workspace_root = artifacttrace_api::get_workspace_root();
            println!("Host: {}", host);
            println!("Port: {}", port);
            println!("Workspace: {}", workspace_root.display());
            println!("Starting ArtifactTrace WebSocket API server at {}:{}/ws", host, port);
            artifacttrace_api::run_server(&host, port).await?;
        }
    }

    Ok(())
}