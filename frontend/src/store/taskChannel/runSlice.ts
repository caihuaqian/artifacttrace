//! Run state slice - manages individual run states and messages

import type { StateCreator } from 'zustand';
import type { ChatMessage } from '../../components/MessageBubble';
import type { TraceEvent, QueueItem } from '../../services/api';
import type { TaskChannelStore, RunState, TaskRunsState } from './types';
import { DEFAULT_TASK_STATE } from './types';
import {
  syncStreamBufferToState,
  handleStreamChunk,
  clearStreamBuffer,
  createOrGetStreamBuffer,
  setToolProgressPending,
  getStreamBuffer,
} from './streamBuffer';
import { handleRealtimeTraceEvent } from '../../utils/traceEventParser';
import { traceEventToActivity } from '../../utils/activity';

//! Run slice actions
export interface RunSlice {
  getTaskState: (taskId: string) => TaskRunsState;
  upsertRun: (taskId: string, run: Partial<RunState> & { runId: string; agentId: string; agentName: string; agentAvatar?: string }) => void;
  setRunStatus: (taskId: string, runId: string, status: 'running' | 'completed' | 'failed') => void;
  addMessageToRun: (taskId: string, runId: string, message: ChatMessage) => void;
  setRunMessages: (taskId: string, runId: string, messages: ChatMessage[]) => void;
  setRunTokens: (taskId: string, runId: string, inputTokens: number, outputTokens: number) => void;
  updateStreamMessage: (taskId: string, runId: string, content: string) => void;
  handleTraceEvent: (taskId: string, event: TraceEvent, agents: { id: string; name: string; avatar?: string }[]) => void;
}

//! Create run slice
export const createRunSlice: StateCreator<TaskChannelStore, [], [], RunSlice> = (set, get) => ({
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
        const agentQueue = get().taskStates[taskId]?.agentQueues[agentId];
        if (agentQueue && agentQueue.items.length > 0) {
          get().removeQueueItem(taskId, agentQueue.items[0].queue_id);
          console.log('[run_started] Removed first queue item for agent:', agentId);
        }

        // Check if run already exists (created by SharedInputBox when sending)
        const existingRun = get().taskStates[taskId]?.runs[runId];
        if (existingRun && existingRun.messages.length > 0) {
          // Run already has messages, just update status if needed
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
        const buffer = getStreamBuffer(runId);
        if (buffer && (buffer.content.length > 0 || buffer.hasToolProgress)) {
          syncStreamBufferToState(runId, get());
        }
        clearStreamBuffer(runId);

        // Extract token usage
        const tokenUsage = event.head?.token_usage;
        if (tokenUsage) {
          get().setRunTokens(taskId, runId, tokenUsage.input, tokenUsage.output);
          get().addTaskTokens(taskId, tokenUsage.input, tokenUsage.output);
        }
        get().setRunStatus(taskId, runId, 'completed');
        break;
      }

      case 'run_failed': {
        // Sync any remaining streaming content before failing
        const buffer = getStreamBuffer(runId);
        if (buffer && (buffer.content.length > 0 || buffer.hasToolProgress)) {
          syncStreamBufferToState(runId, get());
        }
        clearStreamBuffer(runId);

        const tokenUsage = event.head?.token_usage;
        if (tokenUsage) {
          get().setRunTokens(taskId, runId, tokenUsage.input, tokenUsage.output);
        }
        get().setRunStatus(taskId, runId, 'failed');
        break;
      }

      case 'model_call_started': {
        const inputs = event.tail?.inputs;
        if (inputs && Array.isArray(inputs)) {
          const run = get().taskStates[taskId]?.runs[runId];
          if (run) {
            const hasUserMessage = run.messages.some(m => m.role === 'user');
            if (!hasUserMessage) {
              const userInput = inputs.find((inp) => inp.data_type === 'user_input' && inp.content);
              const agentRequest = inputs.find((inp) => inp.data_type === 'agent_request' && inp.content);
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

      case 'model_call_chunk': {
        if (event.content) {
          handleStreamChunk(taskId, runId, event.content, get());
        }
        break;
      }

      case 'tool_call_chunk': {
        const run = get().taskStates[taskId]?.runs[runId];
        if (!run) {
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
              isStreaming: true,
            }],
          });
          console.log('[tool_call_chunk] Created run with placeholder (before run_started)');
        }

        const buffer = createOrGetStreamBuffer(taskId, runId, get());
        setToolProgressPending(buffer, event, runId, get());
        break;
      }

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

      case 'model_call_completed': {
        const buffer = getStreamBuffer(runId);
        if (buffer && buffer.content.length > 0) {
          syncStreamBufferToState(runId, get());
        }
        break;
      }

      case 'run_queued': {
        const queueItem: QueueItem = {
          queue_id: event.run_id,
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
});