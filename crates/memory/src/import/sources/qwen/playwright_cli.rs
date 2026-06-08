//! Playwright CLI wrapper - 封装和浏览器交互的命令细节。
//!
//! 现有外部智能体已经使用 `playwright-cli attach --cdp=...`。
//! 记忆导入沿用这个方式，但只执行只读操作：goto 和 eval。

use std::time::Duration;

use serde::de::DeserializeOwned;
use tokio::process::Command;

use super::super::super::types::MemoryImportError;

/// 默认 CDP 端口和现有 Chrome 管理 API 保持一致。
const DEFAULT_CDP_ENDPOINT: &str = "http://localhost:9333";

/// 独立 session 名，避免和外部智能体的 qwen_session 互相覆盖。
const DEFAULT_SESSION_NAME: &str = "qwen_memory_import";

/// 单条 playwright-cli 命令的最长等待时间。
const COMMAND_TIMEOUT: Duration = Duration::from_secs(45);

/// Playwright CLI 调用器。
pub struct PlaywrightCli {
    command: String,
    session_name: String,
    cdp_endpoint: String,
}

impl PlaywrightCli {
    /// 从环境变量构造调用器。
    ///
    /// 可选环境变量：
    /// - `MEMORY_IMPORT_PLAYWRIGHT_CLI`: playwright-cli 可执行文件名或路径
    /// - `MEMORY_IMPORT_PLAYWRIGHT_SESSION`: Playwright session 名
    /// - `MEMORY_IMPORT_CDP_ENDPOINT`: Chrome CDP endpoint
    /// - `CDP_ENDPOINT`: 兼容外部智能体已有配置
    pub fn from_env() -> Self {
        let command = std::env::var("MEMORY_IMPORT_PLAYWRIGHT_CLI")
            .unwrap_or_else(|_| "playwright-cli".to_string());
        let session_name = std::env::var("MEMORY_IMPORT_PLAYWRIGHT_SESSION")
            .unwrap_or_else(|_| DEFAULT_SESSION_NAME.to_string());
        let cdp_endpoint = std::env::var("MEMORY_IMPORT_CDP_ENDPOINT")
            .or_else(|_| std::env::var("CDP_ENDPOINT"))
            .unwrap_or_else(|_| DEFAULT_CDP_ENDPOINT.to_string());

        Self {
            command,
            session_name,
            cdp_endpoint,
        }
    }

    /// 检查 Chrome CDP endpoint 是否可访问。
    pub async fn ensure_cdp_available(&self) -> Result<(), MemoryImportError> {
        let url = format!("{}/json/version", self.cdp_endpoint.trim_end_matches('/'));
        let response = reqwest::Client::new()
            .get(&url)
            .timeout(Duration::from_secs(2))
            .send()
            .await
            .map_err(|e| MemoryImportError::BrowserUnavailable {
                message: format!("cannot connect to {}: {}", url, e),
            })?;

        if !response.status().is_success() {
            return Err(MemoryImportError::BrowserUnavailable {
                message: format!("{} returned HTTP {}", url, response.status()),
            });
        }

        Ok(())
    }

    /// attach 到已有 Chrome。
    pub async fn attach(&self) -> Result<(), MemoryImportError> {
        self.run(&[
            self.session_arg(),
            "attach".to_string(),
            format!("--cdp={}", self.cdp_endpoint),
        ])
        .await?;
        Ok(())
    }

    /// 打开指定 URL。
    pub async fn goto(&self, url: &str) -> Result<(), MemoryImportError> {
        self.run(&[self.session_arg(), "goto".to_string(), url.to_string()])
            .await?;
        Ok(())
    }

    /// 执行页面 JS，并把返回值解析成 JSON。
    ///
    /// 页面脚本统一 `return JSON.stringify(...)`，这样 Rust 侧只需要解析 JSON，
    /// 不需要依赖 playwright-cli 的展示格式。
    pub async fn eval_json<T: DeserializeOwned>(
        &self,
        script: &str,
    ) -> Result<T, MemoryImportError> {
        let output = self
            .run(&[self.session_arg(), "eval".to_string(), script.to_string()])
            .await?;
        let result = extract_eval_result(&output);

        parse_eval_json::<T>(&result).map_err(|e| MemoryImportError::SourceCollectFailed {
            source_type: "qwen".to_string(),
            message: format!(
                "failed to parse playwright eval JSON: {}; raw result: {}",
                e, result
            ),
        })
    }

    /// 点击左侧历史列表中指定索引的候选会话，并返回该条目的标题。
    ///
    /// 先通过 eval 读取 `.text-ellipsis` 中的标题文本，再用 playwright-cli 的真实 click
    /// 触发 SPA 路由切换。两次调用在同一方法内完成，调用方只需处理一次返回值。
    pub async fn click_history_item(
        &self,
        index: usize,
    ) -> Result<Option<String>, MemoryImportError> {
        let title_script = format!(
            r#"
            (() => {{
              const list = document.querySelector('[role="list"]');
              if (!list) return JSON.stringify({{ title: null }});
              const items = list.querySelectorAll('div[draggable="true"]');
              const item = items[{}];
              if (!item) return JSON.stringify({{ title: null }});
              const titleEl = item.querySelector('.text-ellipsis');
              const title = titleEl ? titleEl.innerText.trim() : null;
              return JSON.stringify({{ title }});
            }})()
            "#,
            index
        );

        let title_result = self
            .eval_json::<serde_json::Value>(&title_script)
            .await
            .ok()
            .and_then(|v| v.get("title").and_then(|t| t.as_str()).map(String::from));

        let selector = format!(r#"[role="list"] div[draggable="true"] >> nth={}"#, index);
        let output = self
            .run(&[self.session_arg(), "click".to_string(), selector])
            .await?;
        tracing::info!("click_history_item({}) output: {}", index, output.trim());

        Ok(title_result)
    }

    /// 向下滚动左侧历史列表，并解析滚动结果。
    pub async fn scroll_history_list(
        &self,
    ) -> Result<super::types::QwenScrollResult, MemoryImportError> {
        self.eval_json::<super::types::QwenScrollResult>(super::page_scripts::SCROLL_HISTORY_LIST)
            .await
    }

    /// `playwright-cli -s=name` 参数。
    fn session_arg(&self) -> String {
        format!("-s={}", self.session_name)
    }

    /// 执行 playwright-cli 命令。
    async fn run(&self, args: &[String]) -> Result<String, MemoryImportError> {
        let mut command = Command::new(&self.command);
        command.args(args);

        let output = tokio::time::timeout(COMMAND_TIMEOUT, command.output())
            .await
            .map_err(|_| MemoryImportError::PlaywrightFailed {
                message: format!(
                    "{} timed out after {} seconds: {}",
                    self.command,
                    COMMAND_TIMEOUT.as_secs(),
                    args.join(" ")
                ),
            })?
            .map_err(|e| MemoryImportError::PlaywrightFailed {
                message: format!(
                    "failed to start {}: {}. Install playwright-cli or set MEMORY_IMPORT_PLAYWRIGHT_CLI",
                    self.command, e
                ),
            })?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();

        if !output.status.success() {
            return Err(MemoryImportError::PlaywrightFailed {
                message: format!(
                    "{} {} failed with status {:?}\nstdout:\n{}\nstderr:\n{}",
                    self.command,
                    args.join(" "),
                    output.status.code(),
                    stdout,
                    stderr
                ),
            });
        }

        Ok(format!("{}\n{}", stdout, stderr))
    }
}

/// 从 playwright-cli 的输出里提取 `### Result` 部分。
fn extract_eval_result(output: &str) -> String {
    let Some(start) = output.find("### Result") else {
        return output.trim().to_string();
    };

    let after_marker = &output[start + "### Result".len()..];
    let end = after_marker.find("### Ran").unwrap_or(after_marker.len());
    after_marker[..end].trim().to_string()
}

/// 解析 eval 返回的 JSON。
///
/// playwright-cli 有时会把 JS 字符串结果再包一层 JSON 字符串。
/// 所以这里先尝试解析成 `serde_json::Value`，如果是 String 再解析内部内容。
fn parse_eval_json<T: DeserializeOwned>(raw: &str) -> Result<T, serde_json::Error> {
    match serde_json::from_str::<serde_json::Value>(raw) {
        Ok(serde_json::Value::String(inner)) => serde_json::from_str::<T>(&inner),
        Ok(value) => serde_json::from_value::<T>(value),
        Err(_) => serde_json::from_str::<T>(raw),
    }
}
