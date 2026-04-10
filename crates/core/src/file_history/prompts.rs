//! File History Prompts — 小模型总结 prompt 模板

/// 构建用于文件读取操作的总结 prompt
pub fn build_read_summary_prompt(
    file_path: &str,
    agent_text_before: Option<&str>,
    agent_text_after: &str,
) -> String {
    let mut prompt = format!(
        "You are a concise summarizer for an AI agent's file reading activity.\n\n\
         File: {}\n\n\
         Task: Summarize what the agent LEARNED from this file in 1-3 sentences.\n\
         Focus on actionable takeaways and specific details (counts, names, statuses).\n\
         Do NOT describe the file's raw content. Maximum 150 words.\n\n",
        file_path
    );

    if let Some(before) = agent_text_before {
        if !before.is_empty() {
            let truncated = truncate(before, 1000);
            prompt.push_str(&format!("--- Agent's context before reading ---\n{}\n\n", truncated));
        }
    }

    if !agent_text_after.is_empty() {
        let truncated = truncate(agent_text_after, 1000);
        prompt.push_str(&format!("--- Agent's response after reading ---\n{}\n\n", truncated));
    }

    prompt
}

/// 构建用于文件写入/修改操作的总结 prompt
pub fn build_write_summary_prompt(
    file_path: &str,
    agent_text_before: Option<&str>,
    agent_text_after: &str,
) -> String {
    let mut prompt = format!(
        "You are a concise summarizer for an AI agent's file writing activity.\n\n\
         File: {}\n\n\
         Task: Summarize what the agent DID to this file and WHY in 1-3 sentences.\n\
         Focus on the purpose and key changes. Maximum 150 words.\n\n",
        file_path
    );

    if let Some(before) = agent_text_before {
        if !before.is_empty() {
            let truncated = truncate(before, 1000);
            prompt.push_str(&format!("--- Agent's context before writing ---\n{}\n\n", truncated));
        }
    }

    if !agent_text_after.is_empty() {
        let truncated = truncate(agent_text_after, 1000);
        prompt.push_str(&format!("--- Agent's response after writing ---\n{}\n\n", truncated));
    }

    prompt
}

/// 根据操作类型选择合适的 prompt
pub fn build_summary_prompt(
    file_path: &str,
    operation: &super::FileOperation,
    agent_text_before: Option<&str>,
    agent_text_after: &str,
) -> String {
    match operation {
        super::FileOperation::Read => {
            build_read_summary_prompt(file_path, agent_text_before, agent_text_after)
        }
        _ => {
            build_write_summary_prompt(file_path, agent_text_before, agent_text_after)
        }
    }
}

/// 构建 sufficiency check prompt：判断已有的 summary 是否足以满足 agent 当前意图
pub fn build_sufficiency_check_prompt(
    file_path: &str,
    summary_text: &str,
    agent_intent: Option<&str>,
) -> String {
    let intent = agent_intent
        .map(|t| truncate(t, 500))
        .unwrap_or_else(|| "(no context available)".to_string());

    format!(
        "You are deciding whether a file summary is sufficient for an AI agent's current task.\n\n\
         File: {}\n\n\
         Summary from previous analysis:\n{}\n\n\
         Agent's current intent:\n{}\n\n\
         Is the summary above sufficient for the agent to proceed WITHOUT reading the full file?\n\
         - Answer YES if the summary provides enough information for the agent's current goal.\n\
         - Answer NO only if the agent clearly needs specific code details, line numbers, or exact content not in the summary.\n\n\
         Answer with a single word: YES or NO.",
        file_path, summary_text, intent
    )
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let truncated: String = s.chars().take(max_chars).collect();
        format!("{}...", truncated)
    }
}
