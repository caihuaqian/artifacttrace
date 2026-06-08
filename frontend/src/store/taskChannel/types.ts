//! Task channel store types

import type { ChatMessage } from '../../components/MessageBubble';
import type { TraceEvent, QueueItem } from '../../services/api';
import type { RunFeedCard } from '../../types/runFeed';
import type { ActivityItem } from '../../utils/activity';

//! 单个 Run 的状态
export interface RunState {
  //! Run ID
  runId: string;
  //! Agent ID
  agentId: string;
  //! Agent name (for display)
  agentName: string;
  //! Agent avatar (emoji or character)
  agentAvatar?: string;
  //! Status: running, completed, failed, cancelled
  status: 'running' | 'completed' | 'failed' | 'cancelled';
  //! 消息列表
  messages: ChatMessage[];
  //! 开始时间
  startedAt: number;
  //! 完成时间
  completedAt?: number;
  //! 用户输入 (prompt)
  userPrompt?: string;
  //! 输入 token 数
  inputTokens?: number;
  //! 输出 token 数
  outputTokens?: number;
}

//! Agent 队列状态
export interface AgentQueueState {
  //! 队列项列表
  items: QueueItem[];
  //! 最后更新时间
  updatedAt: number;
}

//! Compact 进度状态
export interface CompactProgress {
  compactId: string;
  progress: number;
  message?: string;
  status: 'pending' | 'running' | 'completed' | 'failed';
}

//! Task 的状态（包含多个 run 和 activities）
export interface TaskRunsState {
  //! Run ID -> RunState
  runs: Record<string, RunState>;
  //! 所有 run ID 列表（按时间倒序）
  runIds: string[];
  //! 当前正在运行的 run IDs
  runningRunIds: string[];
  //! 是否已加载历史
  historyLoaded: boolean;
  //! 当前选中的 run ID
  selectedRunId?: string;
  //! Activity Feed 列表（按时间倒序）
  activities: ActivityItem[];
  //! 当前选中的 Activity ID
  selectedActivityId?: string;
  //! 等待派工的用户消息（用于生成系统派工消息）
  pendingUserMessage?: { text: string; timestamp: number; mentionedAgents: string[] };
  //! 等待队列中的消息（当有 run 正在执行时，新消息入队）
  pendingQueue: PendingQueueItem[];
  //! Agent 队列状态：agentId -> AgentQueueState
  agentQueues: Record<string, AgentQueueState>;
  //! Run Feed 卡片列表（按时间倒序，最新的在前）
  feedCards: RunFeedCard[];
  //! Run Feed 是否已加载
  feedCardsLoaded: boolean;
  //! Run 总数（来自 API，用于 Header 显示）
  totalRunsCount: number;
  //! 历史加载偏移量（用于分页）
  historyOffset: number;
  //! 是否有更多历史记录可加载
  hasMoreHistory: boolean;
  //! History Stats（精确统计，由后端推送）
  historyStats: {
    //! History Summary token 数
    historySummaryTokens: number;
    //! 历史消息 token 数
    historyMessagesTokens: number;
    //! 是否有 Compact Summary
    hasSummary: boolean;
    //! 最近消息数量
    recentMessagesCount: number;
    //! Compact 进度状态（用于显示进度条）
    compactProgress?: CompactProgress;
  };
  //! Task 级别累计 token 统计
  totalInputTokens: number;
  totalOutputTokens: number;
  //! 完成的 run 数量（用于触发 token 统计刷新）
  completedRunCount: number;
  //! Tool Output 缓存（用于实时显示长时工具的输出）
  toolOutputBuffers: Record<string, ToolOutputBuffer>;
}

//! Tool Output 缓存（用于实时显示 shell/http/mcp 等长时工具的输出）
export interface ToolOutputBuffer {
  //! 工具名称（shell, http, mcp 等）
  toolName: string;
  //! 开始时间
  startTime: number;
  //! 状态：running, completed, failed, cancelled
  status: 'running' | 'completed' | 'failed' | 'cancelled';
  //! 缓存的 output stream
  output: string;
  //! 输出流类型（stdout, stderr, progress, log 等）
  stream: string;
  //! 命令或参数（可选，用于显示在 tab 中）
  command?: string;
  //! Run ID（用于查找触发消息）
  runId?: string;
  //! Tool call ID (UUID format, for terminal tab)
  toolCallId?: string;
  //! PID（用于显示区分）
  pid?: number;
}

//! 队列中等待发送的消息
export interface PendingQueueItem {
  id: string;
  text: string;
  mentionedAgents: string[];
  timestamp: number;
  focusedFile?: string;
  selection?: { text: string; startLine: number; endLine: number };
}

//! 默认 task 状态
export const DEFAULT_TASK_STATE: TaskRunsState = {
  runs: {},
  runIds: [],
  runningRunIds: [],
  historyLoaded: false,
  selectedRunId: undefined,
  activities: [],
  selectedActivityId: undefined,
  pendingUserMessage: undefined,
  pendingQueue: [],
  agentQueues: {},
  feedCards: [],
  feedCardsLoaded: false,
  totalRunsCount: 0,
  historyOffset: 0,
  hasMoreHistory: false,
  historyStats: {
    historySummaryTokens: 0,
    historyMessagesTokens: 0,
    hasSummary: false,
    recentMessagesCount: 0,
    compactProgress: undefined,
  },
  totalInputTokens: 0,
  totalOutputTokens: 0,
  completedRunCount: 0,
  toolOutputBuffers: {},
};

//! Task channel store 接口
export interface TaskChannelStore {
  //! taskId -> TaskRunsState
  taskStates: Record<string, TaskRunsState>;

  //! 获取 task 状态
  getTaskState: (taskId: string) => TaskRunsState;

  //! 添加或更新 run
  upsertRun: (taskId: string, run: Partial<RunState> & { runId: string; agentId: string; agentName: string; agentAvatar?: string }) => void;

  //! 设置 run 状态
  setRunStatus: (taskId: string, runId: string, status: 'running' | 'completed' | 'failed' | 'cancelled') => void;

  //! 追加消息到 run
  addMessageToRun: (taskId: string, runId: string, message: ChatMessage) => void;

  //! 设置 run 的消息列表
  setRunMessages: (taskId: string, runId: string, messages: ChatMessage[]) => void;

  //! 设置 run 的 token 统计
  setRunTokens: (taskId: string, runId: string, inputTokens: number, outputTokens: number) => void;

  //! 更新 run 的流式消息
  updateStreamMessage: (taskId: string, runId: string, content: string) => void;

  //! 处理 TraceEvent
  handleTraceEvent: (taskId: string, event: TraceEvent, agents: { id: string; name: string; avatar?: string }[]) => void;

  //! 加载历史 runs
  loadHistoryRuns: (taskId: string, runs: {
    id: string;
    status: string;
    events?: TraceEvent[];
    created_at?: string;
    completed_at?: string;
  }[], agents?: { id: string; name: string; avatar?: string }[], total?: number) => void;

  //! 追加更多历史 runs（分页加载）
  appendHistoryRuns: (taskId: string, runs: {
    id: string;
    status: string;
    events?: TraceEvent[];
    created_at?: string;
    completed_at?: string;
  }[], agents?: { id: string; name: string; avatar?: string }[], total?: number) => void;

  //! 设置历史已加载
  setHistoryLoaded: (taskId: string, loaded: boolean) => void;

  //! 设置选中的 run
  setSelectedRun: (taskId: string, runId: string | undefined) => void;

  //! 删除 run
  removeRun: (taskId: string, runId: string) => void;

  //! 清空 task 状态
  clearTaskState: (taskId: string) => void;

  //! 判断是否有正在运行的 run
  isRunning: (taskId: string) => boolean;

  //! 判断特定 agent 是否正在运行
  isAgentRunning: (taskId: string, agentId: string) => boolean;

  //! 获取正在运行的 agent ID 列表
  getRunningAgentIds: (taskId: string) => string[];

  //! 获取活跃 Agent 数量
  getActiveAgentCount: (taskId: string) => number;

  //! 添加 Activity 到 Feed
  addActivity: (taskId: string, activity: ActivityItem) => void;

  //! 设置选中 Activity
  setSelectedActivity: (taskId: string, activityId: string | undefined) => void;

  //! 清空 Activities
  clearActivities: (taskId: string) => void;

  //! 设置等待派工的用户消息
  setPendingUserMessage: (taskId: string, message: { text: string; timestamp: number; mentionedAgents: string[] } | undefined) => void;

  //! 入队等待发送的消息
  enqueueMessage: (taskId: string, item: PendingQueueItem) => void;

  //! 出队并返回第一条消息
  dequeueMessage: (taskId: string) => PendingQueueItem | undefined;

  //! 获取队列长度
  getQueueLength: (taskId: string) => number;

  //! 清空队列
  clearQueue: (taskId: string) => void;

  //! 更新 Agent 队列状态
  updateAgentQueue: (taskId: string, agentId: string, items: QueueItem[]) => void;

  //! 添加队列项
  addQueueItem: (taskId: string, item: QueueItem) => void;

  //! 移除队列项
  removeQueueItem: (taskId: string, queueId: string) => void;

  //! 获取 Agent 队列长度
  getAgentQueueLength: (taskId: string, agentId: string) => number;

  //! 清空 Agent 队列
  clearAgentQueue: (taskId: string, agentId?: string) => void;

  //! 更新单个 RunFeedCard
  updateFeedCard: (taskId: string, runId: string, updates: Partial<RunFeedCard>) => void;

  //! 添加新的 RunFeedCard
  addFeedCard: (taskId: string, card: RunFeedCard) => void;

  //! 设置 Run Feed 列表
  setFeedCards: (taskId: string, cards: RunFeedCard[]) => void;

  //! 设置 Run Feed 已加载
  setFeedCardsLoaded: (taskId: string, loaded: boolean) => void;

  //! 从 TraceEvent 更新 FeedCard
  handleFeedCardEvent: (taskId: string, event: TraceEvent, agents: { id: string; name: string; avatar?: string }[]) => void;

  //! 加载历史 FeedCards
  loadHistoryFeedCards: (taskId: string, runs: {
    id: string;
    status: string;
    events?: TraceEvent[];
    created_at?: string;
    completed_at?: string;
  }[], agents: { id: string; name: string; avatar?: string }[]) => void;

  //! 移除 FeedCard
  removeFeedCard: (taskId: string, runId: string) => void;

  //! 更新 History Stats（由后端推送触发）
  updateHistoryStats: (taskId: string, stats: {
    historySummaryTokens: number;
    historyMessagesTokens: number;
    hasSummary: boolean;
    recentMessagesCount: number;
  }) => void;

  //! 设置 Compact 进度状态（响应 compact_started/compact_progress/compact_completed/compact_failed）
  setCompactProgress: (taskId: string, progress: CompactProgress | undefined) => void;

  //! 设置 Task 级别 token 统计（从 API 初始化）
  setTaskTokens: (taskId: string, inputTokens: number, outputTokens: number) => void;

  //! 累加 Task 级别 token 统计（run 完成时调用）
  addTaskTokens: (taskId: string, inputTokens: number, outputTokens: number) => void;

  //! 添加 Tool Output 缓存
  addToolOutputBuffer: (taskId: string, toolCallId: string, buffer: ToolOutputBuffer) => void;

  //! 更新 Tool Output 缓存（追加输出）
  updateToolOutputBuffer: (taskId: string, toolCallId: string, output: string) => void;

  //! 更新 Tool Output 命令（从 tools.list_running 获取）
  updateToolOutputCommand: (taskId: string, toolCallId: string, command: string) => void;

  //! 更新 Tool Output Run ID（从 tools.list_running 获取）
  updateToolOutputRunId: (taskId: string, toolCallId: string, runId: string) => void;

  //! 更新 Tool Output StartTime（从 tools.list_running 获取 UTC 时间戳）
  updateToolOutputStartTime: (taskId: string, toolCallId: string, startTime: number) => void;

  //! 更新 Tool Output PID（从 tools.list_running 获取）
  updateToolOutputPid: (taskId: string, toolCallId: string, pid: number) => void;

  //! 设置 Tool Output 的 output 内容（从 tools.list_running API 获取缓存）
  setToolOutputContent: (taskId: string, toolCallId: string, output: string) => void;

  //! 设置 Tool Output 状态
  setToolOutputStatus: (taskId: string, toolCallId: string, status: 'running' | 'completed' | 'failed' | 'cancelled') => void;

  //! 清理 Tool Output 缓存
  clearToolOutputBuffer: (taskId: string, toolCallId: string) => void;

  //! 获取正在运行的工具数量
  getRunningToolCount: (taskId: string) => number;
}