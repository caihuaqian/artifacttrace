//! Agent API endpoints

import { getWsClient } from './ws';
import type { WsMessage } from './ws';

export interface ToolPermissions {
  mode: 'all' | 'whitelist' | 'blacklist';
  allowed: string[];
  denied: string[];
}

export interface AgentMetadata {
  version: string;
  createdAt?: string;
  createdBy?: string;
}

export interface Agent {
  id: string;
  name: string;
  description?: string;
  avatar?: string;
  defaultModel?: string;
  toolPermissions: ToolPermissions;
  metadata: AgentMetadata;
}

/// Unified agent info for AgentChatPanel (both internal and external)
export interface AgentInfo {
  id: string;
  name: string;
  avatar?: string;
  isExternal: boolean;
  agentType?: 'cli' | 'web';  // For external agents
}

/// Convert Agent (internal) to AgentInfo
export function toAgentInfo(agent: Agent): AgentInfo {
  return {
    id: agent.id,
    name: agent.name,
    avatar: agent.avatar,
    isExternal: false,
  };
}

/// Convert InitializedExternalAgent to AgentInfo
export function toAgentInfoFromExternal(ext: InitializedExternalAgent): AgentInfo {
  return {
    id: ext.agent_id,
    name: ext.agent_id,  // External agent uses agent_id as display name
    isExternal: true,
    agentType: ext.agent_type as 'cli' | 'web',
  };
}

export interface AgentHistoryRun {
  id: string;
  status: string;
  preview: string;
  created_at?: string;
}

export interface AgentHistoryMessage {
  role: 'user' | 'assistant';
  content: string;
}

// ========== External Agent Types ==========

export interface ExternalAgentTemplate {
  id: string;
  name?: string;
  runner_path: string;
  capabilities?: string[];
}

/// 队列中的请求信息
export interface QueuedRequestInfo {
  request_id: string;
  command: string;  // send | update_context | takeover | status
  enqueued_at_ms: number;
  prompt_summary?: string;  // 仅 send 有
}

export interface InitializedExternalAgent {
  agent_id: string;
  template_id: string;
  agent_type: string;  // 'cli' or 'web'
  status: string;
  last_run_id?: string;
  last_session_id?: string;
  last_run_summary?: string;
  /// SESSION_ID（排队 key）
  session_id?: string;
  /// 是否正在运行
  is_running: boolean;
  /// 队列长度
  queue_length: number;
  /// 排队中的请求列表
  queue_items: QueuedRequestInfo[];
}

/// Runner result from external_agents.status/update_context/takeover
export interface ExternalAgentRunnerResult {
  status: string;
  message?: string;
  session_status?: string;
  can_takeover?: boolean;
  takeover_type?: string;
  takeover_url?: string;
  takeover_command?: string;
  model_call_id?: string;
  run_id?: string;
}

export async function agentsList(): Promise<Agent[]> {
  const response: WsMessage = await getWsClient().send('agents.list', {});
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { agents: Agent[] };
    return payload.agents || [];
  }
  return [];
}

export async function agentsGet(agentId: string): Promise<Agent> {
  const response: WsMessage = await getWsClient().send('agents.get', { agent_id: agentId });
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { agent: Agent };
    return payload.agent;
  }
  throw new Error('Invalid response');
}

export interface AgentsCreateParams {
  name: string;
  description?: string;
  avatar?: string;
  default_model?: string;
  tool_permissions?: ToolPermissions;
}

export async function agentsCreate(params: AgentsCreateParams): Promise<Agent> {
  const response: WsMessage = await getWsClient().send('agents.create', params);
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { agent: Agent };
    return payload.agent;
  }
  throw new Error('Invalid response');
}

export async function agentsHistory(agentId: string): Promise<AgentHistoryRun[]> {
  const response: WsMessage = await getWsClient().send('agents.history', { agent_id: agentId });
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { runs: AgentHistoryRun[] };
    return payload.runs || [];
  }
  return [];
}

export async function agentsHistoryMessages(agentId: string, runId: string): Promise<AgentHistoryMessage[]> {
  const response: WsMessage = await getWsClient().send('agents.history', { agent_id: agentId, run_id: runId });
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { messages: AgentHistoryMessage[] };
    return payload.messages || [];
  }
  return [];
}

//! Update/Delete agents (from settingsApi types)
import type { AgentUpdateParams, AgentUpdateResponse } from '../types/settings';

export async function agentsUpdate(params: AgentUpdateParams): Promise<AgentUpdateResponse> {
  const response: WsMessage = await getWsClient().send('agents.update', params);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as AgentUpdateResponse;
  }
  throw new Error('Invalid response');
}

export async function agentsDelete(agentId: string): Promise<{ success: boolean }> {
  const response: WsMessage = await getWsClient().send('agents.delete', { agent_id: agentId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as { success: boolean };
  }
  throw new Error('Invalid response');
}

// ========== External Agent APIs ==========

/// List available external agent templates
export async function externalAgentsListTemplates(): Promise<ExternalAgentTemplate[]> {
  const response: WsMessage = await getWsClient().send('external_agents.list_templates', {});
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { templates: ExternalAgentTemplate[] };
    return payload.templates || [];
  }
  return [];
}

/// List initialized external agents for a task
export async function externalAgentsList(taskId: string): Promise<InitializedExternalAgent[]> {
  const response: WsMessage = await getWsClient().send('external_agents.list', { task_id: taskId });
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { agents: InitializedExternalAgent[] };
    return payload.agents || [];
  }
  return [];
}

/// Scan-local result（扫描本地 claude/codex session 并造 external_agent 实例）
export interface ScanLocalResult {
  created_count: number;
  scanned_total: number;
  created: Array<{ agent_id: string; session_id: string; title: string; cwd: string }>;
  skipped: Array<{ agent_id: string; session_id: string }>;
}

/// Scan local claude/codex sessions by cwd and create external_agent instances for this task.
/// 复用 external_agent 体系：实例的 send 自动是 resume（claude --resume <sid>）。
export async function externalAgentsScanLocal(taskId: string): Promise<ScanLocalResult> {
  const response: WsMessage = await getWsClient().send('external_agents.scan_local', { task_id: taskId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as ScanLocalResult;
  }
  throw new Error('Invalid response');
}

/// Open interactive terminal result
export interface OpenTerminalResult {
  tool_context_id: string;
  command: string;
}

/// 为 external agent 起一个内嵌交互式 PTY 终端（resume claude/codex 会话）。
export async function externalAgentsOpenTerminal(taskId: string, agentId: string): Promise<OpenTerminalResult> {
  const response: WsMessage = await getWsClient().send('external_agents.open_terminal', { task_id: taskId, agent_id: agentId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as OpenTerminalResult;
  }
  throw new Error('Invalid response');
}

/// 关闭 external agent 内嵌终端（kill PTY + 注销 tool_context）。
export async function externalAgentsCloseTerminal(toolContextId: string): Promise<{ closed: boolean }> {
  const response: WsMessage = await getWsClient().send('external_agents.close_terminal', { tool_context_id: toolContextId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as { closed: boolean };
  }
  throw new Error('Invalid response');
}

/// 读取 external agent 的用户自定义环境变量（起终端时注入，如 HTTP_PROXY）。
export async function externalAgentsGetEnvVars(taskId: string, agentId: string): Promise<Record<string, string>> {
  const response: WsMessage = await getWsClient().send('external_agents.get_env_vars', { task_id: taskId, agent_id: agentId });
  if (response.payload && typeof response.payload === 'object') {
    const p = response.payload as { env_vars?: Record<string, string> };
    return p.env_vars || {};
  }
  return {};
}

/// 写回 external agent 的用户自定义环境变量（覆盖）。
export async function externalAgentsSetEnvVars(taskId: string, agentId: string, envVars: Record<string, string>): Promise<{ saved: boolean }> {
  const response: WsMessage = await getWsClient().send('external_agents.set_env_vars', { task_id: taskId, agent_id: agentId, env_vars: envVars });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as { saved: boolean };
  }
  throw new Error('Invalid response');
}

/// Initialize external agent session for a task
export async function externalAgentsInit(taskId: string, agentId: string): Promise<{ success: boolean }> {
  const response: WsMessage = await getWsClient().send('external_agents.init', { task_id: taskId, agent_id: agentId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as { success: boolean };
  }
  throw new Error('Invalid response');
}

/// Query external agent status
export async function externalAgentsStatus(taskId: string, agentId: string): Promise<ExternalAgentRunnerResult> {
  const response: WsMessage = await getWsClient().send('external_agents.status', { task_id: taskId, agent_id: agentId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as ExternalAgentRunnerResult;
  }
  throw new Error('Invalid response');
}

/// Update external agent context
export interface UpdateContextParams {
  context_update?: string;
  history_summary?: string;
  recent_conversation?: string;
}

export async function externalAgentsUpdateContext(taskId: string, agentId: string, params?: UpdateContextParams): Promise<ExternalAgentRunnerResult> {
  const response: WsMessage = await getWsClient().send('external_agents.update_context', {
    task_id: taskId,
    agent_id: agentId,
    ...params,
  });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as ExternalAgentRunnerResult;
  }
  throw new Error('Invalid response');
}

/// Takeover external agent session
/// Returns takeover_started status immediately
/// Subscribe to 'external_agent_takeover_completed' event for takeover_command
export interface TakeoverStartedResult {
  status: string;  // 'takeover_started'
  run_id: string;
  session_id?: string;
  message?: string;
}

/// Takeover completed event payload
export interface TakeoverCompletedEvent {
  type: 'external_agent_takeover_completed';
  agent_id: string;
  run_id: string;
  task_id: string;
  status: string;  // 'takeover_ready'
  takeover_type?: string;
  takeover_url?: string;
  takeover_command?: string;
}

export async function externalAgentsTakeover(taskId: string, agentId: string): Promise<TakeoverStartedResult> {
  const response: WsMessage = await getWsClient().send('external_agents.takeover', { task_id: taskId, agent_id: agentId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as TakeoverStartedResult;
  }
  throw new Error('Invalid response');
}

/// Subscribe to takeover completed events
export function subscribeTakeoverCompleted(handler: (event: TakeoverCompletedEvent) => void): () => void {
  return getWsClient().subscribe('external_agent_takeover_completed', (msg: WsMessage) => {
    if (msg.payload && typeof msg.payload === 'object') {
      handler(msg.payload as TakeoverCompletedEvent);
    }
  });
}

/// Delete external agent instance
export async function externalAgentsDelete(taskId: string, agentId: string): Promise<{ deleted: boolean; agent_id: string }> {
  const response: WsMessage = await getWsClient().send('external_agents.delete', { task_id: taskId, agent_id: agentId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as { deleted: boolean; agent_id: string };
  }
  throw new Error('Invalid response');
}

/// Subscribe to external agent created event (includes updated agents list)
export interface ExternalAgentCreatedEvent {
  type: 'external_agent_created';
  task_id: string;
  agent_id: string;
  template_id: string;
  status: string;
  agents: InitializedExternalAgent[];
  count: number;
}

export function subscribeExternalAgentCreated(handler: (event: ExternalAgentCreatedEvent) => void): () => void {
  return getWsClient().subscribe('external_agent_created', (msg: WsMessage) => {
    if (msg.payload && typeof msg.payload === 'object') {
      handler(msg.payload as ExternalAgentCreatedEvent);
    }
  });
}

/// Subscribe to external agent initialized event (includes updated agents list)
export interface ExternalAgentInitializedEvent {
  type: 'external_agent_initialized';
  task_id: string;
  agent_id: string;
  init_run_id: string;
  success: boolean;
  agents: InitializedExternalAgent[];
  count: number;
}

export function subscribeExternalAgentInitialized(handler: (event: ExternalAgentInitializedEvent) => void): () => void {
  return getWsClient().subscribe('external_agent_initialized', (msg: WsMessage) => {
    if (msg.payload && typeof msg.payload === 'object') {
      handler(msg.payload as ExternalAgentInitializedEvent);
    }
  });
}
export interface ExternalAgentDeletedEvent {
  type: 'external_agent_deleted';
  task_id: string;
  agent_id: string;
  agents: InitializedExternalAgent[];
  count: number;
}

export function subscribeExternalAgentDeleted(handler: (event: ExternalAgentDeletedEvent) => void): () => void {
  return getWsClient().subscribe('external_agent_deleted', (msg: WsMessage) => {
    if (msg.payload && typeof msg.payload === 'object') {
      handler(msg.payload as ExternalAgentDeletedEvent);
    }
  });
}

/// Subscribe to external agent queue updated event (when queue changes)
export interface ExternalAgentQueueUpdatedEvent {
  type: 'external_agent_queue_updated';
  task_id: string;
  agents: InitializedExternalAgent[];
  count: number;
}

export function subscribeExternalAgentQueueUpdated(handler: (event: ExternalAgentQueueUpdatedEvent) => void): () => void {
  return getWsClient().subscribe('external_agent_queue_updated', (msg: WsMessage) => {
    if (msg.payload && typeof msg.payload === 'object') {
      handler(msg.payload as ExternalAgentQueueUpdatedEvent);
    }
  });
}