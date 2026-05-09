//! Layer 2: Team Context (Multi-Agent Collaboration Context).
//!
//! Provides context about:
//! - Available agents (built-in and external)
//! - Current agent permissions
//! - Tool routing rules (call_agent vs external_agent)
//!
//! This layer helps the model understand:
//! - Who can be called via call_agent
//! - How to create new external agents
//! - The difference between templates and existing agents

use super::types::{TeamContextData, BuiltinAgentInfo, ExternalAgentInfo};

/// Build Layer 2: Team Context.
///
/// Returns None if:
/// - TeamContextData is not provided
/// - Current agent has no call_agent permission
pub fn build_team_context_layer(data: &Option<TeamContextData>) -> Option<String> {
    let team_data = data.as_ref()?;

    // Only show Team Context if agent has call_agent permission
    if !team_data.can_call_agent() {
        tracing::info!(
            "[Layer2] build_team_context_layer: agent {} has no call_agent permission, skipping",
            team_data.current_agent_id
        );
        return None;
    }

    tracing::info!(
        "[Layer2] build_team_context_layer: building for agent {} with {} builtin agents, {} external agents",
        team_data.current_agent_id,
        team_data.builtin_agents.len(),
        team_data.external_agents.len()
    );

    let mut section = String::new();
    section.push_str("# Team Context\n\n");
    section.push_str("你运行在多智能体环境中。当前存在两类可以被调用的 Agent：\n\n");
    section.push_str("1. **Built-in Agent**：系统内置 Agent，已经存在，可通过 `call_agent` 调用。\n");
    section.push_str("2. **External Agent**：已经通过 `external_agent.create` 创建成功的外部 Agent，可通过 `call_agent` 调用。\n\n");
    section.push_str("只有已经存在的 Agent 才能通过 `call_agent` 调用。\n\n");
    section.push_str("---\n\n");

    // Section 1: Existing Agents
    section.push_str("## 1. Existing Agents\n\n");

    // Built-in Agents
    section.push_str("### Built-in Agents\n\n");
    section.push_str("以下 Agent 是系统内置 Agent。它们已经存在，只能通过 `call_agent` 调用，不能通过 `external_agent.create` 创建。\n\n");

    if team_data.builtin_agents.is_empty() {
        section.push_str("| agentId | 显示名 | 职责 |\n|---------|--------|------|\n| 暂无 | 暂无 | 暂无 |\n\n");
    } else {
        section.push_str("| agentId | 显示名 | 职责 |\n|---------|--------|------|\n");
        for agent in &team_data.builtin_agents {
            let desc = agent.description.as_deref().unwrap_or("-");
            section.push_str(&format!("| {} | {} | {} |\n", agent.agent_id, agent.name, desc));
        }
        section.push_str("\n");
    }

    // External Agents
    section.push_str("### External Agents\n\n");
    section.push_str("以下 Agent 是当前任务中已经创建成功的外部 Agent。\n\n");

    if team_data.external_agents.is_empty() {
        section.push_str("| agentId | 来源模板 | 状态 | 调用方式 |\n|---------|----------|------|----------|\n| 暂无 | 暂无 | 暂无 | call_agent |\n\n");
        section.push_str("如果某个 External Agent 没有出现在本表中，不要凭空调用它。\n\n");
    } else {
        section.push_str("| agentId | 来源模板 | 状态 | 调用方式 |\n|---------|----------|------|----------|\n");
        for agent in &team_data.external_agents {
            let summary = agent.last_run_summary.as_deref().unwrap_or("-");
            section.push_str(&format!("| {} | {} | {} | call_agent |\n",
                agent.agent_id, agent.template_id, agent.status));
        }
        section.push_str("\n如果某个 External Agent 没有出现在本表中，不要凭空调用它。\n\n");
    }

    // Section 2: Current Agent Permissions
    section.push_str("---\n\n");
    section.push_str("## 2. Current Agent Permissions\n\n");
    section.push_str(&format!("你是 **{}**。\n\n", team_data.current_agent_name));
    section.push_str("你拥有以下多智能体权限：\n\n");
    section.push_str("- 可以通过 `call_agent` 调用已有 Agent。\n");

    if team_data.has_external_agent_tool() {
        section.push_str("- 可以通过 `external_agent.list_template` 查看可创建的外部 Agent 模板。\n");
        section.push_str("- 可以通过 `external_agent.create` 创建新的 External Agent。\n");
        section.push_str("- 创建成功后的 External Agent 才能通过 `call_agent` 调用。\n\n");
    } else {
        section.push_str("- 你没有创建外部 Agent 的权限。如需创建新 Agent，请联系阿排。\n\n");
    }

    // Section 3: Tool Routing Rules
    section.push_str("---\n\n");
    section.push_str("## 3. Tool Routing Rules\n\n");

    // call_agent rules
    section.push_str("### call_agent\n\n");
    section.push_str("`call_agent` 用于调用已经存在的 Agent。\n\n");
    section.push_str("**允许**：\n");
    section.push_str("- 调用 Built-in Agent（如 `阿工`、`阿器`、`阿技`）。\n");
    section.push_str("- 调用已创建的 External Agent（出现在 Existing Agents 表中）。\n\n");
    section.push_str("**禁止**：\n");
    section.push_str("- 不要使用 `call_agent` 调用 `template:*`（模板不是 Agent）。\n");
    section.push_str("- 不要使用 `call_agent` 调用未出现在 Existing Agents 中的外部 Agent。\n");
    section.push_str("- 不要凭空猜测 agentId。\n\n");

    // external_agent rules
    section.push_str("### external_agent\n\n");
    section.push_str("`external_agent` 只用于查看模板或创建新的外部 Agent。\n\n");
    section.push_str("**允许**：\n");
    section.push_str("- 使用 `external_agent list_template` 查看可创建模板。\n");
    section.push_str("- 使用 `external_agent create` 基于合法模板创建新的外部 Agent。\n\n");
    section.push_str("**禁止**：\n");
    section.push_str("- 不要把 Built-in Agent ID 传给 `external_agent create`。\n");
    section.push_str("- 不要把已创建的 External Agent ID 传给 `external_agent create`。\n");
    section.push_str("- 不要把显示名（如「阿工」、「阿器」）传给 `external_agent create`。\n");
    section.push_str("- 不要使用 `external_agent` 执行任务。\n\n");

    // Section 4: External Agent Creation Rules (only if has permission)
    if team_data.has_external_agent_tool() {
        section.push_str("---\n\n");
        section.push_str("## 4. External Agent Creation Rules\n\n");
        section.push_str("Agent Template 是用于创建 External Agent 的模板。\n\n");
        section.push_str("**重要**：\n");
        section.push_str("- Agent Template **不是** Agent。\n");
        section.push_str("- Agent Template 不能通过 `call_agent` 调用。\n");
        section.push_str("- Agent Template 只能作为 `external_agent create` 的 `template_id` 使用。\n\n");
        section.push_str("当你需要创建新的外部 Agent 时，必须遵守：\n\n");
        section.push_str("1. 先调用 `external_agent list_template`。\n");
        section.push_str("2. 只能使用返回结果中的合法 `template_id`。\n");
        section.push_str("3. 创建成功后，记录返回的 agent_id。\n");
        section.push_str("4. 后续执行任务时，使用 `call_agent` 调用该 agent_id。\n");
    }

    Some(section)
}

/// Check if Team Context layer should be built.
pub fn has_team_context(data: &Option<TeamContextData>) -> bool {
    data.as_ref().map(|d| d.can_call_agent()).unwrap_or(false)
}