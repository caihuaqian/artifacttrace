//! Run state slice - manages individual run states and messages

import type { StateCreator } from 'zustand';
import type { ChatMessage } from '../../components/MessageBubble';
import type { TraceEvent, QueueItem } from '../../services/api';
import type { TaskChannelStore, RunState, TaskRunsState, ToolOutputBuffer } from './types';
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
  setRunStatus: (taskId: string, runId: string, status: 'running' | 'completed' | 'failed' | 'cancelled') => void;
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
    console.log('[setRunStatus] called:', taskId, runId, status);
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState || !taskState.runs[runId]) {
        console.log('[setRunStatus] taskState or run not found:', taskId, runId);
        return state;
      }

      const run = taskState.runs[runId];
      const newRun: RunState = {
        ...run,
        status,
        completedAt: status !== 'running' ? Date.now() : run.completedAt,
      };

      const newRunningRunIds = status === 'running'
        ? [...taskState.runningRunIds, runId]
        : taskState.runningRunIds.filter(id => id !== runId);

      console.log('[setRunStatus] newRunningRunIds:', newRunningRunIds, 'previous:', taskState.runningRunIds);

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

      //! Insert message by timestamp (maintain sorted order)
      const messages = [...run.messages];
      const insertIndex = messages.findIndex(m => m.timestamp > message.timestamp);
      if (insertIndex === -1) {
        //! All existing messages have earlier timestamp, append at end
        messages.push(message);
      } else {
        //! Insert before the first message with later timestamp
        messages.splice(insertIndex, 0, message);
      }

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
        console.log('[runSlice] run_started event received:', event.run_id, 'agent_id:', event.agent_id);
        // 收到 run_started 时，从队列中移除该 agent 的第一个队列项
        const agentQueue = get().taskStates[taskId]?.agentQueues[agentId];
        if (agentQueue && agentQueue.items.length > 0) {
          get().removeQueueItem(taskId, agentQueue.items[0].queue_id);
          console.log('[run_started] Removed first queue item for agent:', agentId);
        }

        // Check if run already exists (created by SharedInputBox when sending)
        const existingRun = get().taskStates[taskId]?.runs[runId];
        console.log('[run_started] existingRun:', existingRun ? 'exists' : 'not found');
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
          console.log('[run_started] Created run with placeholder');
        }
        console.log('[runSlice] After run_started, runningRunIds:', get().taskStates[taskId]?.runningRunIds);
        break;
      }

      case 'run_completed': {
        console.log('[runSlice] run_completed event received:', event.run_id, 'agent_id:', event.agent_id);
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
        console.log('[runSlice] After setRunStatus, runningRunIds:', get().taskStates[taskId]?.runningRunIds);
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

      case 'run_cancelled': {
        // Sync any remaining streaming content before cancelled
        const buffer = getStreamBuffer(runId);
        if (buffer && (buffer.content.length > 0 || buffer.hasToolProgress)) {
          syncStreamBufferToState(runId, get());
        }
        clearStreamBuffer(runId);

        const tokenUsage = event.head?.token_usage;
        if (tokenUsage) {
          get().setRunTokens(taskId, runId, tokenUsage.input, tokenUsage.output);
        }
        get().setRunStatus(taskId, runId, 'cancelled');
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

              //! Also set userPrompt on run state for ToolOutputStatusBar display
              let extractedPrompt: string | undefined;

              if (userInput?.content) {
                extractedPrompt = userInput.content;
                const userMsg: ChatMessage = {
                  id: `user-${runId}`,
                  role: 'user',
                  content: userInput.content,
                  timestamp: event.timestamp,
                  runId,
                };
                get().setRunMessages(taskId, runId, [...run.messages, userMsg]);
              } else if (agentRequest?.content) {
                extractedPrompt = agentRequest.content;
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
                extractedPrompt = agentResult.content;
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

              //! Update userPrompt on run state if extracted
              if (extractedPrompt && !run.userPrompt) {
                get().upsertRun(taskId, {
                  runId,
                  agentId: run.agentId,
                  agentName: run.agentName,
                  agentAvatar: run.agentAvatar,
                  userPrompt: extractedPrompt,
                });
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

        // tool_call_completed/failed 时清理 tool output buffer
        if (event.event_type === 'tool_call_completed' || event.event_type === 'tool_call_failed') {
          const toolCallId = event.tool_call_id;
          if (toolCallId) {
            get().setToolOutputStatus(taskId, toolCallId, event.event_type === 'tool_call_completed' ? 'completed' : 'failed');
            // 2分钟后清理（在 setTimeout 中处理，这里只标记状态）
          }
        }
        break;
      }

      // tool_output_chunk 已删除 - PTY 输出通过 Terminal WebSocket 专用通道推送
      // tools.list_running API 提供 output_buffer 缓存供 ToolOutputStatusBar 使用

      case 'external_call_output_chunk': {
        // External agent output streaming - update messages for MessageList/MessageBubble display
        if (!event.content) break;

        const run = get().taskStates[taskId]?.runs[runId];
        if (run) {
          const agentInfo = run.agentId ? { id: run.agentId, name: run.agentName, avatar: run.agentAvatar } : undefined;
          const updatedMessages = handleRealtimeTraceEvent(
            run.messages,
            event,
            runId,
            agentInfo
          );
          if (updatedMessages !== run.messages) {
            get().setRunMessages(taskId, runId, updatedMessages);
          }
        }
        break;
      }

      case 'tool_context_started': {
        const toolContextId = event.tool_context_id;
        const toolCallId = event.tool_call_id;
        if (!toolContextId) break;

        //! Extract command from tail.configuration.arguments
        const tail = event.tail as any;  //! Use any for flexible access
        let command = '';
        if (tail?.configuration?.arguments?.command) {
          command = String(tail.configuration.arguments.command);
        }

        //! Extract toolName from tail.algorithm.algo_id
        const toolName = tail?.algorithm?.algo_id || 'shell';

        // 创建工具输出 buffer
        const buffer: ToolOutputBuffer = {
          toolName,
          startTime: event.timestamp,
          status: 'running',
          output: '',
          stream: 'stdout',
          command,
        };
        get().addToolOutputBuffer(taskId, toolContextId, buffer);

        // 同时关联 tool_call_id（如果有）
        if (toolCallId) {
          // 可以用 tool_context_id 作为主 buffer，tool_call_id 作为别名
          get().addToolOutputBuffer(taskId, toolCallId, buffer);
        }
        break;
      }

      case 'tool_context_completed':
      case 'tool_context_failed':
      case 'tool_context_cancelled': {
        const toolContextId = event.tool_context_id;
        if (!toolContextId) break;

        const status = event.event_type === 'tool_context_completed' ? 'completed'
          : event.event_type === 'tool_context_failed' ? 'failed'
          : 'cancelled';

        get().setToolOutputStatus(taskId, toolContextId, status);

        //! Extract output content from head.outputs
        const outputs = event.head?.outputs;
        let outputContent = '';
        if (outputs && Array.isArray(outputs)) {
          const toolOutput = outputs.find((out: any) => out.data_type === 'tool_output');
          if (toolOutput?.content) {
            outputContent = toolOutput.content;
          }
        }

        //! Also check event.content for result data (legacy format)
        if (!outputContent && event.content) {
          try {
            const resultData = JSON.parse(event.content);
            if (resultData.result?.stdout || resultData.result?.stderr) {
              outputContent = resultData.result.stdout + '\n' + resultData.result.stderr;
            }
          } catch {
            // 解析失败，忽略
          }
        }

        //! Update toolOutputBuffer with final output
        if (outputContent) {
          const existingBuffer = get().taskStates[taskId]?.toolOutputBuffers[toolContextId];
          if (existingBuffer) {
            //! Append or replace output
            get().updateToolOutputBuffer(taskId, toolContextId, '\n' + outputContent);
          }
        }

        //! Add a ChatMessage to runState.messages for background tool completion
        const durationMs = event.head?.duration_ms || 0;
        const durationStr = durationMs > 1000 ? `${(durationMs / 1000).toFixed(1)}s` : `${durationMs}ms`;

        //! Get tool name from existing buffer or tail
        const buffer = get().taskStates[taskId]?.toolOutputBuffers[toolContextId];
        const toolName = buffer?.toolName || event.tail?.algorithm?.algo_id || 'shell';

        //! Create status icon
        const statusIcon = status === 'completed' ? '✓' : status === 'failed' ? '✗' : '⏹';
        const statusText = status === 'completed' ? '后台完成' : status === 'failed' ? '后台失败' : '后台已取消';

        //! Create message content
        const messageContent = event.head?.error
          ? `${statusIcon} [${toolName}] ${toolContextId} ${statusText}: ${event.head.error} (${durationStr})\n${outputContent}`
          : `${statusIcon} [${toolName}] ${toolContextId} ${statusText} (${durationStr})\n${outputContent}`;

        //! Add message to run
        const runState = get().taskStates[taskId]?.runs[runId];
        if (runState) {
          const bgMessage: ChatMessage = {
            id: `bg-${toolContextId}-${Date.now()}`,
            role: 'system',
            content: messageContent,
            timestamp: event.timestamp,
            runId,
          };
          get().addMessageToRun(taskId, runId, bgMessage);
        }
        break;
      }

      case 'tool_context_progress': {
        const toolContextId = event.tool_context_id;
        if (!toolContextId) break;

        // 更新进度信息（可以显示在 UI 上）
        // TODO: 如果需要显示进度，可以添加 progress 字段到 ToolOutputBuffer
        break;
      }

      case 'model_call_completed': {
        // First: sync stream buffer if there's streaming content
        const buffer = getStreamBuffer(runId);
        if (buffer && buffer.content.length > 0) {
          syncStreamBufferToState(runId, get());
        } else {
          // No streaming content - this might be an external agent
          // Directly set the output from head.outputs
          const run = get().taskStates[taskId]?.runs[runId];
          if (run) {
            const outputs = event.head?.outputs;
            if (outputs && Array.isArray(outputs)) {
              const textOutput = outputs.find((out: any) => out.data_type === 'text' && out.content);
              if (textOutput?.content) {
                // Find any existing external output message for this run (regardless of call_id)
                // This handles ID mismatch between external_call_output_chunk (ext_xxx) and model_call_completed
                const externalOutputIdx = run.messages.findIndex(m =>
                  m.id.startsWith(`external-output-${runId}-`) && m.isExternalOutput
                );

                if (externalOutputIdx >= 0) {
                  // Replace accumulated chunks with final content
                  const newMessages = [...run.messages];
                  newMessages[externalOutputIdx] = {
                    ...newMessages[externalOutputIdx],
                    content: textOutput.content,
                    isExternalOutput: true,
                    isExternalError: false,
                  };
                  get().setRunMessages(taskId, runId, newMessages);
                  console.log('[runSlice] model_call_completed: replaced external output message');
                } else {
                  // Find placeholder and update its content
                  const placeholderId = `stream-${runId}`;
                  const placeholderIdx = run.messages.findIndex(m => m.id === placeholderId);

                  if (placeholderIdx >= 0) {
                    // Update placeholder with actual content
                    const newMessages = [...run.messages];
                    newMessages[placeholderIdx] = {
                      ...newMessages[placeholderIdx],
                      content: textOutput.content,
                    };
                    get().setRunMessages(taskId, runId, newMessages);
                    console.log('[runSlice] model_call_completed: set placeholder content from outputs');
                  } else {
                    // No placeholder found - create new assistant message
                    const assistantMessage: ChatMessage = {
                      id: `assistant-${event.event_id}`,
                      role: 'assistant',
                      content: textOutput.content,
                      timestamp: event.timestamp,
                      runId,
                      agentId: run.agentId,
                      agentName: run.agentName,
                      agentAvatar: run.agentAvatar,
                    };
                    get().setRunMessages(taskId, runId, [...run.messages, assistantMessage]);
                    console.log('[runSlice] model_call_completed: created assistant message from outputs');
                  }
                }
              }
            }
          }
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