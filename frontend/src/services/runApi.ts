//! Run API endpoints

import { getWsClient } from './ws';
import type { WsMessage, MessageHandler } from './ws';
import type { QueueItem } from './taskApi';
import type { InjectionPlan } from './historyApi';

export interface Run {
  id: string;
  task_id: string;
  agent_id: string;
  status: string;
  started_at?: string;
  completed_at?: string;
}

//! RunStartContext - unified context for runs.start, runs.estimate, tasks.export_prompt
export interface RunStartContext {
  /// Selected text in editor
  selection?: {
    text: string;
    start_line: number;
    end_line: number;
    byte_offset: number;
    byte_count: number;
  };
  /// Expanded directories in file tree
  expanded_dirs?: string[];
  /// Tab attention info (focus time, recently viewed)
  /// The focused file is inferred from tabs where last_activated_at=0
  tab_attention?: {
    tabs: Array<{
      path: string;
      focus_time_ms: number;
      last_activated_at: number; //! Active tab = 0
      was_edited: boolean;
    }>;
    recent_closed?: Array<{
      path: string;
      closed_at: number;
      was_edited: boolean;
    }>;
  };
}

export async function runsStart(params: {
  run_id?: string;
  task_id?: string;
  agent_id?: string;
  mode?: 'task' | 'agent';
  history_mode?: 'one_on_one' | 'workgroup';
  inputs?: unknown;
  context?: RunStartContext;
  injection_plan?: InjectionPlan;
}): Promise<RunsStartResult> {
  const response: WsMessage = await getWsClient().send('runs.start', params);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as RunsStartResult;
  }
  throw new Error('Invalid response');
}

/// runs.start 返回结果（支持多种状态）
export interface RunsStartResult {
  /// 运行状态：'queued'（排队中）| 'started'（已启动）
  status: 'queued' | 'started' | string;
  /// run_id（status='started' 时存在）
  run_id?: string;
  /// queue_id（status='queued' 时存在）
  queue_id?: string;
  /// task_id
  task_id?: string;
  /// agent_id
  agent_id?: string;
  /// session_id（外部智能体）
  session_id?: string;
  /// 提示信息
  message?: string;
  /// 错误信息
  error?: string;
}

//! Run Detail
export interface RunDetail {
  id: string;
  status: string;
  created_at?: string;
  completed_at?: string;
  events?: TraceEvent[];
}

export interface RunsListParams {
  task_id?: string;
  agent_id?: string;
  offset?: number;
  count?: number;
}

export interface RunsListResponse {
  runs: RunDetail[];
  total: number;
  offset: number;
  count: number;
}

export async function runsList(params: RunsListParams): Promise<RunsListResponse> {
  const response: WsMessage = await getWsClient().send('runs.list', params);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as RunsListResponse;
  }
  return { runs: [], total: 0, offset: 0, count: 20 };
}

//! TraceEvent types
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
  tool_context_id?: string;
}

export type TraceEventType =
  | 'run_started'
  | 'run_completed'
  | 'run_failed'
  | 'run_cancelled'
  | 'run_queued'
  | 'run_dequeued'
  | 'compact_started'
  | 'compact_progress'
  | 'compact_completed'
  | 'compact_failed'
  | 'model_call_started'
  | 'model_call_completed'
  | 'model_call_failed'
  | 'tool_call_started'
  | 'tool_call_completed'
  | 'tool_call_failed'
  | 'model_call_chunk'
  | 'tool_call_chunk'
  | 'tool_output_chunk'
  | 'external_call_output_chunk'
  | 'file_changed'
  | 'tool_context_started'
  | 'tool_context_progress'
  | 'tool_context_completed'
  | 'tool_context_failed'
  | 'tool_context_cancelled';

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
  token_usage?: { input: number; output: number };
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

//! Subscribe to run events
export interface TraceSubscribeResult {
  subscribed: boolean;
  run_id?: string;
  history_count?: number;
  message?: string;
}

export async function agentsSubscribe(agentId: string, taskId?: string): Promise<TraceSubscribeResult> {
  const response: WsMessage = await getWsClient().send('agents.subscribe', {
    agent_id: agentId,
    task_id: taskId,
  });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as TraceSubscribeResult;
  }
  throw new Error('Invalid response');
}

export async function agentsUnsubscribe(agentId: string, taskId?: string): Promise<void> {
  await getWsClient().send('agents.unsubscribe', {
    agent_id: agentId,
    task_id: taskId,
  });
}

export function subscribeRunEvents(handler: MessageHandler): () => void {
  // Compact 事件现在作为 TraceEvent (compact_started, compact_completed, compact_failed)
  // 通过 'run.event' 通道发送
  const unsub1 = getWsClient().subscribe('run.event', handler);
  const unsub2 = getWsClient().subscribe('task.history_stats_updated', handler);
  const unsub3 = getWsClient().subscribe('run.deleted', handler);
  return () => {
    unsub1();
    unsub2();
    unsub3();
  };
}

export async function runsStop(runId: string): Promise<{ run_id: string; status: string; message?: string }> {
  const response: WsMessage = await getWsClient().send('runs.stop', { run_id: runId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as { run_id: string; status: string; message?: string };
  }
  throw new Error('Invalid response');
}

export async function runsDelete(runId: string): Promise<{ deleted: boolean; run_id: string }> {
  const response: WsMessage = await getWsClient().send('runs.delete', { run_id: runId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as { deleted: boolean; run_id: string };
  }
  throw new Error('Invalid response');
}

//! Queue operations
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

export async function runsCancelQueued(queueId: string): Promise<{ queue_id: string; cancelled: boolean }> {
  const response: WsMessage = await getWsClient().send('runs.cancel_queued', { queue_id: queueId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as { queue_id: string; cancelled: boolean };
  }
  throw new Error('Invalid response');
}

//! Cancel running tool (supports both tool_call_id and tool_context_id)
export async function toolsCancel(id: string, isBackgroundTool = false): Promise<{ cancelled: boolean; tool_context_id?: string; tool_call_id?: string }> {
  const payload = isBackgroundTool
    ? { tool_context_id: id }
    : { tool_call_id: id };
  const response: WsMessage = await getWsClient().send('tools.cancel', payload);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as { cancelled: boolean; tool_context_id?: string; tool_call_id?: string };
  }
  throw new Error('Invalid response');
}

//! Switch tool to async execution mode
export interface ToolsSwitchAsyncResult {
  status: 'switched_to_background';
  tool_context_id: string;
  tool_call_id: string;
  current_output: string;
  duration_ms: number;
  message: string;
}

export async function toolsSwitchAsync(toolCallId: string): Promise<ToolsSwitchAsyncResult> {
  const response: WsMessage = await getWsClient().send('tools.switch_async', { tool_call_id: toolCallId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as ToolsSwitchAsyncResult;
  }
  throw new Error('Invalid response');
}

//! BackgroundTool status info
export interface BackgroundToolStatusInfo {
  tool_context_id: string;
  tool_call_id: string;
  tool_name: string;
  run_id: string;
  task_id: string;
  agent_id?: string;
  status: 'running' | 'completed' | 'failed' | 'cancelled';
  start_time_ms: number;
  pid?: number;
  error?: string;
  command?: string;
  output_buffer?: string;
  arguments?: Record<string, unknown>;
  /// 是否为常驻服务
  persistent?: boolean;
  /// 常驻服务名称
  persistent_name?: string;
  /// 进程来源类型
  source_type?: 'shell' | 'mcp_stdio' | 'chrome' | 'daemon';
}

//! List running background tools with optional filters
export interface ToolsListRunningFilter {
  task_id?: string;
  persistent_only?: boolean;
}

export async function toolsListRunning(
  filter?: ToolsListRunningFilter
): Promise<{ tools: BackgroundToolStatusInfo[]; total: number }> {
  const response: WsMessage = await getWsClient().send('tools.list_running', filter || {});
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as { tools: BackgroundToolStatusInfo[]; total: number };
  }
  throw new Error('Invalid response');
}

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

//! Token stats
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