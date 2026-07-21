//! TraceEvent 解析工具
//!
//! 将 TraceEvent 转换为 ChatMessage，用于统一处理历史消息和实时消息

import type { ChatMessage, ExternalChunk } from '../components/MessageBubble';
import type { TraceEvent } from '../services/api';

/// Agent info for enriching messages
export interface AgentInfo {
  id: string;
  name: string;
  avatar?: string;
}

/**
 * 从 TraceEvent 数组解析出 ChatMessage 列表
 * 用于 runs.history 返回的 events 数组
 */
export function parseTraceEventsToMessages(
  events: TraceEvent[],
  runIdPrefix: string = '',
  agents?: AgentInfo[]
): ChatMessage[] {
  const messages: ChatMessage[] = [];
  let userMessageAdded = false; // Track if we've already added user message

  // Build agent lookup map
  const agentMap = new Map<string, AgentInfo>();
  if (agents) {
    for (const agent of agents) {
      agentMap.set(agent.id, agent);
    }
  }

  // Get agent info from first event if available
  let agentInfo: AgentInfo | undefined;
  if (events.length > 0 && events[0].agent_id) {
    agentInfo = agentMap.get(events[0].agent_id);
  }

  for (const event of events) {
    const msgId = `${runIdPrefix}-${event.event_id}`;

    switch (event.event_type) {
      case 'model_call_started': {
        // Only add user message from the FIRST model_call_started event
        // (a run may have multiple model calls, but user input is only at the beginning)
        if (!userMessageAdded) {
          const inputs = event.tail?.inputs;
          if (inputs && Array.isArray(inputs)) {
            // Try user_input first
            const userInput = inputs.find(
              (inp) => inp.data_type === 'user_input' && inp.content
            );
            if (userInput?.content) {
              messages.push({
                id: `${msgId}-user`,
                role: 'user',
                content: userInput.content,
                timestamp: event.timestamp,
                runId: event.run_id,
              });
              userMessageAdded = true;
            } else {
              // Try agent_request (from another agent)
              const agentRequest = inputs.find(
                (inp) => inp.data_type === 'agent_request' && inp.content
              );
              if (agentRequest?.content) {
                // caller_agent_id is the actual source agent (e.g., "阿排")
                const callerAgentId = (agentRequest as any).caller_agent_id || '';
                const sourceAgent = agentMap.get(callerAgentId);
                messages.push({
                  id: `${msgId}-user`,
                  role: 'user',
                  content: agentRequest.content,
                  timestamp: event.timestamp,
                  runId: event.run_id,
                  sourceAgentId: callerAgentId,
                  sourceAgentName: sourceAgent?.name || callerAgentId,
                  sourceAgentAvatar: sourceAgent?.avatar,
                });
                userMessageAdded = true;
              } else {
                // Try agent_result (return from child agent)
                const agentResult = inputs.find(
                  (inp) => inp.data_type === 'agent_result' && inp.content
                );
                if (agentResult?.content) {
                  const sourceAgentId = (agentResult as any).data_id || '';
                  const sourceAgent = agentMap.get(sourceAgentId);
                  messages.push({
                    id: `${msgId}-user`,
                    role: 'user',
                    content: agentResult.content,
                    timestamp: event.timestamp,
                    runId: event.run_id,
                    sourceAgentId,
                    sourceAgentName: sourceAgent?.name || sourceAgentId,
                    sourceAgentAvatar: sourceAgent?.avatar,
                  });
                  userMessageAdded = true;
                }
              }
            }
          }
        }
        break;
      }

      case 'model_call_completed': {
        // Extract text response or tool calls from head.outputs
        const outputs = event.head?.outputs;
        if (outputs && Array.isArray(outputs)) {
          const textOutput = outputs.find(
            (out) => out.data_type === 'text' && out.content
          );
          const toolCallRequests = outputs.filter(
            (out) => out.data_type === 'tool_call_request'
          );

          if (textOutput?.content) {
            messages.push({
              id: `${msgId}-assistant`,
              role: 'assistant',
              content: textOutput.content,
              timestamp: event.timestamp,
              runId: event.run_id,
              agentId: event.agent_id,
              agentName: agentInfo?.name || event.agent_id,
              agentAvatar: agentInfo?.avatar,
            });
          } else if (toolCallRequests.length > 0) {
            // Generate description for tool calls
            const toolNames = toolCallRequests
              .map((tc) => {
                // content is like "tool_name({...})"
                const content = tc.content || '';
                const parenPos = content.indexOf('(');
                return parenPos > 0 ? content.substring(0, parenPos) : content;
              })
              .filter(Boolean);
            const content =
              toolNames.length > 0
                ? `让我调用 ${toolNames.join('、')} 工具`
                : '让我调用工具';
            messages.push({
              id: `${msgId}-toolcalls`,
              role: 'assistant',
              content: content,
              timestamp: event.timestamp,
              runId: event.run_id,
              agentId: event.agent_id,
              agentName: agentInfo?.name || event.agent_id,
              agentAvatar: agentInfo?.avatar,
            });
          }
        }
        break;
      }

      case 'tool_call_started': {
        const toolName = event.tail?.algorithm?.algo_id || 'tool';
        const args = event.tail?.configuration?.arguments || {};
        const toolCallId = event.tool_call_id || '';
        const toolContextId = event.tool_context_id || '';  // Get tool_context_id from event
        // 格式化参数显示
        const argsDisplay = Object.keys(args).length > 0
          ? Object.entries(args)
              .map(([k, v]) => `${k}=${typeof v === 'object' ? JSON.stringify(v) : v}`)
              .join(', ')
          : '';

        // 使用 toolCallId 作为消息 ID，方便后续 completed/failed 更新
        const toolMessageId = `tool-${toolCallId}`;

        // 检查是否已存在相同 ID 的消息（避免重复）
        if (messages.some(m => m.id === toolMessageId)) {
          break;
        }

        // 从 event.agent_id 获取对应的 agent 信息
        const eventAgentInfo = event.agent_id ? agentMap.get(event.agent_id) : agentInfo;

        messages.push({
          id: toolMessageId,
          role: 'system',
          content: '',  // 不使用 content，使用 toolCallContext
          timestamp: event.timestamp,
          runId: event.run_id,
          agentId: eventAgentInfo?.id || event.agent_id,
          agentName: eventAgentInfo?.name || event.agent_id,
          agentAvatar: eventAgentInfo?.avatar,
          toolCallContext: {
            toolCallId,
            status: 'running',
            name: toolName,
            args: argsDisplay,
            startedAt: event.timestamp,
            toolContextId,  // Include tool_context_id for Terminal button
          },
        });
        break;
      }

      case 'tool_call_completed': {
        const toolCallId = event.tool_call_id || '';
        const toolMessageId = `tool-${toolCallId}`;

        // 查找已有的 started 消息并更新
        const existingIdx = messages.findIndex(m => m.id === toolMessageId);
        const outputs = event.head?.outputs;
        let result = '';
        let status: 'completed' | 'background' = 'completed';
        let toolContextId: string | undefined;

        if (outputs && Array.isArray(outputs)) {
          const toolOutput = outputs.find((out: any) => out.data_type === 'tool_output');
          if (toolOutput?.content) {
            try {
              const parsed = JSON.parse(toolOutput.content);
              if (parsed.status === 'switched_to_background') {
                status = 'background';
                toolContextId = parsed.tool_context_id;
                result = parsed.message || '已切换到后台运行';
              } else {
                result = toolOutput.content;
              }
            } catch {
              result = toolOutput.content;
            }
          }
        }
        if (!result && event.content) {
          result = event.content;
        }

        if (existingIdx >= 0) {
          const existing = messages[existingIdx];
          const duration = existing.toolCallContext
            ? event.timestamp - existing.toolCallContext.startedAt
            : event.head?.duration_ms || 0;

          messages[existingIdx] = {
            ...existing,
            toolCallContext: {
              ...existing.toolCallContext!,
              status,
              result,
              duration,
              toolContextId,
            },
          };
        } else {
          // 没找到 started 消息，创建新的
          const toolName = event.tail?.algorithm?.algo_id || 'tool';
          // 从 event.agent_id 获取对应的 agent 信息
          const eventAgentInfo = event.agent_id ? agentMap.get(event.agent_id) : agentInfo;
          messages.push({
            id: toolMessageId,
            role: 'system',
            content: '',
            timestamp: event.timestamp,
            runId: event.run_id,
            agentId: eventAgentInfo?.id || event.agent_id,
            agentName: eventAgentInfo?.name || event.agent_id,
            agentAvatar: eventAgentInfo?.avatar,
            toolCallContext: {
              toolCallId,
              status,
              name: toolName,
              result,
              startedAt: event.timestamp,
              duration: event.head?.duration_ms || 0,
              toolContextId,
            },
          });
        }
        break;
      }

      case 'tool_call_failed': {
        const toolCallId = event.tool_call_id || '';
        const toolMessageId = `tool-${toolCallId}`;
        const error = event.head?.error || '未知错误';

        // 查找已有的 started 消息并更新
        const existingIdx = messages.findIndex(m => m.id === toolMessageId);

        if (existingIdx >= 0) {
          const existing = messages[existingIdx];
          const duration = existing.toolCallContext
            ? event.timestamp - existing.toolCallContext.startedAt
            : event.head?.duration_ms || 0;

          messages[existingIdx] = {
            ...existing,
            toolCallContext: {
              ...existing.toolCallContext!,
              status: 'failed',
              error,
              duration,
            },
          };
        } else {
          // 没找到 started 消息，创建新的
          const toolName = event.tail?.algorithm?.algo_id || 'tool';
          // 从 event.agent_id 获取对应的 agent 信息
          const eventAgentInfo = event.agent_id ? agentMap.get(event.agent_id) : agentInfo;
          messages.push({
            id: toolMessageId,
            role: 'system',
            content: '',
            timestamp: event.timestamp,
            runId: event.run_id,
            agentId: eventAgentInfo?.id || event.agent_id,
            agentName: eventAgentInfo?.name || event.agent_id,
            agentAvatar: eventAgentInfo?.avatar,
            toolCallContext: {
              toolCallId,
              status: 'failed',
              name: toolName,
              error,
              startedAt: event.timestamp,
            },
          });
        }
        break;
      }

      //! Background tool events - render output from completed/cancelled/failed
      case 'tool_context_started': {
        //! This event just marks that a tool went to background
        //! The tool_call_completed already has the tool_context_id
        //! We don't render a separate message here to avoid duplication
        //! Just store the info for later matching
        break;
      }

      case 'tool_context_completed': {
        const toolContextId = event.tool_context_id || '';
        const outputs = event.head?.outputs;
        let outputContent = '';
        if (outputs && Array.isArray(outputs)) {
          const toolOutput = outputs.find((out) => out.data_type === 'tool_output' && out.ref_type === 'prompt_injection');
          if (toolOutput?.content) {
            outputContent = toolOutput.content;
          }
        }
        const duration = event.head?.duration_ms || 0;
        const durationStr = duration > 1000 ? `${(duration / 1000).toFixed(1)}s` : `${duration}ms`;

        //! Get tool name from tail.algorithm if available
        const toolName = event.tail?.algorithm?.algo_id || 'shell';

        messages.push({
          id: `${msgId}-bg-complete`,
          role: 'system',
          content: `✓ [${toolName}] ${toolContextId} 后台完成 (${durationStr})\n${outputContent}`,
          timestamp: event.timestamp,
          runId: event.run_id,
        });
        break;
      }

      case 'tool_context_failed': {
        const toolContextId = event.tool_context_id || '';
        const error = event.head?.error || '未知错误';
        const outputs = event.head?.outputs;
        let outputContent = '';
        if (outputs && Array.isArray(outputs)) {
          const toolOutput = outputs.find((out) => out.data_type === 'tool_output');
          if (toolOutput?.content) {
            outputContent = toolOutput.content;
          }
        }
        const duration = event.head?.duration_ms || 0;
        const durationStr = duration > 1000 ? `${(duration / 1000).toFixed(1)}s` : `${duration}ms`;

        //! Get tool name from tail.algorithm if available
        const toolName = event.tail?.algorithm?.algo_id || 'shell';

        messages.push({
          id: `${msgId}-bg-fail`,
          role: 'system',
          content: `✗ [${toolName}] ${toolContextId} 后台失败: ${error} (${durationStr})\n${outputContent}`,
          timestamp: event.timestamp,
          runId: event.run_id,
        });
        break;
      }

      case 'tool_context_cancelled': {
        const toolContextId = event.tool_context_id || '';
        const outputs = event.head?.outputs;
        let outputContent = '';
        if (outputs && Array.isArray(outputs)) {
          const toolOutput = outputs.find((out) => out.data_type === 'tool_output');
          if (toolOutput?.content) {
            outputContent = toolOutput.content;
          }
        }
        const duration = event.head?.duration_ms || 0;
        const durationStr = duration > 1000 ? `${(duration / 1000).toFixed(1)}s` : `${duration}ms`;

        //! Get tool name from tail.algorithm if available
        const toolName = event.tail?.algorithm?.algo_id || 'shell';

        messages.push({
          id: `${msgId}-bg-cancel`,
          role: 'system',
          content: `⏹ [${toolName}] ${toolContextId} 后台已取消 (${durationStr})\n${outputContent}`,
          timestamp: event.timestamp,
          runId: event.run_id,
        });
        break;
      }

      //! Background tool output chunks (for real-time display, not persisted in history)
      case 'tool_output_chunk': {
        //! This is handled in real-time updates via runSlice
        //! Not rendered as a message in history
        break;
      }

      //! External Agent output chunks (for real-time display)
      case 'external_call_output_chunk': {
        //! This is handled in real-time updates via runSlice
        //! Not rendered as a message in history
        break;
      }

      // model_call_chunk is not persisted, only sent in real-time
      case 'model_call_chunk': {
        // This is handled separately in real-time updates
        break;
      }
    }
  }

  return messages;
}

/**
 * 处理单个实时 TraceEvent，更新消息列表
 * 返回更新后的消息列表（不可变更新）
 */
export function handleRealtimeTraceEvent(
  messages: ChatMessage[],
  event: TraceEvent,
  _currentRunId: string | null,
  agentInfo?: AgentInfo
): ChatMessage[] {
  // Note: We use event.run_id to find the placeholder, so we don't need to check currentRunId
  // This allows handling events for any run that has a placeholder

  switch (event.event_type) {
    case 'model_call_chunk': {
      // Streaming text chunk - append to placeholder message
      console.log('[handleRealtimeTraceEvent] model_call_chunk received');
      console.log('[handleRealtimeTraceEvent] event.content:', event.content?.substring(0, 50));
      console.log('[handleRealtimeTraceEvent] event.run_id:', event.run_id);

      if (event.content) {
        // Find the placeholder message by id, not just the last one
        const placeholderId = `stream-${event.run_id}`;
        const placeholderIdx = messages.findIndex(m => m.id === placeholderId);

        // 占位符内容列表（用于判断是否需要替换）
        const placeholderTexts = ['...', '正在处理...', '正在思考...'];

        console.log('[handleRealtimeTraceEvent] Looking for placeholder:', placeholderId);
        console.log('[handleRealtimeTraceEvent] Found at index:', placeholderIdx);

        if (placeholderIdx >= 0) {
          const updated = [...messages];
          const currentContent = updated[placeholderIdx].content || '';

          // 如果当前内容是占位符文本，替换它；否则追加
          const newContent = placeholderTexts.includes(currentContent)
            ? event.content  // 替换占位符
            : currentContent + event.content;  // 追加到现有内容

          updated[placeholderIdx] = {
            ...updated[placeholderIdx],
            content: newContent,
          };
          console.log('[handleRealtimeTraceEvent] Content updated, new length:', newContent.length);
          return updated;
        } else {
          console.log('[handleRealtimeTraceEvent] Placeholder not found, creating new one');
          // Create a new placeholder if not found (shouldn't happen normally)
          return [
            ...messages,
            {
              id: placeholderId,
              role: 'assistant' as const,
              content: event.content,
              timestamp: event.timestamp,
              runId: event.run_id,
              agentId: agentInfo?.id,
              agentName: agentInfo?.name,
              agentAvatar: agentInfo?.avatar,
            },
          ];
        }
      }
      break;
    }

    case 'tool_call_chunk': {
      // Streaming tool call chunk - show progress in placeholder or progress message
      console.log('[handleRealtimeTraceEvent] tool_call_chunk received');

      if (event.content) {
        try {
          const chunkData = JSON.parse(event.content);
          const toolName = chunkData.tool_name || 'tool';
          const toolCallId = chunkData.tool_call_id || 'default';
          const argsLength = chunkData.arguments_length || 0;

          // 使用 tool_call_id 作为进度消息的唯一标识（每个工具调用一个进度）
          const progressId = `tool-progress-${event.run_id}-${toolCallId}`;
          const placeholderId = `stream-${event.run_id}`;

          // 占位符内容列表
          const placeholderTexts = ['...', '正在处理...', '正在思考...'];

          // 首先查找是否有该工具的专门进度消息
          const progressIdx = messages.findIndex(m => m.id === progressId);
          if (progressIdx >= 0) {
            // 更新现有进度消息
            const updated = [...messages];
            updated[progressIdx] = {
              ...updated[progressIdx],
              content: `🔧 正在构造 ${toolName}... (${argsLength} 字节)`,
            };
            console.log('[handleRealtimeTraceEvent] tool_call_chunk updated progress:', toolName, argsLength);
            return updated;
          }

          // 查找 placeholder
          const placeholderIdx = messages.findIndex(m => m.id === placeholderId);
          if (placeholderIdx >= 0) {
            const updated = [...messages];
            const currentContent = updated[placeholderIdx].content || '';

            // 如果当前内容是占位符文本或空的，更新为进度显示
            if (placeholderTexts.includes(currentContent) || currentContent === '') {
              updated[placeholderIdx] = {
                ...updated[placeholderIdx],
                // 更改 id 为 progressId，这样后续更新会找到这个消息
                id: progressId,
                content: `🔧 正在构造 ${toolName}... (${argsLength} 字节)`,
              };
              console.log('[handleRealtimeTraceEvent] tool_call_chunk set placeholder to progress:', toolName, argsLength);
              return updated;
            } else {
              // placeholder 已经有实际文本内容，创建一个独立的进度消息
              // 插入到 placeholder 之前
              const progressMessage: ChatMessage = {
                id: progressId,
                role: 'assistant' as const,
                content: `🔧 正在构造 ${toolName}... (${argsLength} 字节)`,
                timestamp: event.timestamp,
                runId: event.run_id,
                agentId: agentInfo?.id,
                agentName: agentInfo?.name,
                agentAvatar: agentInfo?.avatar,
              };
              updated.splice(placeholderIdx, 0, progressMessage);
              console.log('[handleRealtimeTraceEvent] tool_call_chunk created progress message before placeholder');
              return updated;
            }
          } else {
            // 没有找到 placeholder，创建一个新的显示进度
            console.log('[handleRealtimeTraceEvent] tool_call_chunk: no placeholder, creating one');
            return [
              ...messages,
              {
                id: progressId,
                role: 'assistant' as const,
                content: `🔧 正在构造 ${toolName}... (${argsLength} 字节)`,
                timestamp: event.timestamp,
                runId: event.run_id,
                agentId: agentInfo?.id,
                agentName: agentInfo?.name,
                agentAvatar: agentInfo?.avatar,
              },
            ];
          }
        } catch (e) {
          console.error('[handleRealtimeTraceEvent] Failed to parse tool_call_chunk:', e);
        }
      }
      break;
    }

    case 'tool_call_started': {
      const toolName = event.tail?.algorithm?.algo_id || 'tool';
      const args = event.tail?.configuration?.arguments || {};
      const toolCallId = event.tool_call_id || '';
      const toolContextId = event.tool_context_id || '';  // Get tool_context_id from event
      // 格式化参数显示
      const argsDisplay = Object.keys(args).length > 0
        ? Object.entries(args)
            .map(([k, v]) => `${k}=${typeof v === 'object' ? JSON.stringify(v) : v}`)
            .join(', ')
        : '';

      // 使用 toolCallId 作为消息 ID，方便后续 completed/failed 更新
      const toolMessageId = `tool-${toolCallId}`;
      const placeholderId = `stream-${event.run_id}`;
      const placeholderIdx = messages.findIndex(m => m.id === placeholderId);

      // 占位符内容列表
      const placeholderTexts = ['...', '正在处理...', '正在思考...'];

      const toolMessage: ChatMessage = {
        id: toolMessageId,
        role: 'system',
        content: '',  // 不使用 content，使用 toolCallContext
        timestamp: event.timestamp,
        runId: event.run_id,
        agentId: agentInfo?.id || event.agent_id,
        agentName: agentInfo?.name || event.agent_id,
        agentAvatar: agentInfo?.avatar,
        toolCallContext: {
          toolCallId,
          status: 'running',
          name: toolName,
          args: argsDisplay,
          startedAt: event.timestamp,
          toolContextId,  // Include tool_context_id for Terminal button
        },
      };

      if (placeholderIdx >= 0) {
        // Found placeholder - insert tool message before it
        const placeholder = messages[placeholderIdx];
        const placeholderContent = placeholder.content || '';
        const isPlaceholder = placeholderTexts.includes(placeholderContent);

        if (placeholderContent && !isPlaceholder) {
          const assistantMessage: ChatMessage = {
            ...placeholder,
            id: `assistant-${Date.now()}`,
          };
          // Insert: [...before placeholder, assistant message, tool message, placeholder (reset)]
          const updated = [...messages];
          updated.splice(placeholderIdx, 1, assistantMessage, toolMessage, {
            ...placeholder,
            content: '',  // Reset placeholder for continued output
          });
          return updated;
        } else {
          // No content yet, just insert tool message before placeholder
          const updated = [...messages];
          updated.splice(placeholderIdx, 0, toolMessage);
          return updated;
        }
      }

      // No placeholder found, just append
      return [...messages, toolMessage];
    }

    case 'tool_call_completed': {
      const toolCallId = event.tool_call_id || '';
      const toolMessageId = `tool-${toolCallId}`;

      // 查找已有的 started 消息并更新
      const existingIdx = messages.findIndex(m => m.id === toolMessageId);
      if (existingIdx >= 0) {
        const existing = messages[existingIdx];
        const outputs = event.head?.outputs;
        let result = '';
        let status: 'completed' | 'background' = 'completed';
        let toolContextId: string | undefined;

        if (outputs && Array.isArray(outputs)) {
          // 优先找 tool_output
          const toolOutput = outputs.find((out: any) => out.data_type === 'tool_output');
          if (toolOutput?.content) {
            // 尝试解析 JSON，检查是否是 background 状态
            try {
              const parsed = JSON.parse(toolOutput.content);
              if (parsed.status === 'switched_to_background') {
                status = 'background';
                toolContextId = parsed.tool_context_id;
                result = parsed.message || '已切换到后台运行';
              } else {
                result = toolOutput.content;
              }
            } catch {
              // 不是 JSON，直接使用 content
              result = toolOutput.content;
            }
          }
        }
        if (!result && event.content) {
          result = event.content;
        }

        const duration = existing.toolCallContext
          ? event.timestamp - existing.toolCallContext.startedAt
          : event.head?.duration_ms || 0;

        const updated = [...messages];
        updated[existingIdx] = {
          ...existing,
          toolCallContext: {
            ...existing.toolCallContext!,
            status,
            result,
            duration,
            toolContextId,
          },
        };
        return updated;
      }

      // 没找到 started 消息（兼容旧数据），创建新的 completed 消息
      const toolName = event.tail?.algorithm?.algo_id || 'tool';
      const outputs = event.head?.outputs;
      let result = '';
      let status: 'completed' | 'background' = 'completed';
      let toolContextId: string | undefined;

      if (outputs && Array.isArray(outputs)) {
        const toolOutput = outputs.find((out: any) => out.data_type === 'tool_output');
        if (toolOutput?.content) {
          try {
            const parsed = JSON.parse(toolOutput.content);
            if (parsed.status === 'switched_to_background') {
              status = 'background';
              toolContextId = parsed.tool_context_id;
              result = parsed.message || '已切换到后台运行';
            } else {
              result = toolOutput.content;
            }
          } catch {
            result = toolOutput.content;
          }
        }
      }
      if (!result && event.content) {
        result = event.content;
      }

      const placeholderId = `stream-${event.run_id}`;
      const placeholderIdx = messages.findIndex(m => m.id === placeholderId);

      const resultMessage: ChatMessage = {
        id: `tool-${toolCallId}`,
        role: 'system',
        content: '',
        timestamp: event.timestamp,
        runId: event.run_id,
        agentId: agentInfo?.id || event.agent_id,
        agentName: agentInfo?.name || event.agent_id,
        agentAvatar: agentInfo?.avatar,
        toolCallContext: {
          toolCallId,
          status,
          name: toolName,
          result,
          startedAt: event.timestamp,
          duration: event.head?.duration_ms || 0,
          toolContextId,
        },
      };

      if (placeholderIdx >= 0) {
        const updated = [...messages];
        updated.splice(placeholderIdx, 0, resultMessage);
        return updated;
      }

      return [...messages, resultMessage];
    }

    case 'tool_call_failed': {
      const toolCallId = event.tool_call_id || '';
      const toolMessageId = `tool-${toolCallId}`;
      const error = event.head?.error || '未知错误';

      // 查找已有的 started 消息并更新
      const existingIdx = messages.findIndex(m => m.id === toolMessageId);
      if (existingIdx >= 0) {
        const existing = messages[existingIdx];
        const duration = existing.toolCallContext
          ? event.timestamp - existing.toolCallContext.startedAt
          : 0;

        const updated = [...messages];
        updated[existingIdx] = {
          ...existing,
          toolCallContext: {
            ...existing.toolCallContext!,
            status: 'failed',
            error,
            duration,
          },
        };
        return updated;
      }

      // 没找到 started 消息（兼容旧数据），创建新的 failed 消息
      const toolName = event.tail?.algorithm?.algo_id || 'tool';
      const placeholderId = `stream-${event.run_id}`;
      const placeholderIdx = messages.findIndex(m => m.id === placeholderId);

      const errorMessage: ChatMessage = {
        id: `tool-${toolCallId}`,
        role: 'system',
        content: '',
        timestamp: event.timestamp,
        runId: event.run_id,
        agentId: agentInfo?.id || event.agent_id,
        agentName: agentInfo?.name || event.agent_id,
        agentAvatar: agentInfo?.avatar,
        toolCallContext: {
          toolCallId,
          status: 'failed',
          name: toolName,
          error,
          startedAt: event.timestamp,
        },
      };

      if (placeholderIdx >= 0) {
        const updated = [...messages];
        updated.splice(placeholderIdx, 0, errorMessage);
        return updated;
      }

      return [...messages, errorMessage];
    }

    case 'external_call_output_chunk': {
      // External agent output streaming - 累积为结构化 chunks（按 content_type 分段渲染）
      console.log('[handleRealtimeTraceEvent] external_call_output_chunk received');

      if (event.content) {
        try {
          const chunkData = JSON.parse(event.content);
          const callId = chunkData.call_id || 'unknown';
          const content = chunkData.content || '';
          const contentType = chunkData.content_type || 'text';

          // Find or create output message for this call
          const outputId = `external-output-${event.run_id}-${callId}`;
          const existingIdx = messages.findIndex(m => m.id === outputId);

          if (existingIdx >= 0) {
            // 追加一段到 externalChunks（结构化），同时同步 content（兜底/复制用）
            const updated = [...messages];
            const existing = updated[existingIdx];
            const newChunk: ExternalChunk = { content, content_type: contentType };
            const newChunks = [...(existing.externalChunks || []), newChunk];
            const currentContent = existing.content || '';
            updated[existingIdx] = {
              ...existing,
              externalChunks: newChunks,
              content: currentContent + (currentContent ? '\n' : '') + content,
              isExternalError: contentType === 'error' || existing.isExternalError,
            };
            return updated;
          } else {
            // Create new output message
            const outputMessage: ChatMessage = {
              id: outputId,
              role: 'assistant' as const,
              content: content,
              timestamp: event.timestamp,
              runId: event.run_id,
              agentId: agentInfo?.id || event.agent_id,
              agentName: agentInfo?.name || event.agent_id,
              agentAvatar: agentInfo?.avatar,
              isExternalOutput: true,
              isExternalError: contentType === 'error',
              externalChunks: [{ content, content_type: contentType }],
            };
            // 外部 agent 路径：实际输出已到来，移除 run_started 创建的 stream-${runId} 占位符
            // （该占位符在外部 agent 场景不会被填充，留着会显示永久的 "..."）
            const withoutPlaceholder = messages.filter(m => m.id !== `stream-${event.run_id}`);
            return [...withoutPlaceholder, outputMessage];
          }
        } catch (e) {
          console.error('[handleRealtimeTraceEvent] Failed to parse external_call_output_chunk:', e);
        }
      }
      break;
    }

    case 'session_initialized': {
      // External agent session initialized - show "agent joined" notification
      console.log('[handleRealtimeTraceEvent] session_initialized received');

      if (event.agent_id) {
        // Parse content to get session_id and template_id
        let sessionId = '';
        let templateId = '';
        if (event.content) {
          try {
            const contentData = JSON.parse(event.content);
            sessionId = contentData.session_id || '';
            templateId = contentData.template_id || '';
          } catch (e) {
            // Ignore parse error
          }
        }

        // Create system message: "{agent_id} 已加入群聊"
        const agentName = agentInfo?.name || event.agent_id;
        const systemMessage: ChatMessage = {
          id: `session-init-${event.run_id}`,
          role: 'system' as const,
          content: `${agentName} 已加入群聊`,
          timestamp: event.timestamp,
          runId: event.run_id,
          agentId: event.agent_id,
          agentName,
          agentAvatar: agentInfo?.avatar,
          isSystemMessage: true,
          metadata: {
            sessionId,
            templateId,
          },
        };

        return [...messages, systemMessage];
      }
      break;
    }

    case 'session_destroyed': {
      // External agent session destroyed - show "agent left" notification
      console.log('[handleRealtimeTraceEvent] session_destroyed received');

      if (event.agent_id) {
        const agentName = agentInfo?.name || event.agent_id;
        const systemMessage: ChatMessage = {
          id: `session-destroyed-${event.agent_id}-${event.timestamp}`,
          role: 'system' as const,
          content: `${agentName} 已离开群聊`,
          timestamp: event.timestamp,
          agentId: event.agent_id,
          agentName,
          agentAvatar: agentInfo?.avatar,
          isSystemMessage: true,
        };

        return [...messages, systemMessage];
      }
      break;
    }

    case 'model_call_completed': {
      // For external agents (no streaming), directly set the output
      console.log('[handleRealtimeTraceEvent] model_call_completed received');

      const outputs = event.head?.outputs;
      if (outputs && Array.isArray(outputs)) {
        const textOutput = outputs.find(
          (out) => out.data_type === 'text' && out.content
        );

        if (textOutput?.content) {
          // Find placeholder for this run
          const placeholderId = `stream-${event.run_id}`;
          const placeholderIdx = messages.findIndex(m => m.id === placeholderId);

          // Also find any existing external output message for this run (regardless of call_id)
          // This handles ID mismatch between external_call_output_chunk (ext_xxx) and model_call_completed
          const externalOutputIdx = messages.findIndex(m =>
            m.id.startsWith(`external-output-${event.run_id}-`) && m.isExternalOutput
          );

          if (externalOutputIdx >= 0) {
            // Replace existing external output message with final content
            // (ID mismatch case: ext_xxx chunks vs different model_call_id)
            const updated = [...messages];
            updated[externalOutputIdx] = {
              ...updated[externalOutputIdx],
              content: textOutput.content,  // Replace accumulated chunks with final content
              isExternalOutput: true,  // Keep flag
              isExternalError: false,  // Clear error flag on success
            };
            console.log('[handleRealtimeTraceEvent] model_call_completed: replaced external output');
            return updated;
          }

          if (placeholderIdx >= 0) {
            // Replace placeholder content with actual output
            const updated = [...messages];
            updated[placeholderIdx] = {
              ...updated[placeholderIdx],
              content: textOutput.content,
            };
            console.log('[handleRealtimeTraceEvent] model_call_completed: replaced placeholder');
            return updated;
          }

          // No placeholder found - create new assistant message
          const assistantMessage: ChatMessage = {
            id: `assistant-${event.event_id}`,
            role: 'assistant' as const,
            content: textOutput.content,
            timestamp: event.timestamp,
            runId: event.run_id,
            agentId: agentInfo?.id || event.agent_id,
            agentName: agentInfo?.name || event.agent_id,
            agentAvatar: agentInfo?.avatar,
          };
          console.log('[handleRealtimeTraceEvent] model_call_completed: created new assistant message');
          return [...messages, assistantMessage];
        }
      }
      break;
    }
  }

  return messages;
}