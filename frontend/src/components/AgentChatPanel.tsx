//! Agent chat panel component - unified chat view for both Agent and Task modes
//!
//! Mode 'agent': Used in /agents page, with WebSocket subscription and input box
//! Mode 'task': Used in /tasks page, displays history for a specific task+agent

import { useEffect, useState, useRef, useCallback } from 'react';
import { useTranslation } from 'react-i18next';
import { runsList, runsStart, agentsSubscribe, subscribeRunEvents, runsTokenStats } from '../services/api';
import type { Agent, TraceEvent } from '../services/api';
import type { AgentInfo } from '../services/agentApi';
import type { WsMessage } from '../services/ws';
import { MessageList } from './MessageList';
import { ExternalTerminalPanel } from './ExternalTerminalPanel';
import type { ChatMessage } from './MessageBubble';
import { Loader2, Send, Trash2, X } from './Icons';
import { TargetedInputBox } from './TargetedInputBox';
import { useRunsStore } from '../store/runsStore';
import { useTaskChannelStore } from '../store/taskChannelStore';
import { parseTraceEventsToMessages, handleRealtimeTraceEvent } from '../utils/traceEventParser';

/// Format token number for display
function formatToken(n: number): string {
  if (n >= 1000000) return (n / 1000000).toFixed(1) + 'm';
  if (n >= 1000) return (n / 1000).toFixed(1) + 'k';
  return n.toString();
}

interface AgentChatPanelProps {
  /// Agent info (unified for internal and external agents)
  agent: AgentInfo;
  /// Task ID (for Task mode, required)
  taskId?: string;
  /// Mode: 'agent' for /agents page, 'task' for /tasks page
  mode: 'agent' | 'task';
  /// Show input box (default: true for agent mode, false for task mode)
  showInput?: boolean;
  /// Close button callback (optional, for drawer mode)
  onClose?: () => void;
  /// Available agents list (for TargetedInputBox in task mode)
  agents?: Agent[];
  /// Selected file path (for context in TargetedInputBox)
  selectedFilePath?: string | null;
  /// Current text selection in editor (for context in TargetedInputBox)
  currentSelection?: { text: string; startLine: number; endLine: number; byteOffset: number; byteCount: number } | null;
}

/// Default empty task state
const DEFAULT_TASK_STATE = {
  runs: {} as Record<string, any>,
  runIds: [] as string[],
  runningRunIds: [] as string[],
  activities: [] as any[],
  historyLoaded: false,
  pendingQueue: [] as any[],
};

/// Get avatar border color based on agent id (same as MessageBubble)
function getAvatarBorderColor(agentId: string): string {
  const colors = [
    'var(--system-purple)',
    'var(--system-orange)',
    'var(--system-green)',
    'var(--system-pink)',
    'var(--system-teal)',
    'var(--system-blue)',
  ];
  let hash = 0;
  for (let i = 0; i < agentId.length; i++) {
    hash = agentId.charCodeAt(i) + ((hash << 5) - hash);
  }
  return colors[Math.abs(hash) % colors.length];
}

export function AgentChatPanel({
  agent,
  taskId,
  mode,
  showInput,
  onClose,
  agents,
  selectedFilePath,
  currentSelection,
}: AgentChatPanelProps) {
  const { t } = useTranslation();
  // Determine effective taskId
  const effectiveTaskId = mode === 'agent' ? `agent:${agent.id}` : taskId!;
  const agentId = agent.id;

  // Default showInput based on mode
  const shouldShowInput = showInput ?? (mode === 'agent');

  // Choose data source based on mode
  // Agent mode: use runsStore (manages its own WebSocket subscription)
  // Task mode: use taskChannelStore (WebSocket subscription in Tasks.tsx)
  const runsState = mode === 'agent'
    ? useRunsStore((state) => state.getRunsState(effectiveTaskId, agentId))
    : null;

  const taskState = mode === 'task'
    ? useTaskChannelStore((state) => state.taskStates[effectiveTaskId] || DEFAULT_TASK_STATE)
    : null;

  // Store actions
  const { setMessages, addMessage, setRunning, clearMessages, setHistoryLoaded } = useRunsStore();
  const loadHistoryRuns = useTaskChannelStore((state) => state.loadHistoryRuns);
  const setTaskHistoryLoaded = useTaskChannelStore((state) => state.setHistoryLoaded);

  // Local state for input (agent mode only)
  const [input, setInput] = useState('');
  const [isComposing, setIsComposing] = useState(false);  // IME composition state
  const unsubscribeRef = useRef<(() => void) | null>(null);

  // Token stats state (task mode only)
  const [inputTokens, setInputTokens] = useState(0);
  const [outputTokens, setOutputTokens] = useState(0);

  // Fetch token stats on mount and when runs complete (task mode only)
  // 使用 completedRunCount 作为依赖，在 run 完成时刷新
  useEffect(() => {
    if (mode !== 'task' || !taskId) return;

    async function fetchTokenStats() {
      try {
        const result = await runsTokenStats(taskId!, agent.id);
        setInputTokens(result.input_tokens);
        setOutputTokens(result.output_tokens);
      } catch (e) {
        console.error('Failed to fetch token stats:', e);
      }
    }
    fetchTokenStats();
  }, [taskId, mode, agent.id, taskState?.completedRunCount]);

  // Load history on mount
  useEffect(() => {
    if (mode === 'agent') {
      if (!runsState?.historyLoaded) {
        loadAgentModeHistory();
      }
      // Subscribe to run events globally (agent mode manages its own subscription)
      const unsubscribe = subscribeRunEvents((msg: WsMessage) => {
        if (msg.payload && typeof msg.payload === 'object') {
          const event = msg.payload as TraceEvent;
          handleTraceEvent(event);
        }
      });
      unsubscribeRef.current = unsubscribe;
      return () => {
        unsubscribe();
      };
    } else {
      // Task mode: load history from taskChannelStore
      if (!taskState?.historyLoaded) {
        loadTaskModeHistory();
      }
    }
  }, [agent.id, effectiveTaskId, mode]);

  // Load all history runs for agent mode
  async function loadAgentModeHistory() {
    try {
      const result = await runsList({ agent_id: agent.id, count: 20 });
      const allMessages: ChatMessage[] = [];
      let runningRunId: string | null = null;

      for (const runDetail of [...result.runs].reverse()) {
        if (runDetail.status === 'running') {
          runningRunId = runDetail.id;
        }
        if (runDetail.events && Array.isArray(runDetail.events)) {
          const runMessages = parseTraceEventsToMessages(
            runDetail.events as TraceEvent[],
            `history-${runDetail.id}`,
            [{ id: agent.id, name: agent.name, avatar: agent.avatar }]
          );
          allMessages.push(...runMessages);
        }
      }

      setMessages(effectiveTaskId, agentId, allMessages);
      setHistoryLoaded(effectiveTaskId, agentId, true);

      if (runningRunId) {
        console.log('[AgentChatPanel] Found running run, subscribing:', runningRunId);
        setRunning(effectiveTaskId, agentId, true, runningRunId);
        addMessage(effectiveTaskId, agentId, {
          id: `stream-${runningRunId}`,
          role: 'assistant',
          content: '...',
          timestamp: Date.now(),
          runId: runningRunId,
          agentId: agent.id,
          agentName: agent.name,
          agentAvatar: agent.avatar,
        });
        // Only subscribe in agent mode (task mode already has task-level subscription)
        if (mode === 'agent') {
          await agentsSubscribe(agent.id);
        }
      }
    } catch (e) {
      console.error('Failed to load agent history:', e);
    }
  }

  // Load history for task mode
  async function loadTaskModeHistory() {
    try {
      const result = await runsList({ task_id: effectiveTaskId, agent_id: agent.id, count: 20 });
      loadHistoryRuns(effectiveTaskId, result.runs, [agent]);
      setTaskHistoryLoaded(effectiveTaskId, true);
    } catch (e) {
      console.error('Failed to load task mode history:', e);
      setTaskHistoryLoaded(effectiveTaskId, true);
    }
  }

  // Handle TraceEvent from WebSocket (agent mode only)
  const handleTraceEvent = useCallback(
    (event: TraceEvent) => {
      if (mode !== 'agent') return;

      // Skip file_changed events - handled by TaskDetail
      if (event.event_type === 'file_changed') return;

      console.log('[AgentChatPanel] Received TraceEvent:', event.event_type);

      const eventTaskId = event.task_id || `agent:${event.agent_id}`;
      if (eventTaskId !== effectiveTaskId && event.agent_id !== agentId) {
        return;
      }

      switch (event.event_type) {
        case 'run_started': {
          // Create placeholder if it doesn't exist
          const currentState = useRunsStore.getState();
          const state = currentState.getRunsState(effectiveTaskId, agentId);
          const placeholderId = `stream-${event.run_id}`;
          const placeholderExists = state.messages.some(m => m.id === placeholderId);

          if (!placeholderExists) {
            addMessage(effectiveTaskId, agentId, {
              id: placeholderId,
              role: 'assistant',
              content: t('chat.processing'),
              timestamp: event.timestamp,
              runId: event.run_id,
              agentId: agent.id,
              agentName: agent.name,
              agentAvatar: agent.avatar,
            });
          }
          break;
        }

        case 'model_call_chunk':
        case 'tool_call_started':
        case 'tool_call_completed':
        case 'tool_call_failed':
          {
            const currentState = useRunsStore.getState();
            const state = currentState.getRunsState(effectiveTaskId, agentId);
            // Use currentRunId from latest state, not from closure
            const latestRunId = state.currentRunId;
            const updatedMessages = handleRealtimeTraceEvent(
              state.messages,
              event,
              latestRunId ?? null,
              { id: agent.id, name: agent.name, avatar: agent.avatar }
            );
            if (updatedMessages !== state.messages) {
              setMessages(effectiveTaskId, agentId, updatedMessages);
            }
          }
          break;

        case 'run_completed':
          setRunning(effectiveTaskId, agentId, false, null);
          break;

        case 'run_failed':
          setRunning(effectiveTaskId, agentId, false, null);
          addMessage(effectiveTaskId, agentId, {
            id: `error-${Date.now()}`,
            role: 'system',
            content: t('chat.executionFailed', { error: event.head?.error || 'Unknown error' }),
            timestamp: event.timestamp,
          });
          break;
      }
    },
    [mode, effectiveTaskId, agentId, runsState?.currentRunId, addMessage, setRunning, setMessages, t]
  );

  // Send message (agent mode only)
  async function handleSend() {
    if (mode !== 'agent' || !input.trim() || runsState?.isRunning) return;

    const userMessage: ChatMessage = {
      id: `msg-${Date.now()}`,
      role: 'user',
      content: input.trim(),
      timestamp: Date.now(),
    };

    addMessage(effectiveTaskId, agentId, userMessage);
    setInput('');
    setRunning(effectiveTaskId, agentId, true, null);

    try {
      const result = await runsStart({
        agent_id: agent.id,
        mode: 'agent',
        inputs: { prompt: userMessage.content },
      });

      setRunning(effectiveTaskId, agentId, true, result.run_id || null);
      // Only subscribe in agent mode (task mode already has task-level subscription)
      if (mode === 'agent') {
        await agentsSubscribe(agent.id);
      }
    } catch (e) {
      addMessage(effectiveTaskId, agentId, {
        id: `msg-${Date.now()}-error`,
        role: 'system',
        content: t('chat.error', { error: String(e) }),
        timestamp: Date.now(),
      });
      setRunning(effectiveTaskId, agentId, false, null);
    }
  }

  function handleKeyDown(e: React.KeyboardEvent) {
    // Don't handle keys during IME composition
    if (isComposing) return;

    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      handleSend();
    }
  }

  function handleClearChat() {
    if (mode === 'agent') {
      clearMessages(effectiveTaskId, agentId);
    }
  }

  // Get messages based on mode
  const messages: ChatMessage[] = mode === 'agent'
    ? runsState?.messages || []
    : collectTaskModeMessages(taskState, agent.id);

  // Check if running
  const isRunning = mode === 'agent'
    ? runsState?.isRunning || false
    : taskState?.runningRunIds.some(runId => {
        const run = taskState?.runs[runId];
        return run?.agentId === agent.id;
      }) || false;

  // Count user messages
  const userMessageCount = messages.filter(m => m.role === 'user').length;

  return (
    <div style={{ height: '100%', display: 'flex', flexDirection: 'column' }}>
      {/* Header */}
      <div style={{
        padding: 'var(--space-3) var(--space-4)',
        borderBottom: '1px solid var(--separator)',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        flexShrink: 0,
        background: 'var(--bg)',
      }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-3)' }}>
          <div style={{
            width: 28,
            height: 28,
            borderRadius: 'var(--radius-sm)',
            background: 'var(--bg)',
            border: `2px solid ${getAvatarBorderColor(agent.id)}`,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            fontSize: 14,
          }}>
            {agent.avatar || agent.name.charAt(0).toUpperCase()}
          </div>
          <div>
            <div style={{
              fontSize: 'var(--text-footnote)',
              fontWeight: 'var(--weight-medium)',
              color: 'var(--text-primary)',
              display: 'flex',
              alignItems: 'center',
              gap: 'var(--space-2)',
            }}>
              {agent.name}
              {isRunning && (
                <span style={{
                  fontSize: 'var(--text-caption2)',
                  color: 'var(--system-blue)',
                  display: 'flex',
                  alignItems: 'center',
                  gap: 'var(--space-1)',
                }}>
                  <Loader2 size={12} className="animate-spin" />
                  {t('chat.working')}
                </span>
              )}
              {mode === 'task' && (inputTokens > 0 || outputTokens > 0) && (
                <span style={{
                  fontSize: 'var(--text-caption2)',
                  color: 'var(--text-tertiary)',
                  marginLeft: 'var(--space-2)',
                }}>
                  ↑{formatToken(inputTokens)} ↓{formatToken(outputTokens)}
                </span>
              )}
            </div>
            <div style={{ fontSize: 'var(--text-caption2)', color: 'var(--text-tertiary)' }}>
              {mode === 'agent' ? t('chat.agentMode') : t('chat.taskMode')} · {t('chat.conversations', { count: userMessageCount })}
            </div>
          </div>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-2)' }}>
          {mode === 'agent' && (
            <button
              onClick={handleClearChat}
              className="btn-secondary focus-ring"
              style={{
                padding: '6px 10px',
                borderRadius: 'var(--radius-sm)',
                fontSize: 'var(--text-caption2)',
                border: 'none',
                display: 'flex',
                alignItems: 'center',
                gap: 4,
              }}
            >
              <Trash2 size={12} />
              {t('chat.clear')}
            </button>
          )}
          {mode === 'task' && onClose && (
            <button
              onClick={onClose}
              className="focus-ring"
              title={t('chat.close')}
              style={{
                padding: 'var(--space-1)',
                border: 'none',
                background: 'transparent',
                borderRadius: 'var(--radius-sm)',
                cursor: 'pointer',
                color: 'var(--text-secondary)',
                display: 'flex',
                alignItems: 'center',
              }}
            >
              <X size={18} />
            </button>
          )}
        </div>
      </div>

      {/* Messages（内置 agent） / 内嵌交互终端（external agent，resume claude/codex） */}
      {agent.isExternal ? (
        <div style={{ flex: 1, minHeight: 0, background: 'var(--bg-secondary)' }}>
          <ExternalTerminalPanel taskId={taskId!} agent={agent} />
        </div>
      ) : (
        <div style={{
          flex: 1,
          overflow: 'auto',
          padding: 'var(--space-4)',
          background: 'var(--bg-secondary)',
        }}>
          <MessageList
            messages={messages}
            agents={mode === 'agent' ? [{ id: agent.id, name: agent.name, avatar: agent.avatar }] : agents?.map(a => ({ id: a.id, name: a.name, avatar: a.avatar }))}
            taskId={effectiveTaskId}
            loading={mode === 'task' && !taskState?.historyLoaded}
            loadingText={t('chat.loadingHistory')}
            emptyText={mode === 'agent' ? t('chat.startChat', { name: agent.name }) : t('chat.noChatHistory')}
            emptySubText={mode === 'agent'
              ? t('chat.agentHint')
              : t('chat.taskHint', { name: agent.name })
            }
            sortPlaceholdersLast={true}
          />
        </div>
      )}

      {/* Input */}
      {mode === 'agent' && shouldShowInput && (
        <div style={{
          padding: 'var(--space-3) var(--space-4)',
          borderTop: '1px solid var(--separator)',
          background: 'var(--bg)',
          flexShrink: 0,
        }}>
          <div style={{
            display: 'flex',
            gap: 'var(--space-2)',
            alignItems: 'flex-end',
          }}>
            <textarea
              value={input}
              onChange={(e) => setInput(e.target.value)}
              onCompositionStart={() => setIsComposing(true)}
              onCompositionEnd={() => setIsComposing(false)}
              onKeyDown={handleKeyDown}
              placeholder={t('chat.inputPlaceholder')}
              disabled={isRunning}
              style={{
                flex: 1,
                padding: 'var(--space-2) var(--space-3)',
                borderRadius: 'var(--radius-md)',
                border: '1px solid var(--separator)',
                background: 'var(--bg)',
                color: 'var(--text-primary)',
                fontSize: 'var(--text-footnote)',
                resize: 'none',
                minHeight: 36,
                maxHeight: 120,
                outline: 'none',
              }}
              rows={1}
            />
            <button
              onClick={handleSend}
              disabled={!input.trim() || isRunning}
              className="btn-primary focus-ring"
              style={{
                padding: 'var(--space-2)',
                borderRadius: 'var(--radius-md)',
                border: 'none',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                width: 36,
                height: 36,
              }}
            >
              {isRunning ? (
                <Loader2 size={16} className="animate-spin" />
              ) : (
                <Send size={16} />
              )}
            </button>
          </div>
        </div>
      )}

      {/* TargetedInputBox for task mode */}
      {mode === 'task' && !agent.isExternal && showInput && agents && agents.length > 0 && taskId && (
        <TargetedInputBox
          taskId={taskId}
          agents={agents}
          selectedAgent={agent}
          selectedFilePath={selectedFilePath}
          currentSelection={currentSelection}
          historyMode="one_on_one"
        />
      )}
    </div>
  );
}

/// Helper: collect messages for task mode
function collectTaskModeMessages(taskState: any, agentId: string): ChatMessage[] {
  if (!taskState) return [];

  const allMessages: ChatMessage[] = [];
  for (const runId of taskState.runIds) {
    const run = taskState.runs[runId];
    if (run && run.agentId === agentId && run.messages) {
      for (const msg of run.messages) {
        allMessages.push({
          ...msg,
          agentId: run.agentId,
          agentName: run.agentName,
        });
      }
    }
  }

  // Sort: placeholder goes last within same run
  allMessages.sort((a, b) => {
    const aIsPlaceholder = a.id.startsWith('stream-');
    const bIsPlaceholder = b.id.startsWith('stream-');
    if (a.runId === b.runId) {
      if (aIsPlaceholder && !bIsPlaceholder) return 1;
      if (!aIsPlaceholder && bIsPlaceholder) return -1;
    }
    return a.timestamp - b.timestamp;
  });

  return allMessages;
}