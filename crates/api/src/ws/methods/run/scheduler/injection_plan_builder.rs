//! Injection Plan Builder - 生成默认上下文注入计划
//!
//! 基于 context、agent 类型、文件大小等生成默认 InjectionPlan
//!
//! 规则：
//! 1. focused_file（当前文件） → full 模式，score +5
//! 2. TASK.md → full 模式（任务核心），score +3
//! 3. skills 目录文件 → full 模式（任务级上下文），score +2
//! 4. 相关文件 → 按评分排序，最多 3 个，累计 token 不超 6250
//! 5. .env 等敏感文件 → excluded
//!
//! Working Set 限制（参考原 layer_working_set.rs）：
//! - WORKING_SET_MAX_FILES: 3 个文件
//! - WORKING_SET_MAX_TOTAL_TOKENS: 6250 tokens（约 25000 chars）
//! - Active File 截断: 5000 tokens（约 20000 chars）
//! - Related File 截断: 1250 tokens（约 5000 chars）
//!
//! Token 估算：约 4 字符 = 1 token
//!
//! 评分规则（working_items）：
//! | Condition | Score |
//! |-----------|-------|
//! | Currently focused (last_activated_at == 0) | +5 |
//! | Was edited | +3 |
//! | Focus time > 5s | +2 |
//! | Recently activated (< 60s) | +1 |

use std::path::PathBuf;
use artifacttrace_core::{
    InjectionPlan, InjectionItem, InjectMode, ExcerptStrategy, ExcludedItem,
    RunStartContext,
};
use crate::config::get_workspace_root;

/// 敏感文件模式列表（不注入）
const SENSITIVE_PATTERNS: &[&str] = &[
    ".env",
    ".env.local",
    ".env.production",
    ".env.development",
    "credentials.json",
    "secrets.json",
    ".secrets",
    "id_rsa",
    "id_ed25519",
    ".pem",
    ".key",
];

/// excerpt 头尾各取的行数
const EXCERPT_LINES: usize = 100;

/// 评分配置
const SCORE_FOCUSED_FILE: u32 = 5;     // Currently focused (highest)
const SCORE_WRITE_FILE: u32 = 3;       // Was edited
const SCORE_FOCUS_TIME_5S: u32 = 2;    // Focus time > 5s
const SCORE_RECENTLY_ACTIVATED: u32 = 1; // Last activated < 60s
const SCORE_TASK_ITEM: u32 = 3;       // Task items (TASK.md)
const SCORE_SKILL_ITEM: u32 = 2;       // Skills

/// Working Set 限制（参考原 layer_working_set.rs）
const WORKING_SET_MAX_FILES: usize = 3;           // 最多 3 个文件
const WORKING_SET_MAX_TOTAL_TOKENS: u64 = 6250;   // 总 token 上限（约 25000 chars / 4）
const ACTIVE_FILE_TRUNCATE_TOKENS: u64 = 5000;    // Active File 单文件上限（约 20000 chars）
const RELATED_FILE_TRUNCATE_TOKENS: u64 = 1250;   // Related File 单文件上限（约 5000 chars）

/// 生成默认 InjectionPlan
///
/// 参数：
/// - task_id: 任务 ID
/// - agent_id: 智能体 ID
/// - context: UI 上下文（tab_attention, selection 等）
/// - user_input: 用户输入（可选，用于估算）
///
/// 返回：默认 InjectionPlan
pub fn generate_default_injection_plan(
    task_id: &str,
    agent_id: &str,
    context: Option<&RunStartContext>,
    user_input: Option<&str>,
) -> InjectionPlan {
    let workspace_root = get_workspace_root();
    let task_dir = workspace_root.join("tasks").join(task_id);

    let mut plan = InjectionPlan::empty();

    // 1. 任务级上下文 (task_items)
    add_task_items(&mut plan, &task_dir);

    // 2. 工作集 (working_items)
    if let Some(ctx) = context {
        add_working_items(&mut plan, &task_dir, ctx);
    }

    // 3. 过滤敏感文件
    filter_sensitive_files(&mut plan);

    // 4. 估算用户输入 token
    if let Some(input) = user_input {
        let user_tokens = estimate_tokens(input);
        // 用户输入不作为文件项，但影响总 token
        plan.total_estimated_tokens += user_tokens;
    }

    // 5. 计算摘要
    plan.calculate_summary();

    tracing::info!(
        "Generated injection_plan for task={}, agent={}: {} items, {} tokens",
        task_id, agent_id,
        plan.task_items.len() + plan.working_items.len() + plan.manual_items.len(),
        plan.total_estimated_tokens
    );

    plan
}

/// 添加任务级上下文项
fn add_task_items(plan: &mut InjectionPlan, task_dir: &PathBuf) {
    // 1. TASK.md（任务核心）
    let task_md = task_dir.join("TASK.md");
    if task_md.exists() {
        let tokens = estimate_file_tokens(&task_md);
        plan.task_items.push(InjectionItem::full(
            "TASK.md".to_string(),
            "任务核心文件".to_string(),
            tokens,
            SCORE_TASK_ITEM,
        ));
    }

    // 2. skills 目录
    let skills_dir = task_dir.join("skills");
    if skills_dir.exists() && skills_dir.is_dir() {
        if let Ok(entries) = std::fs::read_dir(&skills_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().map(|e| e == "md").unwrap_or(false) {
                    let rel_path = format!("skills/{}", path.file_name().unwrap().to_string_lossy());
                    let tokens = estimate_file_tokens(&path);
                    plan.task_items.push(InjectionItem::full(
                        rel_path,
                        "技能文件".to_string(),
                        tokens,
                        SCORE_SKILL_ITEM,
                    ));
                }
            }
        }
    }

    // 3. README.md（如果存在）
    let readme = task_dir.join("README.md");
    if readme.exists() {
        let tokens = estimate_file_tokens(&readme);
        plan.task_items.push(InjectionItem::full(
            "README.md".to_string(),
            "项目说明".to_string(),
            tokens,
            SCORE_SKILL_ITEM,  // 和 skills 同级
        ));
    }
}

/// 添加工作集项
///
/// 应用 Working Set 限制：
/// 1. 按 score 排序（高分优先）
/// 2. 最多 WORKING_SET_MAX_FILES 个文件
/// 3. 累计 token 不超过 WORKING_SET_MAX_TOTAL_TOKENS
/// 4. 单文件截断：Active File / Related File 不同阈值
fn add_working_items(plan: &mut InjectionPlan, task_dir: &PathBuf, context: &RunStartContext) {
    // 收集已有的 task_items 路径，避免重复
    let task_paths: std::collections::HashSet<String> = plan.task_items.iter()
        .map(|item| item.path.clone())
        .collect();

    // 收集候选文件
    let mut candidates: Vec<(String, u32, String, u64, InjectMode, Option<ExcerptStrategy>)> = Vec::new();

    // 从 tab_attention 推断 focused_file 和相关文件
    if let Some(ta) = &context.tab_attention {
        for tab in &ta.tabs {
            let full_path = task_dir.join(&tab.path);

            if !full_path.exists() {
                continue;
            }

            // 检查是否已在 task_items 中（避免重复）
            if task_paths.contains(&tab.path) {
                continue;
            }

            // 检查是否敏感文件
            if is_sensitive_file(&tab.path) {
                plan.excluded_items.push(ExcludedItem {
                    path: tab.path.clone(),
                    reason: "敏感文件规则".to_string(),
                });
                continue;
            }

            let tokens = estimate_file_tokens(&full_path);

            // 计算评分
            let mut score = 0u32;
            let mut reasons: Vec<String> = Vec::new();

            // Currently focused (last_activated_at == 0) → +5
            let is_focused = tab.last_activated_at == 0;
            if is_focused {
                score += SCORE_FOCUSED_FILE;
                reasons.push("当前文件".to_string());
            }

            // Was edited → +3
            if tab.was_edited {
                score += SCORE_WRITE_FILE;
                reasons.push("最近编辑".to_string());
            }

            // Focus time > 5s (focus_time_ms > 5000) → +2
            if tab.focus_time_ms > 5000 {
                score += SCORE_FOCUS_TIME_5S;
                reasons.push("长时间关注".to_string());
            }

            // Recently activated (< 60s, last_activated_at < 60) → +1
            if tab.last_activated_at > 0 && tab.last_activated_at < 60 {
                score += SCORE_RECENTLY_ACTIVATED;
                reasons.push("最近切换".to_string());
            }

            // 默认原因
            let reason = if reasons.is_empty() {
                "相关文件".to_string()
            } else {
                reasons.join(", ")
            };

            // 根据 token 数和是否 focused 决定注入模式和截断
            let truncate_threshold = if is_focused {
                ACTIVE_FILE_TRUNCATE_TOKENS
            } else {
                RELATED_FILE_TRUNCATE_TOKENS
            };

            let (inject_tokens, inject_mode) = if tokens > truncate_threshold {
                // 需要截断
                (truncate_threshold, InjectMode::Excerpt)
            } else {
                (tokens, InjectMode::Full)
            };

            let excerpt_strategy = if inject_mode == InjectMode::Excerpt {
                Some(ExcerptStrategy::HeadTail)
            } else {
                None
            };

            candidates.push((tab.path.clone(), score, reason, inject_tokens, inject_mode, excerpt_strategy));
        }
    }

    // 按 score 降序排序（高分优先）
    candidates.sort_by(|a, b| b.1.cmp(&a.1));

    // 应用限制：最多 N 个文件，累计 token 不超限
    let mut total_tokens = 0u64;
    let mut files_included = 0;

    for (path, score, reason, tokens, inject_mode, excerpt_strategy) in candidates {
        if files_included >= WORKING_SET_MAX_FILES {
            // 已达文件数上限，剩余文件放入 excluded
            plan.excluded_items.push(ExcludedItem {
                path,
                reason: "超出文件数量限制".to_string(),
            });
            continue;
        }

        if total_tokens + tokens > WORKING_SET_MAX_TOTAL_TOKENS {
            // 已达 token 上限，剩余文件放入 excluded
            plan.excluded_items.push(ExcludedItem {
                path,
                reason: "超出总 token 限制".to_string(),
            });
            continue;
        }

        plan.working_items.push(InjectionItem {
            path,
            inject_mode,
            reason,
            estimated_tokens: tokens,
            excerpt_strategy,
            score,
        });

        total_tokens += tokens;
        files_included += 1;
    }

    // 如果有 selection，添加选中内容作为单独项
    if let Some(sel) = &context.selection {
        let sel_tokens = estimate_tokens(&sel.text);
        // 选中的内容直接注入（不作为文件项）
        // 可以在 summary 中体现
        tracing::info!("Selection detected: {} tokens", sel_tokens);
    }
}

/// 过滤敏感文件
fn filter_sensitive_files(plan: &mut InjectionPlan) {
    // 从 task_items 中移除敏感文件
    let sensitive: Vec<String> = plan.task_items.iter()
        .filter(|item| is_sensitive_file(&item.path))
        .map(|item| item.path.clone())
        .collect();

    for path in sensitive {
        plan.task_items.retain(|item| item.path != path);
        plan.excluded_items.push(ExcludedItem {
            path,
            reason: "敏感文件规则".to_string(),
        });
    }

    // 从 working_items 中移除敏感文件（已在 add_working_items 中处理）
}

/// 检查是否为敏感文件
fn is_sensitive_file(path: &str) -> bool {
    let path_lower = path.to_lowercase();
    SENSITIVE_PATTERNS.iter().any(|pattern| {
        path_lower.contains(pattern) || path_lower.ends_with(pattern)
    })
}

/// 估算文件 token 数
fn estimate_file_tokens(path: &PathBuf) -> u64 {
    if !path.exists() {
        return 0;
    }

    // 尝试读取文件内容
    if let Ok(content) = std::fs::read_to_string(path) {
        estimate_tokens(&content)
    } else {
        // 如果无法读取（可能是二进制），使用文件大小估算
        let _size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        // 二进制文件不注入文本，估算为 0
        0
    }
}

/// 估算文本 token 数（约 4 字符 = 1 token）
fn estimate_tokens(text: &str) -> u64 {
    (text.len() / 4) as u64
}

/// 提取文件片段（excerpt 模式）
///
/// 返回：头 + "...[已省略 N 行]..." + 尾
pub fn extract_excerpt(path: &PathBuf, strategy: ExcerptStrategy) -> Option<String> {
    if !path.exists() {
        return None;
    }

    let content = std::fs::read_to_string(path).ok()?;
    let lines: Vec<&str> = content.lines().collect();

    if lines.len() <= EXCERPT_LINES * 2 {
        // 文件够短，直接返回全文
        return Some(content);
    }

    match strategy {
        ExcerptStrategy::HeadTail => {
            let head_lines: Vec<&str> = lines.iter().take(EXCERPT_LINES).copied().collect();
            let tail_lines: Vec<&str> = lines.iter().skip(lines.len() - EXCERPT_LINES).copied().collect();
            let head = head_lines.join("\n");
            let tail = tail_lines.join("\n");
            let skipped = lines.len() - EXCERPT_LINES * 2;

            Some(format!(
                "{}\n\n...[已省略 {} 行]...\n\n{}",
                head, skipped, tail
            ))
        }
        ExcerptStrategy::SelectedWindow => {
            // TODO: 基于 cursor 位置选择窗口
            // 暂时等同于 HeadTail
            let head_lines: Vec<&str> = lines.iter().take(EXCERPT_LINES).copied().collect();
            let tail_lines: Vec<&str> = lines.iter().skip(lines.len() - EXCERPT_LINES).copied().collect();
            let head = head_lines.join("\n");
            let tail = tail_lines.join("\n");
            let skipped = lines.len() - EXCERPT_LINES * 2;

            Some(format!(
                "{}\n\n...[已省略 {} 行]...\n\n{}",
                head, skipped, tail
            ))
        }
    }
}