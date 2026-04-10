//! ArtifactTrace CLI 客户端
//!
//! WebSocket 客户端，支持交互式模式和单次请求模式
//! 支持断线重连

use clap::Parser;
use futures_util::{SinkExt, StreamExt};
use rustyline::error::ReadlineError;
use rustyline::history::DefaultHistory;
use rustyline::{CompletionType, Config, EditMode, Editor};
use tokio_tungstenite::{connect_async, tungstenite::Message as WsMessage};
use tokio::sync::mpsc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// ArtifactTrace WebSocket Client
#[derive(Parser)]
#[command(name = "atc")]
#[command(about = "ArtifactTrace WebSocket Client", long_about = None)]
#[command(version)]
struct Cli {
    /// 服务器地址
    #[arg(default_value = "ws://127.0.0.1:8080/ws")]
    url: String,

    /// 消息类型 (method) - 单次请求模式
    #[arg(short, long)]
    method: Option<String>,

    /// JSON payload - 单次请求模式
    #[arg(short, long)]
    payload: Option<String>,

    /// 交互式模式 (默认)
    #[arg(short, long)]
    interactive: bool,

    /// 调试模式 - 打印详细日志
    #[arg(short, long)]
    debug: bool,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    let client = WsClient::new(&cli.url);

    // 单次请求模式
    if cli.method.is_some() {
        let method = cli.method.unwrap();
        let payload: serde_json::Value = match cli.payload {
            Some(p) => serde_json::from_str(&p)?,
            None => serde_json::json!({}),
        };
        client.send_once(&method, payload, cli.debug).await?;
        return Ok(());
    }

    // 交互式模式
    client.interactive(cli.debug).await
}

/// WebSocket 客户端
struct WsClient {
    url: String,
}

/// 连接状态
struct ConnectionState {
    /// 是否已断线
    disconnected: AtomicBool,
    /// 断线原因
    disconnect_reason: std::sync::Mutex<Option<String>>,
}

impl ConnectionState {
    fn new() -> Self {
        Self {
            disconnected: AtomicBool::new(false),
            disconnect_reason: std::sync::Mutex::new(None),
        }
    }

    fn set_disconnected(&self, reason: &str) {
        self.disconnected.store(true, Ordering::SeqCst);
        *self.disconnect_reason.lock().unwrap() = Some(reason.to_string());
    }

    fn is_disconnected(&self) -> bool {
        self.disconnected.load(Ordering::SeqCst)
    }

    fn get_reason(&self) -> Option<String> {
        self.disconnect_reason.lock().unwrap().clone()
    }

    fn reset(&self) {
        self.disconnected.store(false, Ordering::SeqCst);
        *self.disconnect_reason.lock().unwrap() = None;
    }
}

impl WsClient {
    fn new(url: &str) -> Self {
        let url = if url.starts_with("ws://") || url.starts_with("wss://") {
            url.to_string()
        } else {
            format!("ws://{}", url)
        };
        Self { url }
    }

    /// 单次请求模式
    async fn send_once(&self, msg_type: &str, payload: serde_json::Value, debug: bool) -> anyhow::Result<()> {
        if debug {
            println!("[DEBUG] Connecting to {}", self.url);
        }

        let (ws_stream, _) = connect_async(&self.url).await?;
        let (mut write, mut read) = ws_stream.split();

        // 构建请求
        let request = serde_json::json!({
            "type": msg_type,
            "id": uuid::Uuid::new_v4().to_string(),
            "payload": payload
        });

        if debug {
            println!("[DEBUG] Sending request:");
        }
        println!("→ {}", serde_json::to_string_pretty(&request)?);

        // 发送请求
        write.send(WsMessage::Text(request.to_string())).await?;

        // 接收响应
        if let Some(msg) = read.next().await {
            match msg? {
                WsMessage::Text(text) => {
                    if debug {
                        println!("[DEBUG] Received response:");
                    }
                    let json: serde_json::Value = serde_json::from_str(&text)?;
                    println!("\n← {}", serde_json::to_string_pretty(&json)?);
                }
                WsMessage::Close(frame) => {
                    println!("\n⚠ Connection closed by server: {:?}", frame);
                }
                WsMessage::Ping(data) => {
                    if debug {
                        println!("[DEBUG] Received ping: {} bytes", data.len());
                    }
                }
                WsMessage::Pong(data) => {
                    if debug {
                        println!("[DEBUG] Received pong: {} bytes", data.len());
                    }
                }
                _ => {}
            }
        }

        // 发送关闭
        write.send(WsMessage::Close(None)).await?;

        Ok(())
    }

    /// 交互式模式 (带历史记录和断线重连)
    async fn interactive(&self, debug: bool) -> anyhow::Result<()> {
        // 配置 readline
        let config = Config::builder()
            .history_ignore_space(true)
            .completion_type(CompletionType::List)
            .edit_mode(EditMode::Emacs)
            .build();

        let mut rl: Editor<(), DefaultHistory> = Editor::with_config(config)?;

        // 加载历史记录
        let history_file = std::env::var("HOME")
            .map(|h| format!("{}/.atc_history", h))
            .unwrap_or_else(|_| ".atc_history".to_string());
        let _ = rl.load_history(&history_file);

        println!("Commands are saved to: {}", history_file);
        println!();

        // 连接状态
        let conn_state = Arc::new(ConnectionState::new());

        // 初始连接
        let mut session = self.connect_interactive(&conn_state, debug).await?;

        println!("Commands: help, history, reconnect, exit");
        println!();

        // 主循环
        loop {
            // 检查是否断线
            if conn_state.is_disconnected() {
                let reason = conn_state.get_reason().unwrap_or_else(|| "Unknown reason".to_string());
                println!("\n⚠ Disconnected: {}", reason);
                println!("Press Enter to reconnect, or type 'exit' to quit");
            }

            let readline = rl.readline(if conn_state.is_disconnected() { "⚠ > " } else { "> " });
            match readline {
                Ok(line) => {
                    let line = line.trim();

                    // 如果断线状态，按回车重连
                    if conn_state.is_disconnected() && line.is_empty() {
                        println!("Reconnecting to {} ...", self.url);
                        conn_state.reset();
                        session = self.connect_interactive(&conn_state, debug).await?;
                        println!("Reconnected!\n");
                        continue;
                    }

                    if line.is_empty() {
                        continue;
                    }

                    // 添加到历史
                    let _ = rl.add_history_entry(line);

                    if line == "exit" || line == "quit" {
                        println!("Goodbye!");
                        break;
                    }

                    if line == "help" {
                        print_help();
                        continue;
                    }

                    if line == "history" {
                        println!("Command history:");
                        for (i, cmd) in rl.history().iter().enumerate() {
                            println!("  {}: {}", i + 1, cmd);
                        }
                        continue;
                    }

                    if line == "reconnect" {
                        println!("Reconnecting to {} ...", self.url);
                        // 先关闭旧连接
                        session.shutdown();
                        conn_state.reset();
                        session = self.connect_interactive(&conn_state, debug).await?;
                        println!("Reconnected!\n");
                        continue;
                    }

                    // 如果断线状态，先重连
                    if conn_state.is_disconnected() {
                        println!("Reconnecting to {} ...", self.url);
                        conn_state.reset();
                        session = self.connect_interactive(&conn_state, debug).await?;
                        println!("Reconnected!\n");
                    }

                    // 解析并发送
                    match parse_input(line) {
                        Ok((msg_type, payload)) => {
                            let request = serde_json::json!({
                                "type": msg_type,
                                "id": uuid::Uuid::new_v4().to_string(),
                                "payload": payload
                            });

                            if debug {
                                println!("[DEBUG] Sending: {}", request);
                            }

                            if session.send(&request.to_string()).await.is_err() {
                                eprintln!("❌ Failed to send message");
                                conn_state.set_disconnected("Send failed");
                            }
                        }
                        Err(e) => {
                            eprintln!("❌ {}", e);
                        }
                    }
                }
                Err(ReadlineError::Interrupted) => {
                    println!("^C");
                    continue;
                }
                Err(ReadlineError::Eof) => {
                    println!("^D");
                    break;
                }
                Err(e) => {
                    eprintln!("Error: {:?}", e);
                    break;
                }
            }
        }

        // 保存历史记录
        let _ = rl.save_history(&history_file);

        // 关闭连接
        session.shutdown();

        Ok(())
    }

    /// 建立交互式连接
    async fn connect_interactive(
        &self,
        conn_state: &Arc<ConnectionState>,
        _debug: bool,
    ) -> anyhow::Result<InteractiveSession> {
        println!("Connecting to {} ...", self.url);

        let (ws_stream, _) = connect_async(&self.url).await?;
        let (write, read) = ws_stream.split();

        println!("Connected!");

        // 使用 Arc<Mutex> 来共享 write
        let write = Arc::new(tokio::sync::Mutex::new(write));

        // 用于发送消息的 channel
        let (msg_tx, mut msg_rx) = mpsc::channel::<String>(100);
        let write_clone = write.clone();

        // 发送线程 - 从 channel 接收消息并发送
        let send_handle = tokio::spawn(async move {
            while let Some(text) = msg_rx.recv().await {
                let mut w = write_clone.lock().await;
                if w.send(WsMessage::Text(text)).await.is_err() {
                    break;
                }
            }
        });

        // 接收线程
        let conn_state_clone = conn_state.clone();
        let recv_handle = tokio::spawn(async move {
            let mut read = read;
            while let Some(msg) = read.next().await {
                match msg {
                    Ok(WsMessage::Text(text)) => {
                        println!();
                        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) {
                            println!("← {}", serde_json::to_string_pretty(&json).unwrap_or(text));
                        } else {
                            println!("← {}", text);
                        }
                        println!();
                    }
                    Ok(WsMessage::Close(frame)) => {
                        conn_state_clone.set_disconnected(&format!("Server closed: {:?}", frame));
                        println!("\n⚠ Server closed connection");
                        break;
                    }
                    Ok(WsMessage::Ping(_)) | Ok(WsMessage::Pong(_)) => {
                        // 忽略 ping/pong
                    }
                    Err(e) => {
                        conn_state_clone.set_disconnected(&e.to_string());
                        eprintln!("\n❌ WebSocket error: {}", e);
                        break;
                    }
                    _ => {}
                }
            }
        });

        Ok(InteractiveSession {
            msg_tx,
            send_handle,
            recv_handle,
            write,
        })
    }
}

/// 交互式会话
struct InteractiveSession {
    msg_tx: mpsc::Sender<String>,
    send_handle: tokio::task::JoinHandle<()>,
    recv_handle: tokio::task::JoinHandle<()>,
    write: Arc<tokio::sync::Mutex<futures_util::stream::SplitSink<tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>, WsMessage>>>,
}

impl InteractiveSession {
    async fn send(&self, text: &str) -> anyhow::Result<()> {
        self.msg_tx.send(text.to_string()).await?;
        Ok(())
    }

    fn shutdown(self) {
        // 关闭发送 channel
        drop(self.msg_tx);
        self.send_handle.abort();

        // 发送 Close 消息并关闭连接
        let write = self.write;
        tokio::spawn(async move {
            let mut w = write.lock().await;
            let _ = w.send(WsMessage::Close(None)).await;
            let _ = w.close().await;
        });

        self.recv_handle.abort();
    }
}

/// 帮助文本
const HELP_TEXT: &str = r#"
Available commands:

  help                          Show this help
  history                       Show command history
  reconnect                     Force reconnect to server
  exit / quit                   Exit interactive mode

Message formats:
  <method>                      Send method with empty payload
  <method> <json>               Send method with JSON payload

Examples:
  hello                         {"type":"hello","payload":{}}
  tasks.list                    List all tasks
  tasks.create {"title":"My Task"}  Create a new task
  tasks.get {"task_id":"03-30-my-task"}
  runs.list {"task_id":"03-30-my-task"}  List runs for a task
  runs.create {"task_id":"03-30-my-task","agent_id":"agent.main"}
  runs.start {"run_id":"run_xxx"}
  trace.get {"run_id":"run_xxx"}

"#;

fn print_help() {
    print!("{}", HELP_TEXT);
}

/// 解析用户输入
fn parse_input(input: &str) -> anyhow::Result<(String, serde_json::Value)> {
    let input = input.trim();

    // 检查是否是 JSON 格式 (以 { 开头)
    if input.starts_with('{') {
        let json: serde_json::Value = serde_json::from_str(input)?;
        let msg_type = json.get("type")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'type' field in JSON"))?
            .to_string();
        let payload = json.get("payload").cloned().unwrap_or(serde_json::Value::Null);
        return Ok((msg_type, payload));
    }

    // 解析 "method payload" 格式
    let parts: Vec<&str> = input.splitn(2, ' ').collect();

    let msg_type = parts[0].to_string();
    let payload = if parts.len() > 1 {
        let payload_str = parts[1].trim();
        if payload_str.starts_with('{') {
            serde_json::from_str(payload_str)?
        } else {
            serde_json::json!(payload_str)
        }
    } else {
        serde_json::Value::Object(serde_json::Map::new())
    };

    Ok((msg_type, payload))
}