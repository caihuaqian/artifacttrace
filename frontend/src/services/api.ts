//! API 接口定义

import { getWsClient } from './ws';
import type { WsMessage, MessageHandler } from './ws';

// ============================================================================
// 类型定义
// ============================================================================

export interface Task {
  id: string;
  title: string;
  status: string;
  created_at: string;
  updated_at: string;
  total_input_tokens?: number;
  total_output_tokens?: number;
  marked_status?: 'completed' | 'in_progress';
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

export interface Run {
  id: string;
  task_id: string;
  agent_id: string;
  status: string;
  started_at?: string;
  completed_at?: string;
}

// ============================================================================
// Tasks API
// ============================================================================

export async function tasksList(): Promise<Task[]> {
  const response: WsMessage = await getWsClient().send('tasks.list', {});
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { tasks: Task[] };
    return payload.tasks || [];
  }
  return [];
}

export async function tasksCreate(title: string): Promise<Task> {
  const response: WsMessage = await getWsClient().send('tasks.create', { title });
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { task: Task };
    return payload.task;
  }
  throw new Error('Invalid response');
}

export async function tasksGet(taskId: string): Promise<Task> {
  const response: WsMessage = await getWsClient().send('tasks.get', { task_id: taskId });
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { task: Task };
    return payload.task;
  }
  throw new Error('Invalid response');
}

/// Update task properties (e.g., marked_status)
export interface TasksUpdateParams {
  task_id: string;
  marked_status?: 'completed' | 'in_progress' | null;
  title?: string;
}

export interface TasksUpdateResult {
  task_id: string;
  marked_status?: string;
  marked_at?: string;
  updated?: boolean;
}

export async function tasksUpdate(params: TasksUpdateParams): Promise<TasksUpdateResult> {
  const response: WsMessage = await getWsClient().send('tasks.update', params);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as TasksUpdateResult;
  }
  throw new Error('Invalid response');
}

// ============================================================================
// Task Browse API (文件浏览)
// ============================================================================

export interface BrowseItem {
  name: string;
  type: 'folder' | 'file';
  path: string;
  ext?: string;
  size?: number;
  is_artifact?: boolean;
}

export interface BrowseResult {
  task_id: string;
  path: string | null;
  folders: BrowseItem[];
  files: BrowseItem[];
}

export async function tasksBrowse(taskId: string, path?: string): Promise<BrowseResult> {
  const payload = path ? { task_id: taskId, path } : { task_id: taskId };
  const response: WsMessage = await getWsClient().send('tasks.browse', payload);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as BrowseResult;
  }
  throw new Error('Invalid response');
}

// ============================================================================
// File API (HTTP) - 文件读写
// ============================================================================

/// 读取文件内容
export async function fileRead(taskId: string, path: string): Promise<string> {
  const response = await fetch(`/api/files/${taskId}/${path}`);
  if (!response.ok) {
    const error = await response.json().catch(() => ({ message: response.statusText }));
    throw new Error(error.message || `Failed to read file: ${response.statusText}`);
  }
  return response.text();
}

/// 写入文件内容
export async function fileWrite(taskId: string, path: string, content: string): Promise<{ success: boolean; size: number }> {
  const response = await fetch(`/api/files/${taskId}/${path}`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: content,
  });
  if (!response.ok) {
    const error = await response.json().catch(() => ({ message: response.statusText }));
    throw new Error(error.message || `Failed to write file: ${response.statusText}`);
  }
  const result = await response.json();
  return { success: result.success, size: result.size };
}

/// 带进度的写入
export async function fileWriteWithProgress(
  taskId: string,
  path: string,
  content: string,
  onProgress?: (loaded: number, total: number) => void
): Promise<void> {
  return new Promise((resolve, reject) => {
    const xhr = new XMLHttpRequest();
    xhr.open('PUT', `/api/files/${taskId}/${path}`);
    xhr.setRequestHeader('Content-Type', 'application/json');
    xhr.upload.onprogress = (e) => {
      if (onProgress && e.lengthComputable) onProgress(e.loaded, e.total);
    };
    xhr.onload = () => xhr.status >= 200 && xhr.status < 300 ? resolve() : reject(new Error(xhr.statusText));
    xhr.onerror = () => reject(new Error('Network error'));
    xhr.send(content);
  });
}

/// 删除文件
export async function fileDelete(taskId: string, path: string): Promise<{ success: boolean }> {
  const response = await fetch(`/api/files/${taskId}/${path}`, {
    method: 'DELETE',
  });
  if (!response.ok) {
    const error = await response.json().catch(() => ({ message: response.statusText }));
    throw new Error(error.message || `Failed to delete file: ${response.statusText}`);
  }
  const result = await response.json();
  return { success: result.success };
}

/// 获取文件元信息
export async function fileInfo(taskId: string, path: string): Promise<{ size: number; type: string; lastModified: string }> {
  const response = await fetch(`/api/files/${taskId}/${path}`, { method: 'HEAD' });
  if (!response.ok) {
    throw new Error(`Failed to get file info: ${response.statusText}`);
  }
  return {
    size: parseInt(response.headers.get('Content-Length') || '0', 10),
    type: response.headers.get('Content-Type') || 'application/octet-stream',
    lastModified: response.headers.get('Last-Modified') || '',
  };
}

/// Subscribe to all events for a task (all agents)
export interface TasksSubscribeResult {
  subscribed: boolean;
  running_count: number;
  history_count?: number;
  queue_count?: number;
  agent_queues?: Record<string, QueueItem[]>;
  message?: string;
}

export async function tasksSubscribe(taskId: string): Promise<TasksSubscribeResult> {
  const response: WsMessage = await getWsClient().send('tasks.subscribe', { task_id: taskId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as TasksSubscribeResult;
  }
  throw new Error('Invalid response');
}

/// Export prompt context
export interface ExportPromptParams {
  task_id: string;
  agent_id?: string;
  focused_file?: string;
  selection?: {
    text: string;
    start_line: number;
    end_line: number;
    byte_offset: number;
    byte_count: number;
  };
  history_limit?: number;
}

export interface ExportPromptResult {
  markdown: string;
  bytes: number;
}

export async function tasksExportPrompt(params: ExportPromptParams): Promise<ExportPromptResult> {
  const response: WsMessage = await getWsClient().send('tasks.export_prompt', params);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as ExportPromptResult;
  }
  throw new Error('Invalid response');
}

/// Get token usage stats for runs
export interface RunsTokenStatsResult {
  task_id: string;
  agent_id?: string;
  input_tokens: number;
  output_tokens: number;
}

export async function runsTokenStats(taskId: string, agentId?: string): Promise<RunsTokenStatsResult> {
  const payload = agentId ? { task_id: taskId, agent_id: agentId } : { task_id: taskId };
  const response: WsMessage = await getWsClient().send('runs.token_stats', payload);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as RunsTokenStatsResult;
  }
  throw new Error('Invalid response');
}

// ============================================================================
// Agents API
// ============================================================================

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

// ============================================================================
// Runs API
// ============================================================================

/// UI context for run start - user focus information
export interface RunStartContext {
  /// Currently focused file (relative to task directory)
  focused_file?: string;
  /// Selected text information
  selection?: {
    text: string;
    start_line: number;
    end_line: number;
    byte_offset: number;
    byte_count: number;
  };
}

export async function runsList(taskId?: string): Promise<Run[]> {
  const payload = taskId ? { task_id: taskId } : {};
  const response: WsMessage = await getWsClient().send('runs.list', payload);
  if (response.payload && typeof response.payload === 'object') {
    const p = response.payload as { runs: Run[] };
    return p.runs || [];
  }
  return [];
}

export async function runsStart(params: {
  run_id?: string;
  task_id?: string;
  agent_id?: string;
  mode?: 'task' | 'agent';
  history_mode?: 'one_on_one' | 'workgroup';
  inputs?: unknown;
  context?: RunStartContext;
}): Promise<{ run_id: string; status: string; output?: string; error?: string; message?: string }> {
  const response: WsMessage = await getWsClient().send('runs.start', params);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as { run_id: string; status: string; output?: string; error?: string; message?: string };
  }
  throw new Error('Invalid response');
}

// ============================================================================
// Runs History API
// ============================================================================

export interface RunDetail {
  id: string;
  status: string;
  created_at?: string;
  completed_at?: string;
  /// Raw TraceEvent array (new format)
  events?: TraceEvent[];
}

export interface RunsHistoryParams {
  task_id?: string;
  agent_id?: string;
  offset?: number;
  count?: number;
}

export interface RunsHistoryResponse {
  runs: RunDetail[];
  total: number;
  offset: number;
  count: number;
}

export async function runsHistory(params: RunsHistoryParams): Promise<RunsHistoryResponse> {
  const response: WsMessage = await getWsClient().send('runs.history', params);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as RunsHistoryResponse;
  }
  return { runs: [], total: 0, offset: 0, count: 20 };
}

// ============================================================================
// Trace API (订阅)
// ============================================================================

/// TraceEvent - 与后端 TraceEvent 结构一致
export interface TraceEvent {
  event_id: string;
  event_type: TraceEventType;
  timestamp: number;
  run_id: string;
  step_id?: string;
  agent_id?: string;
  task_id?: string;
  content?: string;
  tool_calls?: ToolCallInfo[];
  tail?: DpmlTail;
  head?: DpmlHead;
  tool_call_id?: string;
  model_call_id?: string;
}

export type TraceEventType =
  | 'run_started'
  | 'run_completed'
  | 'run_failed'
  | 'run_cancelled'
  | 'run_queued'
  | 'run_dequeued'
  | 'model_call_started'
  | 'model_call_completed'
  | 'model_call_failed'
  | 'tool_call_started'
  | 'tool_call_completed'
  | 'tool_call_failed'
  | 'model_call_chunk'  // 流式事件，不持久化
  | 'tool_call_chunk'   // 工具调用流式进度，不持久化
  | 'file_changed';  // 文件变化事件，不持久化，用于前端刷新

export interface ToolCallInfo {
  id: string;
  name: string;
  arguments: unknown;
}

export interface DpmlTail {
  inputs?: DpmlDataRef[];
  algorithm: AlgorithmRef;
  configuration?: Record<string, unknown>;
}

export interface DpmlHead {
  outputs?: DpmlDataRef[];
  side_effects?: SideEffect[];
  status: ExecutionStatus;
  error?: string;
  duration_ms?: number;
  token_usage?: {
    input: number;
    output: number;
  };
}

export interface DpmlDataRef {
  data_type: string;
  data_id: string;
  ref_type: string;
  content?: string;
}

export interface AlgorithmRef {
  algo_type: string;
  algo_id: string;
}

export interface SideEffect {
  effect_type: string;
  affected_data: DpmlDataRef;
}

export type ExecutionStatus = 'success' | 'failed' | 'partial_success' | 'awaiting_confirmation' | 'cancelled';

// Legacy RunEvent type for backward compatibility (deprecated)
export interface RunEvent {
  type: string;
  run_id?: string;
  agent_id?: string;
  task_id?: string;
  status?: string;
  content?: string;
  tool_name?: string;
  arguments?: unknown;
  result?: string;
  error?: string;
}

export interface TraceSubscribeResult {
  subscribed: boolean;
  run_id?: string;
  history_count?: number;
  message?: string;
}

export async function runsSubscribe(taskId: string, agentId: string): Promise<TraceSubscribeResult> {
  const response: WsMessage = await getWsClient().send('runs.subscribe', {
    task_id: taskId,
    agent_id: agentId,
  });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as TraceSubscribeResult;
  }
  throw new Error('Invalid response');
}

export async function runsUnsubscribe(taskId: string, agentId: string): Promise<void> {
  await getWsClient().send('runs.unsubscribe', {
    task_id: taskId,
    agent_id: agentId,
  });
}

export function subscribeRunEvents(handler: MessageHandler): () => void {
  // Subscribe to run.event, task.history_stats_updated, and history.compacted
  const unsub1 = getWsClient().subscribe('run.event', handler);
  const unsub2 = getWsClient().subscribe('task.history_stats_updated', handler);
  const unsub3 = getWsClient().subscribe('history.compacted', handler);
  return () => {
    unsub1();
    unsub2();
    unsub3();
  };
}

/// Stop a running run
export async function runsStop(runId: string): Promise<{ run_id: string; status: string; message?: string }> {
  const response: WsMessage = await getWsClient().send('runs.stop', { run_id: runId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as { run_id: string; status: string; message?: string };
  }
  throw new Error('Invalid response');
}

/// Delete a run
export async function runsDelete(runId: string): Promise<{ deleted: boolean; run_id: string }> {
  const response: WsMessage = await getWsClient().send('runs.delete', { run_id: runId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as { deleted: boolean; run_id: string };
  }
  throw new Error('Invalid response');
}

// ============================================================================
// Queue API
// ============================================================================

/// Queue item info
export interface QueueItem {
  queue_id: string;
  task_id: string;
  agent_id: string;
  enqueued_at: number;
  prompt_summary: string;
  call_from?: string;
  depth: number;
}

/// Get queue for a task/agent
export async function runsGetQueue(taskId: string, agentId?: string): Promise<QueueItem[]> {
  const response: WsMessage = await getWsClient().send('runs.get_queue', {
    task_id: taskId,
    agent_id: agentId,
  });
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { queue: QueueItem[] };
    return payload.queue || [];
  }
  throw new Error('Invalid response');
}

/// Cancel a queued request
export async function runsCancelQueued(queueId: string): Promise<{ queue_id: string; cancelled: boolean }> {
  const response: WsMessage = await getWsClient().send('runs.cancel_queued', { queue_id: queueId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as { queue_id: string; cancelled: boolean };
  }
  throw new Error('Invalid response');
}

/// Clear queue for a task/agent
export async function runsClearQueue(taskId: string, agentId?: string): Promise<{ cleared_count: number }> {
  const response: WsMessage = await getWsClient().send('runs.clear_queue', {
    task_id: taskId,
    agent_id: agentId,
  });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as { cleared_count: number };
  }
  throw new Error('Invalid response');
}

// ============================================================================
// Artifacts API
// ============================================================================

/// List all artifacts for a task
export async function artifactsList(taskId: string): Promise<string[]> {
  const response: WsMessage = await getWsClient().send('artifacts.list', { task_id: taskId });
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { artifacts: string[] };
    return payload.artifacts || [];
  }
  return [];
}

/// Mark a file as artifact
export async function artifactsMark(taskId: string, path: string): Promise<{ marked: boolean; path: string }> {
  const response: WsMessage = await getWsClient().send('artifacts.mark', { task_id: taskId, path });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as { marked: boolean; path: string };
  }
  throw new Error('Invalid response');
}

/// Unmark a file as artifact
export async function artifactsUnmark(taskId: string, path: string): Promise<{ unmarked: boolean; path: string }> {
  const response: WsMessage = await getWsClient().send('artifacts.unmark', { task_id: taskId, path });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as { unmarked: boolean; path: string };
  }
  throw new Error('Invalid response');
}

// ============================================================================
// Artifacts Global API (Cross-workspace)
// ============================================================================

/// Artifact record from indexer
export interface ArtifactRecord {
  id: string;
  path: string;
  name: string;
  ext?: string;
  task_id?: string;
  role: string;
  size?: number;
  created_at?: number;
  updated_at?: number;
  is_deleted: boolean;
}

/// Run record from indexer
export interface RunRecord {
  run_id: string;
  task_id: string;
  agent_id?: string;
  status: string;
  started_at?: number;
  finished_at?: number;
}

/// Global list artifacts params
export interface ArtifactsGlobalListParams {
  task_id?: string;
  ext?: string;
  role?: string;
  search?: string;
  offset?: number;
  limit?: number;
}

/// Global list artifacts response
export interface ArtifactsGlobalListResponse {
  artifacts: ArtifactRecord[];
  total: number;
  offset: number;
  limit: number;
}

/// List artifacts across workspace
export async function artifactsGlobalList(params: ArtifactsGlobalListParams = {}): Promise<ArtifactsGlobalListResponse> {
  const response: WsMessage = await getWsClient().send('artifacts.global_list', params);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as ArtifactsGlobalListResponse;
  }
  throw new Error('Invalid response');
}

/// Search artifacts
export async function artifactsSearch(query: string, taskId?: string, offset = 0, limit = 50): Promise<ArtifactsGlobalListResponse> {
  const response: WsMessage = await getWsClient().send('artifacts.search', { query, task_id: taskId, offset, limit });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as ArtifactsGlobalListResponse;
  }
  throw new Error('Invalid response');
}

/// Get single artifact detail
export async function artifactsGet(artifactId: string): Promise<ArtifactRecord> {
  const response: WsMessage = await getWsClient().send('artifacts.get', { artifact_id: artifactId });
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { artifact: ArtifactRecord };
    return payload.artifact;
  }
  throw new Error('Invalid response');
}

/// Artifact trace response
export interface ArtifactsTraceResponse {
  artifact_id: string;
  produced_by: RunRecord[];
  used_by: RunRecord[];
}

/// Get artifact trace (upstream/downstream runs)
export async function artifactsTrace(artifactId: string): Promise<ArtifactsTraceResponse> {
  const response: WsMessage = await getWsClient().send('artifacts.trace', { artifact_id: artifactId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as ArtifactsTraceResponse;
  }
  throw new Error('Invalid response');
}

/// Reindex result
export interface ArtifactsReindexResponse {
  success: boolean;
  stats: {
    runs_count: number;
    artifacts_count: number;
    relations_count: number;
  };
  duration_ms: number;
}

/// Rebuild artifact index
export async function artifactsReindex(force = false): Promise<ArtifactsReindexResponse> {
  const response: WsMessage = await getWsClient().send('artifacts.reindex', { force });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as ArtifactsReindexResponse;
  }
  throw new Error('Invalid response');
}

/// Filters response
export interface ArtifactsFiltersResponse {
  task_ids: string[];
  extensions: string[];
  roles: string[];
}

/// Get available filter options
export async function artifactsFilters(): Promise<ArtifactsFiltersResponse> {
  const response: WsMessage = await getWsClient().send('artifacts.filters', {});
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as ArtifactsFiltersResponse;
  }
  throw new Error('Invalid response');
}

// ============================================================================
// Debug / Manual Init API
// ============================================================================

/// Init index response
export interface ArtifactsInitIndexResponse {
  status: 'completed' | 'indexing';
  stats?: {
    runs_count: number;
    artifacts_count: number;
    relations_count: number;
  };
  duration_ms?: number;
  db_path?: string;
  message?: string;
}

/// Manually initialize artifact index (for debugging)
export async function artifactsInitIndex(): Promise<ArtifactsInitIndexResponse> {
  const response: WsMessage = await getWsClient().send('artifacts.init_index', {});
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as ArtifactsInitIndexResponse;
  }
  throw new Error('Invalid response');
}

/// Index status response
export interface ArtifactsIndexStatusResponse {
  status: 'not_indexed' | 'indexing' | 'indexed' | 'error';
  error?: string;
  stats?: {
    artifacts_count: number;
    tasks_count: number;
  };
  db_path?: string;
}

/// Get artifact index status (for debugging)
export async function artifactsIndexStatus(): Promise<ArtifactsIndexStatusResponse> {
  const response: WsMessage = await getWsClient().send('artifacts.index_status', {});
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as ArtifactsIndexStatusResponse;
  }
  throw new Error('Invalid response');
}

// ============================================================================
// Trace API
// ============================================================================

/// Run-File relation record
export interface RunFileRelation {
  run_id: string;
  step_id?: string;
  task_id: string;
  data_id: string;
  data_type: string;
  relation_type: 'read' | 'write' | 'modify';
  created_at: number;
}

/// Trace relations response (query by data_id)
export interface TraceRelationsResponse {
  data_id: string;
  produced_by: Array<{
    run_id: string;
    step_id?: string;
    task_id: string;
    data_id: string;
    data_type: string;
    relation_type: string;
  }>;
  used_by: Array<{
    run_id: string;
    step_id?: string;
    task_id: string;
    data_id: string;
    data_type: string;
    relation_type: string;
  }>;
  runs: RunRecord[];
  /// 间接相关的 Run（只通过 History 关系关联，不读写该 data）
  indirect_runs?: RunRecord[];
  /// History 关系：前驱和后继两组
  history_relations?: {
    predecessors: Array<{
      from_run: string;
      to_run: string;
    }>;
    successors: Array<{
      from_run: string;
      to_run: string;
    }>;
  };
}

/// Run relations response (query by run_id)
export interface RunRelationsResponse {
  run_id: string;
  produced: Array<{
    run_id: string;
    step_id?: string;
    task_id: string;
    data_id: string;
    data_type: string;
    relation_type: string;
  }>;
  used: Array<{
    run_id: string;
    step_id?: string;
    task_id: string;
    data_id: string;
    data_type: string;
    relation_type: string;
  }>;
  run?: RunRecord;
  /// History 上下文：同 Task 下的前驱/后继 Run
  history_context?: {
    /// 前驱 Run（History Summary 来源）
    predecessor?: RunRecord;
    /// 后继 Run 列表（使用了该 Run 的 History）
    successors: RunRecord[];
    /// 在 Task 中的位置（第几个 Run）
    position: number;
    /// Task 下总 Run 数
    total_runs: number;
  };
}

/// Get relations for a data_id (file, user_input, etc.)
export async function traceGetRelations(dataId: string, taskId?: string): Promise<TraceRelationsResponse> {
  const params = taskId ? { data_id: dataId, task_id: taskId } : { data_id: dataId };
  const response: WsMessage = await getWsClient().send('trace.get_relations', params);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as TraceRelationsResponse;
  }
  throw new Error('Invalid response');
}

/// Get relations for a run_id (files, inputs, outputs related to this run)
export async function traceGetRunRelations(runId: string): Promise<RunRelationsResponse> {
  const response: WsMessage = await getWsClient().send('trace.get_relations', { run_id: runId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as RunRelationsResponse;
  }
  throw new Error('Invalid response');
}

// ============================================================================
// Settings API
// ============================================================================

import type {
  SettingsGetResponse,
  SettingsUpdateParams,
  SettingsUpdateResponse,
  AgentUpdateParams,
  AgentUpdateResponse,
} from '../types/settings';

/// Get current settings
export async function settingsGet(): Promise<SettingsGetResponse> {
  const response: WsMessage = await getWsClient().send('settings.get', {});
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as SettingsGetResponse;
  }
  throw new Error('Invalid response');
}

/// Update settings (partial update)
export async function settingsUpdate(params: SettingsUpdateParams): Promise<SettingsUpdateResponse> {
  const response: WsMessage = await getWsClient().send('settings.update', params);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as SettingsUpdateResponse;
  }
  throw new Error('Invalid response');
}

/// Update agent
export async function agentsUpdate(params: AgentUpdateParams): Promise<AgentUpdateResponse> {
  const response: WsMessage = await getWsClient().send('agents.update', params);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as AgentUpdateResponse;
  }
  throw new Error('Invalid response');
}

/// Delete agent
export async function agentsDelete(agentId: string): Promise<{ success: boolean }> {
  const response: WsMessage = await getWsClient().send('agents.delete', { agent_id: agentId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as { success: boolean };
  }
  throw new Error('Invalid response');
}

// ============================================================================
// Tools API
// ============================================================================

/// Tool info from tools.list
export interface ToolInfo {
  name: string;
  description: string;
  source: 'builtin' | 'mcp';
  server?: string;
  original_name?: string;
}

/// Tools list response
export interface ToolsListResponse {
  tools: ToolInfo[];
  total: number;
}

/// Get list of all available tools (builtin + MCP)
export async function toolsList(): Promise<ToolsListResponse> {
  const response: WsMessage = await getWsClient().send('tools.list', {});
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as ToolsListResponse;
  }
  throw new Error('Invalid response');
}

// ============================================================================
// History API (Token Estimation & Compact)
// ============================================================================

/// Token estimate response
export interface TokenEstimateResponse {
  system_prompt_tokens: number;
  history_summary_tokens: number;
  history_messages_tokens: number;
  user_input_tokens: number;
  context_tokens: number;
  total_tokens: number;
  has_summary: boolean;
  recent_messages_count: number;
}

/// Compact result response
export interface CompactResultResponse {
  summary_id: string | null;
  compacted_runs: number;
  original_tokens: number;
  summary_tokens: number;
  saved_tokens: number;
  message?: string;
}

/// Estimate tokens for current context (WebSocket)
export async function estimateTokens(
  taskId: string,
  agentId: string,
  userInput?: string,
  context?: {
    focused_file?: string;
    selection?: {
      text: string;
      start_line: number;
      end_line: number;
      byte_offset: number;
      byte_count: number;
    };
  },
  historyMode?: string
): Promise<TokenEstimateResponse> {
  const response = await getWsClient().send('runs.estimate', {
    task_id: taskId,
    agent_id: agentId,
    user_input: userInput,
    context,
    history_mode: historyMode,
  });
  return response.payload as TokenEstimateResponse;
}

/// Compact history messages via WebSocket
/// Note: Uses 120s timeout because LLM summarization can be slow
export async function compactHistory(
  taskId: string,
  agentId?: string,
  keepRecent: number = 5
): Promise<CompactResultResponse> {
  // 120 seconds timeout for LLM-based compact operation
  const response: WsMessage = await getWsClient().send('history.compact', {
    task_id: taskId,
    agent_id: agentId,
    keep_recent: keepRecent,
  }, 120000);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as CompactResultResponse;
  }
  throw new Error('Invalid response');
}

// ============================================================================
// Docs API (User Guide)
// ============================================================================

/// Get user guide document content
export async function docsUserGuideGet(name: string, lang: string): Promise<string> {
  const response = await fetch(`/api/docs/user-guide?name=${encodeURIComponent(name)}&lang=${encodeURIComponent(lang)}`);
  if (!response.ok) {
    throw new Error(`Failed to load document: ${response.status}`);
  }
  return response.text();
}

/// Get user guide image
export function docsUserGuideImageUrl(filename: string): string {
  return `/api/docs/user-guide/images/${encodeURIComponent(filename)}`;
}