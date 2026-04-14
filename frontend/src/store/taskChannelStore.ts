//! Task channel store - Activity Feed 模式
//!
//! 中列显示 Activity Feed（用户友好的活动流）
//! 右侧显示选中 Activity 的详情或文件预览

import { create } from 'zustand';
import type { ChatMessage } from '../components/MessageBubble';
import type { TraceEvent } from '../services/api';
import type { QueueItem } from '../services/api';
import type { RunFeedCard } from '../types/runFeed';
import { parseTraceEventsToMessages, handleRealtimeTraceEvent } from '../utils/traceEventParser';
import { buildFeedCardsFromHistory, updateFeedCardFromEvent } from '../utils/runFeedParser';
import type { ActivityItem } from '../utils/activity';
import { traceEventToActivity } from '../utils/activity';

// ============================================================================
// 流式内容缓冲区 - 减少 React 状态更新频率
// ============================================================================

/// 流式内容缓冲区（mutable，避免触发 React 更新）
interface StreamBuffer {
  /// 累积的内容
  content: string;
  /// 最后同步时间
  lastSyncTime: number;
  /// 同步定时器 ID
  syncTimerId: number | null;
  /// 对应的 taskId
  taskId: string;
  /// 对应的 runId
  runId: string;
  /// 是否有待处理的工具进度更新
  hasToolProgress?: boolean;
  /// 最后一个工具进度事件
  lastToolEvent?: TraceEvent;
}

/// 全局流式缓冲区 Map: runId -> StreamBuffer
const streamBuffers = new Map<string, StreamBuffer>();

/// 同步间隔（毫秒）- 使用较长间隔避免超出 React 更新深度限制
const STREAM_SYNC_INTERVAL = 500;

/// 同步缓冲区内容到状态（使用 requestAnimationFrame 进行批处理）
function syncStreamBufferToState(
  runId: string,
  store: TaskChannelStore
): void {
  const buffer = streamBuffers.get(runId);
  if (!buffer || buffer.content.length === 0) return;

  // 清除定时器
  if (buffer.syncTimerId !== null) {
    clearTimeout(buffer.syncTimerId);
    buffer.syncTimerId = null;
  }

  // 使用 requestAnimationFrame 确保与 React 渲染周期同步
  requestAnimationFrame(() => {
    // 双重检查 - 缓冲区可能已被清除
    const currentBuffer = streamBuffers.get(runId);
    if (!currentBuffer) return;

    // 获取当前状态
    const taskState = store.getTaskState(currentBuffer.taskId);
    const run = taskState?.runs[runId];
    if (!run) return;

    let newMessages = run.messages;

    // 1. 处理流式文本内容
    if (currentBuffer.content.length > 0) {
      const placeholderId = `stream-${runId}`;
      const placeholderIdx = newMessages.findIndex(m => m.id === placeholderId);
      const placeholderTexts = ['...', '正在处理...', '正在思考...'];

      if (placeholderIdx >= 0) {
        newMessages = [...newMessages];
        const currentContent = newMessages[placeholderIdx].content || '';
        const newContent = placeholderTexts.includes(currentContent)
          ? currentBuffer.content
          : currentContent + currentBuffer.content;
        newMessages[placeholderIdx] = {
          ...newMessages[placeholderIdx],
          content: newContent,
        };
      } else {
        newMessages = [
          ...newMessages,
          {
            id: placeholderId,
            role: 'assistant',
            content: currentBuffer.content,
            timestamp: Date.now(),
            runId,
            agentId: run.agentId,
            agentName: run.agentName,
            agentAvatar: run.agentAvatar,
          },
        ];
      }
      currentBuffer.content = '';
    }

    // 2. 处理工具进度更新
    if (currentBuffer.hasToolProgress && currentBuffer.lastToolEvent) {
      newMessages = handleRealtimeTraceEvent(
        newMessages,
        currentBuffer.lastToolEvent,
        runId,
        run.agentId ? { id: run.agentId, name: run.agentName, avatar: run.agentAvatar } : undefined
      );
      currentBuffer.hasToolProgress = false;
      currentBuffer.lastToolEvent = undefined;
    }

    currentBuffer.lastSyncTime = Date.now();

    // 更新状态
    store.setRunMessages(currentBuffer.taskId, runId, newMessages);
  });
}

/// 处理流式 chunk - 追加到缓冲区，定时同步到状态
function handleStreamChunk(
  taskId: string,
  runId: string,
  content: string,
  store: TaskChannelStore
): void {
  // 获取或创建缓冲区
  let buffer = streamBuffers.get(runId);
  if (!buffer) {
    buffer = {
      content: '',
      lastSyncTime: Date.now(),
      syncTimerId: null,
      taskId,
      runId,
    };
    streamBuffers.set(runId, buffer);
  }

  // 追加内容到缓冲区
  buffer.content += content;

  // 如果没有定时器，设置一个定时同步（较长间隔）
  if (buffer.syncTimerId === null) {
    buffer.syncTimerId = window.setTimeout(() => {
      syncStreamBufferToState(runId, store);
    }, STREAM_SYNC_INTERVAL);
  }
}

/// 清除流式缓冲区（run 结束时调用）
function clearStreamBuffer(runId: string): void {
  const buffer = streamBuffers.get(runId);
  if (buffer) {
    if (buffer.syncTimerId !== null) {
      clearTimeout(buffer.syncTimerId);
    }
    streamBuffers.delete(runId);
  }
}

/// 单个 Run 的状态
export interface RunState {
  /// Run ID
  runId: string;
  /// Agent ID
  agentId: string;
  /// Agent name (for display)
  agentName: string;
  /// Agent avatar (emoji or character)
  agentAvatar?: string;
  /// Status: running, completed, failed
  status: 'running' | 'completed' | 'failed';
  /// 消息列表
  messages: ChatMessage[];
  /// 开始时间
  startedAt: number;
  /// 完成时间
  completedAt?: number;
  /// 用户输入 (prompt)
  userPrompt?: string;
  /// 输入 token 数
  inputTokens?: number;
  /// 输出 token 数
  outputTokens?: number;
}

/// Agent 队列状态
export interface AgentQueueState {
  /// 队列项列表
  items: QueueItem[];
  /// 最后更新时间
  updatedAt: number;
}

/// Task 的状态（包含多个 run 和 activities）
export interface TaskRunsState {
  /// Run ID -> RunState
  runs: Record<string, RunState>;
  /// 所有 run ID 列表（按时间倒序）
  runIds: string[];
  /// 当前正在运行的 run IDs
  runningRunIds: string[];
  /// 是否已加载历史
  historyLoaded: boolean;
  /// 当前选中的 run ID
  selectedRunId?: string;
  /// Activity Feed 列表（按时间倒序）
  activities: ActivityItem[];
  /// 当前选中的 Activity ID
  selectedActivityId?: string;
  /// 等待派工的用户消息（用于生成系统派工消息）
  pendingUserMessage?: { text: string; timestamp: number; mentionedAgents: string[] };
  /// 等待队列中的消息（当有 run 正在执行时，新消息入队）
  pendingQueue: PendingQueueItem[];
  /// Agent 队列状态：agentId -> AgentQueueState
  agentQueues: Record<string, AgentQueueState>;
  /// Run Feed 卡片列表（按时间倒序，最新的在前）
  feedCards: RunFeedCard[];
  /// Run Feed 是否已加载
  feedCardsLoaded: boolean;
  /// History Stats（精确统计，由后端推送）
  historyStats: {
    /// History Summary token 数
    historySummaryTokens: number;
    /// 历史消息 token 数
    historyMessagesTokens: number;
    /// 是否有 Compact Summary
    hasSummary: boolean;
    /// 最近消息数量
    recentMessagesCount: number;
  };
  /// Task 级别累计 token 统计
  totalInputTokens: number;
  totalOutputTokens: number;
  /// 完成的 run 数量（用于触发 token 统计刷新）
  completedRunCount: number;
}

/// 队列中等待发送的消息
export interface PendingQueueItem {
  id: string;
  text: string;
  mentionedAgents: string[];
  timestamp: number;
  focusedFile?: string;
  selection?: { text: string; startLine: number; endLine: number };
}

/// 全局 store
interface TaskChannelStore {
  /// taskId -> TaskRunsState
  taskStates: Record<string, TaskRunsState>;

  /// 获取 task 状态
  getTaskState: (taskId: string) => TaskRunsState;

  /// 添加或更新 run
  upsertRun: (taskId: string, run: Partial<RunState> & { runId: string; agentId: string; agentName: string; agentAvatar?: string }) => void;

  /// 设置 run 状态
  setRunStatus: (taskId: string, runId: string, status: 'running' | 'completed' | 'failed') => void;

  /// 追加消息到 run
  addMessageToRun: (taskId: string, runId: string, message: ChatMessage) => void;

  /// 设置 run 的消息列表
  setRunMessages: (taskId: string, runId: string, messages: ChatMessage[]) => void;

  /// 设置 run 的 token 统计
  setRunTokens: (taskId: string, runId: string, inputTokens: number, outputTokens: number) => void;

  /// 更新 run 的流式消息
  updateStreamMessage: (taskId: string, runId: string, content: string) => void;

  /// 处理 TraceEvent
  handleTraceEvent: (taskId: string, event: TraceEvent, agents: { id: string; name: string; avatar?: string }[]) => void;

  /// 加载历史 runs
  loadHistoryRuns: (taskId: string, runs: {
    id: string;
    status: string;
    events?: TraceEvent[];
    created_at?: string;
    completed_at?: string;
  }[], agents?: { id: string; name: string; avatar?: string }[]) => void;

  /// 设置历史已加载
  setHistoryLoaded: (taskId: string, loaded: boolean) => void;

  /// 设置选中的 run
  setSelectedRun: (taskId: string, runId: string | undefined) => void;

  /// 删除 run
  removeRun: (taskId: string, runId: string) => void;

  /// 清空 task 状态
  clearTaskState: (taskId: string) => void;

  /// 判断是否有正在运行的 run
  isRunning: (taskId: string) => boolean;

  /// 判断特定 agent 是否正在运行
  isAgentRunning: (taskId: string, agentId: string) => boolean;

  /// 获取正在运行的 agent ID 列表
  getRunningAgentIds: (taskId: string) => string[];

  /// 获取活跃 Agent 数量
  getActiveAgentCount: (taskId: string) => number;

  /// 添加 Activity 到 Feed
  addActivity: (taskId: string, activity: ActivityItem) => void;

  /// 设置选中 Activity
  setSelectedActivity: (taskId: string, activityId: string | undefined) => void;

  /// 清空 Activities
  clearActivities: (taskId: string) => void;

  /// 设置等待派工的用户消息
  setPendingUserMessage: (taskId: string, message: { text: string; timestamp: number; mentionedAgents: string[] } | undefined) => void;

  /// 入队等待发送的消息
  enqueueMessage: (taskId: string, item: PendingQueueItem) => void;

  /// 出队并返回第一条消息
  dequeueMessage: (taskId: string) => PendingQueueItem | undefined;

  /// 获取队列长度
  getQueueLength: (taskId: string) => number;

  /// 清空队列
  clearQueue: (taskId: string) => void;

  // ========== 后端队列相关 ==========

  /// 更新 Agent 队列状态
  updateAgentQueue: (taskId: string, agentId: string, items: QueueItem[]) => void;

  /// 添加队列项
  addQueueItem: (taskId: string, item: QueueItem) => void;

  /// 移除队列项
  removeQueueItem: (taskId: string, queueId: string) => void;

  /// 获取 Agent 队列长度
  getAgentQueueLength: (taskId: string, agentId: string) => number;

  /// 清空 Agent 队列
  clearAgentQueue: (taskId: string, agentId?: string) => void;

  // ========== Run Feed 相关 ==========

  /// 更新单个 RunFeedCard
  updateFeedCard: (taskId: string, runId: string, updates: Partial<RunFeedCard>) => void;

  /// 添加新的 RunFeedCard
  addFeedCard: (taskId: string, card: RunFeedCard) => void;

  /// 设置 Run Feed 列表
  setFeedCards: (taskId: string, cards: RunFeedCard[]) => void;

  /// 设置 Run Feed 已加载
  setFeedCardsLoaded: (taskId: string, loaded: boolean) => void;

  /// 从 TraceEvent 更新 FeedCard
  handleFeedCardEvent: (taskId: string, event: TraceEvent, agents: { id: string; name: string; avatar?: string }[]) => void;

  /// 加载历史 FeedCards
  loadHistoryFeedCards: (taskId: string, runs: {
    id: string;
    status: string;
    events?: TraceEvent[];
    created_at?: string;
    completed_at?: string;
  }[], agents: { id: string; name: string; avatar?: string }[]) => void;

  /// 移除 FeedCard
  removeFeedCard: (taskId: string, runId: string) => void;

  // ========== History Stats 相关 ==========

  /// 更新 History Stats（由后端推送触发）
  updateHistoryStats: (taskId: string, stats: {
    historySummaryTokens: number;
    historyMessagesTokens: number;
    hasSummary: boolean;
    recentMessagesCount: number;
  }) => void;

  /// 设置 Task 级别 token 统计（从 API 初始化）
  setTaskTokens: (taskId: string, inputTokens: number, outputTokens: number) => void;

  /// 累加 Task 级别 token 统计（run 完成时调用）
  addTaskTokens: (taskId: string, inputTokens: number, outputTokens: number) => void;
}

/// 默认 task 状态
const DEFAULT_TASK_STATE: TaskRunsState = {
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
  historyStats: {
    historySummaryTokens: 0,
    historyMessagesTokens: 0,
    hasSummary: false,
    recentMessagesCount: 0,
  },
  totalInputTokens: 0,
  totalOutputTokens: 0,
  completedRunCount: 0,
};

export const useTaskChannelStore = create<TaskChannelStore>((set, get) => ({
  taskStates: {},

  getTaskState: (taskId: string): TaskRunsState => {
    return get().taskStates[taskId] || DEFAULT_TASK_STATE;
  },

  upsertRun: (taskId, run) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || { ...DEFAULT_TASK_STATE };
      const existingRun = taskState.runs[run.runId];
      const now = Date.now();

      const newRun: RunState = {
        runId: run.runId,
        agentId: run.agentId,
        agentName: run.agentName,
        agentAvatar: run.agentAvatar,
        status: run.status || 'running',
        messages: run.messages || existingRun?.messages || [],
        startedAt: run.startedAt || existingRun?.startedAt || now,
        completedAt: run.completedAt || existingRun?.completedAt,
        userPrompt: run.userPrompt || existingRun?.userPrompt,
      };

      const newRuns = { ...taskState.runs, [run.runId]: newRun };
      let newRunIds = taskState.runIds;

      // 如果是新 run，添加到列表头部
      if (!existingRun) {
        newRunIds = [run.runId, ...taskState.runIds];
      }

      // 更新 runningRunIds
      let newRunningRunIds = taskState.runningRunIds;
      if (newRun.status === 'running' && !newRunningRunIds.includes(run.runId)) {
        newRunningRunIds = [...newRunningRunIds, run.runId];
      } else if (newRun.status !== 'running') {
        newRunningRunIds = newRunningRunIds.filter(id => id !== run.runId);
      }

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            runs: newRuns,
            runIds: newRunIds,
            runningRunIds: newRunningRunIds,
          },
        },
      };
    });
  },

  setRunStatus: (taskId, runId, status) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState || !taskState.runs[runId]) return state;

      const run = taskState.runs[runId];
      const newRun: RunState = {
        ...run,
        status,
        completedAt: status !== 'running' ? Date.now() : run.completedAt,
      };

      const newRunningRunIds = status === 'running'
        ? [...taskState.runningRunIds, runId]
        : taskState.runningRunIds.filter(id => id !== runId);

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            runs: { ...taskState.runs, [runId]: newRun },
            runningRunIds: newRunningRunIds,
          },
        },
      };
    });
  },

  addMessageToRun: (taskId, runId, message) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState || !taskState.runs[runId]) return state;

      const run = taskState.runs[runId];
      const newRun: RunState = {
        ...run,
        messages: [...run.messages, message],
      };

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            runs: { ...taskState.runs, [runId]: newRun },
          },
        },
      };
    });
  },

  setRunMessages: (taskId, runId, messages) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState || !taskState.runs[runId]) return state;

      const run = taskState.runs[runId];
      const newRun: RunState = {
        ...run,
        messages,
      };

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            runs: { ...taskState.runs, [runId]: newRun },
          },
        },
      };
    });
  },

  setRunTokens: (taskId, runId, inputTokens, outputTokens) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState || !taskState.runs[runId]) return state;

      const run = taskState.runs[runId];
      const newRun: RunState = {
        ...run,
        inputTokens,
        outputTokens,
      };

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            runs: { ...taskState.runs, [runId]: newRun },
          },
        },
      };
    });
  },

  updateStreamMessage: (taskId, runId, content) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState || !taskState.runs[runId]) return state;

      const run = taskState.runs[runId];
      const placeholderId = `stream-${runId}`;
      const placeholderIdx = run.messages.findIndex(m => m.id === placeholderId);

      // 占位符内容列表（用于判断是否需要替换）
      const placeholderTexts = ['...', '正在处理...', '正在思考...'];

      let newMessages: ChatMessage[];
      if (placeholderIdx >= 0) {
        // 更新现有 placeholder
        newMessages = [...run.messages];
        const currentContent = newMessages[placeholderIdx].content || '';

        // 如果当前内容是占位符文本，替换它；否则追加
        const newContent = placeholderTexts.includes(currentContent)
          ? content  // 替换占位符
          : currentContent + content;  // 追加到现有内容

        newMessages[placeholderIdx] = {
          ...newMessages[placeholderIdx],
          content: newContent,
        };
      } else {
        // 创建新 placeholder (使用 run 的 agent 信息)
        newMessages = [
          ...run.messages,
          {
            id: placeholderId,
            role: 'assistant',
            content,
            timestamp: Date.now(),
            runId,
            agentId: run.agentId,
            agentName: run.agentName,
            agentAvatar: run.agentAvatar,
          },
        ];
      }

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            runs: { ...taskState.runs, [runId]: { ...run, messages: newMessages } },
          },
        },
      };
    });
  },

  handleTraceEvent: (taskId, event, agents) => {
    const runId = event.run_id;
    const agentId = event.agent_id || '';
    const agent = agents.find(a => a.id === agentId);
    const agentName = agent?.name || agentId;
    const agentAvatar = agent?.avatar;

    // First: convert TraceEvent to ActivityItem
    const activity = traceEventToActivity(event, agents);
    if (activity) {
      get().addActivity(taskId, activity);
    }

    switch (event.event_type) {
      case 'run_started': {
        // 收到 run_started 时，从队列中移除该 agent 的第一个队列项
        // 因为后端会自动启动下一个 run，前端只需更新队列状态
        const agentQueue = get().taskStates[taskId]?.agentQueues[agentId];
        if (agentQueue && agentQueue.items.length > 0) {
          // 移除第一个队列项（FIFO）
          get().removeQueueItem(taskId, agentQueue.items[0].queue_id);
          console.log('[run_started] Removed first queue item for agent:', agentId);
        }

        // Check if run already exists (created by SharedInputBox when sending)
        const existingRun = get().taskStates[taskId]?.runs[runId];
        if (existingRun && existingRun.messages.length > 0) {
          // Run already has messages (user message + placeholder), don't overwrite
          // Just update status if needed
          if (existingRun.status !== 'running') {
            get().setRunStatus(taskId, runId, 'running');
          }
        } else {
          // No existing run or no messages - create with placeholder
          get().upsertRun(taskId, {
            runId,
            agentId,
            agentName,
            agentAvatar,
            status: 'running',
            startedAt: event.timestamp,
            messages: [{
              id: `stream-${runId}`,
              role: 'assistant',
              content: '...',
              timestamp: event.timestamp,
              runId,
              agentId,
              agentName,
              agentAvatar,
            }],
          });
        }
        break;
      }

      case 'run_completed': {
        // Sync any remaining streaming content before completing
        const buffer = streamBuffers.get(runId);
        if (buffer && buffer.content.length > 0) {
          syncStreamBufferToState(runId, get());
        }
        clearStreamBuffer(runId);

        // Extract token usage
        const tokenUsage = event.head?.token_usage;
        if (tokenUsage) {
          get().setRunTokens(taskId, runId, tokenUsage.input, tokenUsage.output);
          // 累加 task 级别 token 统计
          get().addTaskTokens(taskId, tokenUsage.input, tokenUsage.output);
        }
        get().setRunStatus(taskId, runId, 'completed');
        break;
      }

      case 'run_failed': {
        // Sync any remaining streaming content before failing
        const buffer = streamBuffers.get(runId);
        if (buffer && buffer.content.length > 0) {
          syncStreamBufferToState(runId, get());
        }
        clearStreamBuffer(runId);

        // Extract token usage (may have partial usage before failure)
        const tokenUsage = event.head?.token_usage;
        if (tokenUsage) {
          get().setRunTokens(taskId, runId, tokenUsage.input, tokenUsage.output);
        }
        get().setRunStatus(taskId, runId, 'failed');
        break;
      }

      case 'model_call_started': {
        // Extract user input and add user message
        // Only add once per run (check if user message already exists)
        // Placeholder sorts last, so just append - sorting handles position
        const inputs = event.tail?.inputs;
        if (inputs && Array.isArray(inputs)) {
          const run = get().taskStates[taskId]?.runs[runId];
          if (run) {
            // Check if user message already exists for this run
            const hasUserMessage = run.messages.some(m => m.role === 'user');
            if (!hasUserMessage) {
              // Try user_input first
              const userInput = inputs.find((inp) => inp.data_type === 'user_input' && inp.content);
              // Then try agent_request (from another agent)
              const agentRequest = inputs.find((inp) => inp.data_type === 'agent_request' && inp.content);
              // Then try agent_result (return from child agent)
              const agentResult = inputs.find((inp) => inp.data_type === 'agent_result' && inp.content);

              if (userInput?.content) {
                const userMsg: ChatMessage = {
                  id: `user-${runId}`,
                  role: 'user',
                  content: userInput.content,
                  timestamp: event.timestamp,
                  runId,
                };
                get().setRunMessages(taskId, runId, [...run.messages, userMsg]);
              } else if (agentRequest?.content) {
                // Message from another agent (delegate call)
                const sourceAgentId = agentRequest.data_id || '';
                const sourceAgent = agents.find(a => a.id === sourceAgentId || a.name === sourceAgentId);
                const userMsg: ChatMessage = {
                  id: `user-${runId}`,
                  role: 'user',
                  content: agentRequest.content,
                  timestamp: event.timestamp,
                  runId,
                  sourceAgentId,
                  sourceAgentName: sourceAgent?.name || sourceAgentId,
                  sourceAgentAvatar: sourceAgent?.avatar,
                };
                get().setRunMessages(taskId, runId, [...run.messages, userMsg]);
              } else if (agentResult?.content) {
                // Return from child agent
                const sourceAgentId = agentResult.data_id || '';
                const sourceAgent = agents.find(a => a.id === sourceAgentId || a.name === sourceAgentId);
                const userMsg: ChatMessage = {
                  id: `user-${runId}`,
                  role: 'user',
                  content: agentResult.content,
                  timestamp: event.timestamp,
                  runId,
                  sourceAgentId,
                  sourceAgentName: sourceAgent?.name || sourceAgentId,
                  sourceAgentAvatar: sourceAgent?.avatar,
                };
                get().setRunMessages(taskId, runId, [...run.messages, userMsg]);
              }
            }
          }
        }
        break;
      }

      // Use streaming buffer for model_call_chunk (high-frequency events)
      case 'model_call_chunk': {
        if (event.content) {
          handleStreamChunk(taskId, runId, event.content, get());
        }
        break;
      }

      // tool_call_chunk - also high-frequency, use debounced update
      case 'tool_call_chunk': {
        // 直接更新缓冲区，不立即触发状态更新
        const buffer = streamBuffers.get(runId);
        if (buffer) {
          // 标记有工具调用进度更新待处理
          buffer.hasToolProgress = true;
          buffer.lastToolEvent = event;
        }
        break;
      }

      // Use handleRealtimeTraceEvent for other tool events (lower frequency)
      case 'tool_call_started':
      case 'tool_call_completed':
      case 'tool_call_failed': {
        const run = get().taskStates[taskId]?.runs[runId];
        if (run) {
          const updatedMessages = handleRealtimeTraceEvent(
            run.messages,
            event,
            runId,
            run.agentId ? { id: run.agentId, name: run.agentName, avatar: run.agentAvatar } : undefined
          );
          if (updatedMessages !== run.messages) {
            get().setRunMessages(taskId, runId, updatedMessages);
          }
        }
        break;
      }

      // model_call_completed - sync remaining buffered content
      case 'model_call_completed': {
        // Sync any remaining streaming content
        const buffer = streamBuffers.get(runId);
        if (buffer && buffer.content.length > 0) {
          syncStreamBufferToState(runId, get());
        }
        break;
      }

      case 'run_queued': {
        // 添加到队列
        const queueItem: QueueItem = {
          queue_id: event.run_id, // run_id 存储的是 queue_id
          task_id: event.task_id || taskId,
          agent_id: agentId,
          enqueued_at: event.timestamp,
          prompt_summary: event.content || '',
          call_from: undefined,
          depth: 0,
        };
        get().addQueueItem(taskId, queueItem);
        break;
      }
    }

    // Also update feed cards
    get().handleFeedCardEvent(taskId, event, agents);
  },

  loadHistoryRuns: (taskId, runs, agents) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || { ...DEFAULT_TASK_STATE };

      // Skip if already loaded
      if (taskState.historyLoaded) {
        return state;
      }

      const newRuns: Record<string, RunState> = { ...taskState.runs };
      const newRunIds: string[] = [];
      const newActivities: ActivityItem[] = [];
      const agentsList = agents || [];

      // Helper: extract user input from run events
      const getUserInput = (events: TraceEvent[]): { content: string; timestamp: number; sourceAgentId?: string; sourceAgentName?: string } | null => {
        const modelCallStarted = events.find(e => e.event_type === 'model_call_started');
        if (modelCallStarted?.tail?.inputs) {
          // Try user_input first
          const userInput = modelCallStarted.tail.inputs.find(
            (inp: { data_type?: string; content?: string }) => inp.data_type === 'user_input' && inp.content
          );
          if (userInput?.content) {
            return { content: userInput.content, timestamp: modelCallStarted.timestamp };
          }
          // Then try agent_request (from another agent)
          const agentRequest = modelCallStarted.tail.inputs.find(
            (inp: { data_type?: string; content?: string; data_id?: string }) => inp.data_type === 'agent_request' && inp.content
          );
          if (agentRequest?.content) {
            const sourceAgentId = (agentRequest as any).data_id || '';
            const sourceAgent = agentsList.find(a => a.id === sourceAgentId || a.name === sourceAgentId);
            return {
              content: agentRequest.content,
              timestamp: modelCallStarted.timestamp,
              sourceAgentId,
              sourceAgentName: sourceAgent?.name || sourceAgentId,
            };
          }
          // Then try agent_result (return from child agent)
          const agentResult = modelCallStarted.tail.inputs.find(
            (inp: { data_type?: string; content?: string; data_id?: string }) => inp.data_type === 'agent_result' && inp.content
          );
          if (agentResult?.content) {
            const sourceAgentId = (agentResult as any).data_id || '';
            const sourceAgent = agentsList.find(a => a.id === sourceAgentId || a.name === sourceAgentId);
            return {
              content: agentResult.content,
              timestamp: modelCallStarted.timestamp,
              sourceAgentId,
              sourceAgentName: sourceAgent?.name || sourceAgentId,
            };
          }
        }
        return null;
      };

      // Group runs by user input content (same message = same batch)
      const batches: Map<string, typeof runs> = new Map();
      const runUserInputs: Map<string, { content: string; timestamp: number; sourceAgentId?: string; sourceAgentName?: string } | null> = new Map();

      for (const runDetail of runs) {
        const events = (runDetail.events || []) as TraceEvent[];
        const userInput = getUserInput(events);
        runUserInputs.set(runDetail.id, userInput);

        const key = userInput?.content || `no-input-${runDetail.id}`;
        if (!batches.has(key)) {
          batches.set(key, []);
        }
        batches.get(key)!.push(runDetail);
      }

      // Process each batch
      for (const [, batchRuns] of batches) {
        // Sort by creation time
        batchRuns.sort((a, b) =>
          new Date(a.created_at || 0).getTime() - new Date(b.created_at || 0).getTime()
        );

        const firstRun = batchRuns[0];
        const firstEvents = (firstRun.events || []) as TraceEvent[];
        const userInput = runUserInputs.get(firstRun.id);

        // 1. Create ONE user message for the batch
        if (userInput) {
          const userActivity: ActivityItem = {
            id: `user-${firstRun.id}`,
            type: 'user_message',
            timestamp: userInput.timestamp,
            actor: userInput.sourceAgentName || '用户',
            text: userInput.content,
            relatedRunId: firstRun.id,
          };
          newActivities.push(userActivity);
        }

        // 2. Create ONE system dispatch for the batch (all agents)
        const dispatchedAgents: string[] = [];
        for (const runDetail of batchRuns) {
          const events = (runDetail.events || []) as TraceEvent[];
          if (events.length > 0) {
            const agentId = events[0].agent_id || '';
            const agent = agentsList.find(a => a.id === agentId);
            const agentName = agent?.name || agentId;
            if (!dispatchedAgents.includes(agentName)) {
              dispatchedAgents.push(agentName);
            }
          }
        }

        if (dispatchedAgents.length > 0) {
          const runStarted = firstEvents.find(e => e.event_type === 'run_started');
          const dispatchActivity: ActivityItem = {
            id: `dispatch-${firstRun.id}`,
            type: 'system_dispatch',
            subType: 'dispatched',
            timestamp: runStarted?.timestamp || Date.now(),
            actor: '系统',
            text: dispatchedAgents.length > 1
              ? `已派发给 ${dispatchedAgents.length} 个 agent: ${dispatchedAgents.join('、')}`
              : `已派发给 ${dispatchedAgents[0]}`,
            relatedRunId: firstRun.id,
          };
          newActivities.push(dispatchActivity);
        }

        // 3. Process each run in the batch (agent results, tool calls, etc.)
        for (const runDetail of batchRuns) {
          // Skip if this run is already loaded
          if (newRuns[runDetail.id]) {
            continue;
          }

          const events = (runDetail.events || []) as TraceEvent[];

          // Find agent info first
          let agentId = '';
          let agentName = '';
          let agentAvatar: string | undefined;
          if (events.length > 0) {
            agentId = events[0].agent_id || '';
            const agent = agentsList.find(a => a.id === agentId);
            agentName = agent?.name || agentId;
            agentAvatar = agent?.avatar;
          }

          // Parse messages with agent info
          const messages = parseTraceEventsToMessages(
            events,
            runDetail.id,
            agentsList.map(a => ({ id: a.id, name: a.name, avatar: a.avatar }))
          );

          // Convert events to activities (skip user_input and run_started - already handled)
          for (const event of events) {
            const activity = traceEventToActivity(event, agentsList);
            if (activity) {
              newActivities.push(activity);
            }
          }

          newRuns[runDetail.id] = {
            runId: runDetail.id,
            agentId,
            agentName,
            agentAvatar,
            status: runDetail.status as 'running' | 'completed' | 'failed',
            messages,
            startedAt: runDetail.created_at ? new Date(runDetail.created_at).getTime() : Date.now(),
            completedAt: runDetail.completed_at ? new Date(runDetail.completed_at).getTime() : undefined,
          };
          newRunIds.push(runDetail.id);
        }
      }

      // Sort activities by timestamp
      newActivities.sort((a, b) => a.timestamp - b.timestamp);

      // Reverse runIds to get newest first
      newRunIds.reverse();

      // Find running runs
      const runningRunIds = newRunIds.filter(id => newRuns[id].status === 'running');

      // Build feed cards from history
      const agentList = agentsList.map(a => ({ id: a.id, name: a.name, avatar: a.avatar }));
      const feedCards = buildFeedCardsFromHistory(runs, agentList);

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            runs: newRuns,
            runIds: newRunIds,
            runningRunIds,
            activities: newActivities,
            feedCards,
            feedCardsLoaded: true,
            historyLoaded: true,
          },
        },
      };
    });
  },

  setHistoryLoaded: (taskId, loaded) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) return state;

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: { ...taskState, historyLoaded: loaded },
        },
      };
    });
  },

  setSelectedRun: (taskId, runId) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) return state;

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: { ...taskState, selectedRunId: runId },
        },
      };
    });
  },

  removeRun: (taskId, runId) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState || !taskState.runs[runId]) return state;

      const newRuns = { ...taskState.runs };
      delete newRuns[runId];

      const newRunIds = taskState.runIds.filter(id => id !== runId);
      const newRunningRunIds = taskState.runningRunIds.filter(id => id !== runId);

      // If the removed run was selected, select another run
      let newSelectedRunId = taskState.selectedRunId;
      if (taskState.selectedRunId === runId) {
        newSelectedRunId = newRunIds[0];
      }

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            runs: newRuns,
            runIds: newRunIds,
            runningRunIds: newRunningRunIds,
            selectedRunId: newSelectedRunId,
          },
        },
      };
    });
  },

  clearTaskState: (taskId) => {
    set((state) => {
      const newTaskStates = { ...state.taskStates };
      delete newTaskStates[taskId];
      return { taskStates: newTaskStates };
    });
  },

  isRunning: (taskId) => {
    const taskState = get().taskStates[taskId];
    return taskState?.runningRunIds.length > 0;
  },

  isAgentRunning: (taskId, agentId) => {
    const taskState = get().taskStates[taskId];
    if (!taskState) return false;
    return taskState.runningRunIds.some(runId => taskState.runs[runId]?.agentId === agentId);
  },

  getRunningAgentIds: (taskId) => {
    const taskState = get().taskStates[taskId];
    if (!taskState) return [];
    const agentIds = new Set<string>();
    for (const runId of taskState.runningRunIds) {
      const run = taskState.runs[runId];
      if (run?.agentId) {
        agentIds.add(run.agentId);
      }
    }
    return Array.from(agentIds);
  },

  getActiveAgentCount: (taskId) => {
    const taskState = get().taskStates[taskId];
    if (!taskState) return 0;
    // Count unique agent IDs from running runs
    const agentIds = new Set(taskState.runningRunIds.map(id => taskState.runs[id]?.agentId));
    return agentIds.size;
  },

  addActivity: (taskId, activity) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || { ...DEFAULT_TASK_STATE };
      // Check for duplicate
      if (taskState.activities.some(a => a.id === activity.id)) {
        return state;
      }
      // Append to the end (oldest first, like chat history)
      const newActivities = [...taskState.activities, activity];
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            activities: newActivities,
          },
        },
      };
    });
  },

  setSelectedActivity: (taskId, activityId) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) return state;

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            selectedActivityId: activityId,
            // Also update selectedRunId if activity has a runId
            selectedRunId: activityId
              ? taskState.activities.find(a => a.id === activityId)?.relatedRunId
              : taskState.selectedRunId,
          },
        },
      };
    });
  },

  clearActivities: (taskId) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) return state;

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            activities: [],
            selectedActivityId: undefined,
          },
        },
      };
    });
  },

  setPendingUserMessage: (taskId, message) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || { ...DEFAULT_TASK_STATE };
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            pendingUserMessage: message,
          },
        },
      };
    });
  },

  enqueueMessage: (taskId, item) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || { ...DEFAULT_TASK_STATE };
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            pendingQueue: [...taskState.pendingQueue, item],
          },
        },
      };
    });
  },

  dequeueMessage: (taskId) => {
    const taskState = get().taskStates[taskId];
    if (!taskState || taskState.pendingQueue.length === 0) return undefined;

    const [first, ...rest] = taskState.pendingQueue;
    set((state) => ({
      taskStates: {
        ...state.taskStates,
        [taskId]: {
          ...state.taskStates[taskId],
          pendingQueue: rest,
        },
      },
    }));
    return first;
  },

  getQueueLength: (taskId) => {
    const taskState = get().taskStates[taskId];
    return taskState?.pendingQueue.length || 0;
  },

  clearQueue: (taskId) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) return state;
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            pendingQueue: [],
          },
        },
      };
    });
  },

  // ========== 后端队列相关 ==========

  updateAgentQueue: (taskId, agentId, items) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || DEFAULT_TASK_STATE;
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            agentQueues: {
              ...taskState.agentQueues,
              [agentId]: {
                items,
                updatedAt: Date.now(),
              },
            },
          },
        },
      };
    });
  },

  addQueueItem: (taskId, item) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || DEFAULT_TASK_STATE;
      const existingQueue = taskState.agentQueues[item.agent_id] || { items: [], updatedAt: 0 };
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            agentQueues: {
              ...taskState.agentQueues,
              [item.agent_id]: {
                items: [...existingQueue.items, item],
                updatedAt: Date.now(),
              },
            },
          },
        },
      };
    });
  },

  removeQueueItem: (taskId, queueId) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) return state;

      const newAgentQueues: Record<string, AgentQueueState> = {};
      for (const [agentId, queue] of Object.entries(taskState.agentQueues)) {
        const filteredItems = queue.items.filter((item) => item.queue_id !== queueId);
        if (filteredItems.length > 0) {
          newAgentQueues[agentId] = {
            items: filteredItems,
            updatedAt: Date.now(),
          };
        }
      }

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            agentQueues: newAgentQueues,
          },
        },
      };
    });
  },

  getAgentQueueLength: (taskId, agentId) => {
    const taskState = get().taskStates[taskId];
    if (!taskState) return 0;
    return taskState.agentQueues[agentId]?.items.length || 0;
  },

  clearAgentQueue: (taskId, agentId) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) return state;

      if (agentId) {
        // 清空特定 agent 的队列
        const { [agentId]: _, ...restQueues } = taskState.agentQueues;
        return {
          taskStates: {
            ...state.taskStates,
            [taskId]: {
              ...taskState,
              agentQueues: restQueues,
            },
          },
        };
      } else {
        // 清空所有 agent 的队列
        return {
          taskStates: {
            ...state.taskStates,
            [taskId]: {
              ...taskState,
              agentQueues: {},
            },
          },
        };
      }
    });
  },

  // ========== Run Feed 相关 ==========

  updateFeedCard: (taskId, runId, updates) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) return state;

      const cardIndex = taskState.feedCards.findIndex(c => c.runId === runId);
      if (cardIndex < 0) return state;

      const updatedCards = [...taskState.feedCards];
      updatedCards[cardIndex] = { ...updatedCards[cardIndex], ...updates };

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: { ...taskState, feedCards: updatedCards },
        },
      };
    });
  },

  addFeedCard: (taskId, card) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || DEFAULT_TASK_STATE;

      // Check for duplicate
      if (taskState.feedCards.some(c => c.runId === card.runId)) {
        return state;
      }

      // Insert at the beginning (newest first)
      const newCards = [card, ...taskState.feedCards];

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: { ...taskState, feedCards: newCards },
        },
      };
    });
  },

  setFeedCards: (taskId, cards) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || DEFAULT_TASK_STATE;
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: { ...taskState, feedCards: cards },
        },
      };
    });
  },

  setFeedCardsLoaded: (taskId, loaded) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) return state;
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: { ...taskState, feedCardsLoaded: loaded },
        },
      };
    });
  },

  removeFeedCard: (taskId, runId) => {
    console.log('[taskChannelStore] removeFeedCard called:', { taskId, runId });
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) {
        console.log('[taskChannelStore] taskState not found for taskId:', taskId);
        return state;
      }

      console.log('[taskChannelStore] Current feedCards count:', taskState.feedCards.length);
      const newCards = taskState.feedCards.filter(c => c.runId !== runId);
      console.log('[taskChannelStore] New feedCards count:', newCards.length);
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: { ...taskState, feedCards: newCards },
        },
      };
    });
  },

  handleFeedCardEvent: (taskId, event, agents) => {
    const runId = event.run_id;
    const agentMap = new Map(agents.map(a => [a.id, a]));

    switch (event.event_type) {
      case 'run_started': {
        // Create new feed card
        const agentId = event.agent_id || '';
        const agent = agentMap.get(agentId);
        const card: RunFeedCard = {
          runId,
          agentId,
          agentName: agent?.name || agentId,
          agentAvatar: agent?.avatar,
          status: 'running',
          triggerType: 'user_input',
          triggerContent: '',
          currentStep: 0,
          startedAt: event.timestamp,
        };
        get().addFeedCard(taskId, card);
        break;
      }

      case 'model_call_started':
      case 'tool_call_started':
      case 'tool_call_completed':
      case 'tool_call_failed':
      case 'model_call_completed':
      case 'run_completed':
      case 'run_failed': {
        // Update existing card
        const taskState = get().taskStates[taskId];
        const existingCard = taskState?.feedCards.find(c => c.runId === runId);
        if (existingCard) {
          const updatedCard = updateFeedCardFromEvent(existingCard, event, agentMap);
          get().updateFeedCard(taskId, runId, updatedCard);
        }
        break;
      }
    }
  },

  loadHistoryFeedCards: (taskId, runs, agents) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || DEFAULT_TASK_STATE;

      // Skip if already loaded
      if (taskState.feedCardsLoaded) {
        return state;
      }

      const agentList = agents.map(a => ({ id: a.id, name: a.name, avatar: a.avatar }));
      const cards = buildFeedCardsFromHistory(runs, agentList);

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            feedCards: cards,
            feedCardsLoaded: true,
          },
        },
      };
    });
  },

  // ========== History Stats 相关 ==========

  updateHistoryStats: (taskId, stats) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || DEFAULT_TASK_STATE;
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            historyStats: stats,
          },
        },
      };
    });
  },

  setTaskTokens: (taskId, inputTokens, outputTokens) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || DEFAULT_TASK_STATE;
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            totalInputTokens: inputTokens,
            totalOutputTokens: outputTokens,
          },
        },
      };
    });
  },

  addTaskTokens: (taskId, inputTokens, outputTokens) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) return state;
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            totalInputTokens: taskState.totalInputTokens + inputTokens,
            totalOutputTokens: taskState.totalOutputTokens + outputTokens,
            completedRunCount: taskState.completedRunCount + 1,
          },
        },
      };
    });
  },
}));

/// Helper to create a user message (legacy, for backward compatibility)
export function createUserMessage(content: string) {
  return {
    id: `user-${Date.now()}`,
    role: 'user',
    content,
    timestamp: Date.now(),
  };
}