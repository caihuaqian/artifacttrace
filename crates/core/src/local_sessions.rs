//! Local CLI session scanner (claude / codex)
//!
//! 扫描本地 claude / codex CLI 的 session，提取 sessionId / cwd / title / 时间，
//! 用于按 cwd 关联到 ArtifactTrace 任务，并造成 external_agent 实例（见
//! `crates/api/src/ws/methods/external_agents.rs` 的 `scan_local`）。
//!
//! 移植参考：`tasks/06-10-fusionhub/script/sources/{claudecode,codex}/common.ts`。
//!
//! 重要：cwd 必须从 jsonl/sqlite **内容**里读，不能靠 claude `projects/` 目录名
//! 反解（编码是 lossy 的：`/` 与中文等都变成 `-`，无法唯一还原）。

use chrono::{DateTime, Utc};
use rusqlite::OpenFlags;
use serde::Serialize;
use std::path::Path;
use walkdir::WalkDir;

/// session 来源
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum LocalSessionSource {
    Claude,
    Codex,
}

/// 一个本地 session 的摘要信息
#[derive(Debug, Clone, Serialize)]
pub struct LocalSessionInfo {
    pub source: LocalSessionSource,
    pub session_id: String,
    /// 工作目录（关联依据，来自文件内容）
    pub cwd: String,
    pub title: String,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
}

/// 扫描 claude 本地 session。
/// `claude_home` 通常为 `~/.claude`；transcript 位于 `projects/<encoded>/<sid>.jsonl`。
pub fn scan_claude(claude_home: &Path) -> Vec<LocalSessionInfo> {
    let projects_dir = claude_home.join("projects");
    if !projects_dir.exists() {
        return Vec::new();
    }

    let mut out = Vec::new();
    for entry in WalkDir::new(&projects_dir)
        .into_iter()
        .filter_entry(|e| !(e.file_type().is_dir() && e.file_name() == "subagents"))
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if path.extension().and_then(|s| s.to_str()) != Some("jsonl") {
            continue;
        }
        let session_id = match path.file_stem().and_then(|s| s.to_str()) {
            Some(s) => s.to_string(),
            None => continue,
        };
        if let Some(info) = parse_claude_transcript(path, session_id) {
            out.push(info);
        }
    }
    out
}

/// 解析单个 claude transcript jsonl。
fn parse_claude_transcript(path: &Path, session_id: String) -> Option<LocalSessionInfo> {
    let content = std::fs::read_to_string(path).ok()?;
    let mut cwd: Option<String> = None;
    let mut title: Option<String> = None;
    let mut first_ts: Option<DateTime<Utc>> = None;
    let mut last_ts: Option<DateTime<Utc>> = None;

    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let ev: serde_json::Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => continue, // 容错跳坏行（实时写入半截行不影响整条会话）
        };

        if cwd.is_none() {
            if let Some(c) = ev.get("cwd").and_then(|v| v.as_str()) {
                if !c.is_empty() {
                    cwd = Some(c.to_string());
                }
            }
        }

        if let Some(ts) = ev.get("timestamp").and_then(|v| v.as_str()) {
            if let Ok(t) = ts.parse::<DateTime<Utc>>() {
                if first_ts.is_none() {
                    first_ts = Some(t);
                }
                last_ts = Some(t);
            }
        }

        if title.is_none()
            && ev.get("type").and_then(|v| v.as_str()) == Some("user")
            && ev.get("message").and_then(|m| m.get("role")).and_then(|v| v.as_str()) == Some("user")
        {
            if let Some(text) = extract_visible_user_text(&ev) {
                title = Some(text);
            }
        }
    }

    let cwd = cwd?; // 无 cwd 则放弃（不靠目录名解码）
    let title = title.unwrap_or_else(|| session_id.clone());

    Some(LocalSessionInfo {
        source: LocalSessionSource::Claude,
        session_id,
        cwd,
        title,
        created_at: first_ts,
        updated_at: last_ts,
    })
}

/// 从一条 user event 里提取可见文本（排除 claude 内部 <> 包裹的指令文本）。
fn extract_visible_user_text(ev: &serde_json::Value) -> Option<String> {
    let content = ev.get("message")?.get("content")?;
    let raw = match content {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(blocks) => {
            let mut texts = Vec::new();
            for b in blocks {
                if b.get("type").and_then(|v| v.as_str()) != Some("text") {
                    continue;
                }
                if let Some(t) = b.get("text").and_then(|v| v.as_str()) {
                    let t = t.trim();
                    if !t.is_empty() && !is_internal_user_text(t) {
                        texts.push(t.to_string());
                    }
                }
            }
            texts.join("\n\n")
        }
        _ => return None,
    };
    let raw = raw.trim();
    if raw.is_empty() || is_internal_user_text(raw) {
        return None;
    }
    Some(normalize_title(raw))
}

fn is_internal_user_text(t: &str) -> bool {
    t.starts_with("<local-command-caveat>")
        || t.starts_with("<command-name>")
        || t.starts_with("<local-command-stdout>")
        || t.starts_with("<local-command-stderr>")
        || t.starts_with("<system-reminder>")
}

fn normalize_title(t: &str) -> String {
    let collapsed: String = t.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(120).collect()
}

/// 判断某 session 是否归属指定任务目录（含子目录）。
pub fn matches_task(info: &LocalSessionInfo, task_dir_abs: &Path) -> bool {
    let cwd = Path::new(&info.cwd);
    // 优先用 canonicalize 比较（处理符号链接 / 相对路径）
    match (cwd.canonicalize(), task_dir_abs.canonicalize()) {
        (Ok(c), Ok(t)) => c == t || c.starts_with(&t),
        _ => string_under(&info.cwd, task_dir_abs),
    }
}

fn string_under(cwd: &str, task_dir_abs: &Path) -> bool {
    let cwd = cwd.trim_end_matches('/');
    let task = task_dir_abs.to_string_lossy().trim_end_matches('/').to_string();
    cwd == task || cwd.starts_with(&format!("{}/", task))
}

/// 从所有扫描结果里筛出归属某任务的 session。
pub fn filter_for_task<'a>(
    infos: &'a [LocalSessionInfo],
    task_dir_abs: &Path,
) -> Vec<&'a LocalSessionInfo> {
    infos
        .iter()
        .filter(|i| matches_task(i, task_dir_abs))
        .collect()
}

/// 取 sid 的后 N 个有效字符（去掉连字符），用于 agent_id 后缀。
pub fn sid_suffix(sid: &str, n: usize) -> String {
    let cleaned: String = sid.chars().filter(|c| *c != '-').collect();
    let len = cleaned.len();
    if len <= n {
        cleaned
    } else {
        cleaned[len - n..].to_string()
    }
}

/// 扫描 codex 本地 session。
/// `codex_home` 通常为 `~/.codex`。首选读 `state_5.sqlite` 的 `threads` 表
/// （cwd 是列，信息最全）；sqlite 缺失/失败则 fallback 扫 `sessions/**/rollout-*.jsonl`。
pub fn scan_codex(codex_home: &Path) -> Vec<LocalSessionInfo> {
    let state_path = codex_home.join("state_5.sqlite");
    if state_path.exists() {
        if let Some(infos) = scan_codex_sqlite(&state_path) {
            return infos;
        }
    }
    scan_codex_rollouts(&codex_home.join("sessions"))
}

fn scan_codex_sqlite(state_path: &Path) -> Option<Vec<LocalSessionInfo>> {
    let conn = rusqlite::Connection::open_with_flags(
        state_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    let mut stmt = conn
        .prepare("SELECT id, cwd, title, first_user_message, created_at_ms, updated_at_ms FROM threads")
        .ok()?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,                  // id
                row.get::<_, Option<String>>(1)?,          // cwd
                row.get::<_, Option<String>>(2)?,          // title
                row.get::<_, Option<String>>(3)?,          // first_user_message
                row.get::<_, Option<i64>>(4)?,             // created_at_ms
                row.get::<_, Option<i64>>(5)?,             // updated_at_ms
            ))
        })
        .ok()?;
    let mut out = Vec::new();
    for r in rows.flatten() {
        let (id, cwd, title, first_msg, created_ms, updated_ms) = r;
        let Some(cwd) = cwd.filter(|c| !c.is_empty()) else {
            continue;
        };
        let raw_title = title
            .filter(|t| !t.is_empty())
            .or_else(|| first_msg.filter(|t| !t.is_empty()))
            .unwrap_or_else(|| id.clone());
        out.push(LocalSessionInfo {
            source: LocalSessionSource::Codex,
            session_id: id.clone(),
            cwd,
            title: normalize_title(&raw_title),
            created_at: created_ms.and_then(DateTime::from_timestamp_millis),
            updated_at: updated_ms.and_then(DateTime::from_timestamp_millis),
        });
    }
    Some(out)
}

fn scan_codex_rollouts(sessions_dir: &Path) -> Vec<LocalSessionInfo> {
    if !sessions_dir.exists() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for entry in WalkDir::new(sessions_dir).into_iter().filter_map(|e| e.ok()) {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = match path.file_name().and_then(|s| s.to_str()) {
            Some(s) => s,
            None => continue,
        };
        if !(name.starts_with("rollout-") && name.ends_with(".jsonl")) {
            continue;
        }
        if let Some(info) = parse_codex_rollout(path) {
            out.push(info);
        }
    }
    out
}

fn parse_codex_rollout(path: &Path) -> Option<LocalSessionInfo> {
    let content = std::fs::read_to_string(path).ok()?;
    let mut cwd: Option<String> = None;
    let mut session_id: Option<String> = None;
    let mut title: Option<String> = None;
    let mut first_ts: Option<DateTime<Utc>> = None;
    let mut last_ts: Option<DateTime<Utc>> = None;

    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let ev: serde_json::Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let payload = ev.get("payload");

        // session_meta：cwd + id（codex rollout 的会话元信息）
        if ev.get("type").and_then(|v| v.as_str()) == Some("session_meta") {
            if let Some(p) = payload {
                if cwd.is_none() {
                    if let Some(c) = p.get("cwd").and_then(|v| v.as_str()) {
                        if !c.is_empty() {
                            cwd = Some(c.to_string());
                        }
                    }
                }
                if session_id.is_none() {
                    let sid = p
                        .get("session_id")
                        .and_then(|v| v.as_str())
                        .or_else(|| p.get("id").and_then(|v| v.as_str()));
                    if let Some(s) = sid {
                        session_id = Some(s.to_string());
                    }
                }
            }
        }

        if let Some(ts) = ev.get("timestamp").and_then(|v| v.as_str()) {
            if let Ok(t) = ts.parse::<DateTime<Utc>>() {
                if first_ts.is_none() {
                    first_ts = Some(t);
                }
                last_ts = Some(t);
            }
        }

        if title.is_none()
            && payload
                .and_then(|p| p.get("role"))
                .and_then(|v| v.as_str())
                == Some("user")
        {
            if let Some(text) = payload.and_then(|p| p.get("content")).and_then(|c| c.as_array()).and_then(|blocks| {
                blocks.iter().find_map(|b| {
                    if b.get("type").and_then(|v| v.as_str()) == Some("input_text") {
                        b.get("text").and_then(|v| v.as_str()).map(|s| s.to_string())
                    } else {
                        None
                    }
                })
            }) {
                let t = text.trim();
                if !t.is_empty() {
                    title = Some(normalize_title(t));
                }
            }
        }
    }

    let cwd = cwd?;
    let session_id = session_id?;
    Some(LocalSessionInfo {
        source: LocalSessionSource::Codex,
        session_id: session_id.clone(),
        cwd,
        title: title.unwrap_or_else(|| normalize_title(&session_id)),
        created_at: first_ts,
        updated_at: last_ts,
    })
}
