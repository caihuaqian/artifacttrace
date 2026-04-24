//! Workspace Chat View - shows all messages from all runs in a task
//!
//! Displays messages in chronological order with agent avatars
//! Supports multiple streaming messages from different agents
//! Uses taskChannelStore (WebSocket subscription is in Tasks.tsx)

import { useMemo, useState, useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { MessageList } from './MessageList';
import { TargetedInputBox } from './TargetedInputBox';
import { HistoryStatusBar } from './HistoryStatusBar';
import type { ChatMessage } from './MessageBubble';
import type { Agent } from '../services/api';
import { runsTokenStats } from '../services/api';
import { useTaskChannelStore } from '../store/taskChannelStore';
import { Loader2, X, Activity } from './Icons';

/// Format token number for display
function formatToken(n: number): string {
  if (n >= 1000000) return (n / 1000000).toFixed(1) + 'm';
  if (n >= 1000) return (n / 1000).toFixed(1) + 'k';
  return n.toString();
}

interface WorkspaceChatViewProps {
  /// Current task ID
  taskId: string;
  /// Close button callback (optional)
  onClose?: () => void;
  /// Available agents list (for TargetedInputBox)
  agents?: Agent[];
  /// Selected file path (for context in TargetedInputBox)
  selectedFilePath?: string | null;
  /// Current text selection in editor (for context in TargetedInputBox)
  currentSelection?: { text: string; startLine: number; endLine: number; byteOffset: number; byteCount: number } | null;
  /// Callback to toggle back to overview mode
  onToggleToOverview?: () => void;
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

export function WorkspaceChatView({
  taskId,
  onClose,
  agents,
  selectedFilePath,
  currentSelection,
  onToggleToOverview,
}: WorkspaceChatViewProps) {
  const { t } = useTranslation();
  const taskState = useTaskChannelStore((state) => state.taskStates[taskId] || DEFAULT_TASK_STATE);

  // Token stats state
  const [inputTokens, setInputTokens] = useState(0);
  const [outputTokens, setOutputTokens] = useState(0);

  // Default agent for context estimation
  const defaultAgentId = agents?.[0]?.id;

  // Fetch token stats on mount and when runs complete
  useEffect(() => {
    async function fetchTokenStats() {
      try {
        const result = await runsTokenStats(taskId);
        setInputTokens(result.input_tokens);
        setOutputTokens(result.output_tokens);
      } catch (e) {
        console.error('Failed to fetch token stats:', e);
      }
    }
    fetchTokenStats();
  }, [taskId, taskState.runIds.length]);

  // Collect and sort messages using useMemo
  const allMessages = useMemo(() => {
    const messages: ChatMessage[] = [];
    for (const runId of taskState.runIds) {
      const run = taskState.runs[runId];
      if (run?.messages) {
        for (const msg of run.messages) {
          // Enrich assistant messages with agent info
          if (msg.role === 'assistant' && run.agentName) {
            messages.push({
              ...msg,
              agentId: run.agentId,
              agentName: run.agentName,
              agentAvatar: run.agentAvatar,
            });
          } else {
            messages.push(msg);
          }
        }
      }
    }

    // Sort: placeholder (stream-*) goes last within same run
    return [...messages].sort((a, b) => {
      const aIsPlaceholder = a.id.startsWith('stream-');
      const bIsPlaceholder = b.id.startsWith('stream-');
      if (a.runId === b.runId) {
        if (aIsPlaceholder && !bIsPlaceholder) return 1;
        if (!aIsPlaceholder && bIsPlaceholder) return -1;
      }
      return a.timestamp - b.timestamp;
    });
  }, [taskState.runs, taskState.runIds]);

  // Count running agents
  const runningCount = taskState.runningRunIds.length;

  return (
    <div style={{ height: '100%', display: 'flex', flexDirection: 'column' }}>
      {/* Header */}
      <div style={{
        padding: 'var(--space-3) var(--space-4)',
        borderBottom: '1px solid var(--separator)',
        flexShrink: 0,
        background: 'var(--bg)',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
      }}>
        <div>
          <div style={{
            fontSize: 'var(--text-footnote)',
            fontWeight: 'var(--weight-medium)',
            color: 'var(--text-primary)',
            display: 'flex',
            alignItems: 'center',
            gap: 'var(--space-2)',
          }}>
            {t('taskDetail.workspaceChat')}
            {runningCount > 0 && (
              <span style={{
                fontSize: 'var(--text-caption2)',
                color: 'var(--system-blue)',
                display: 'flex',
                alignItems: 'center',
                gap: 'var(--space-1)',
              }}>
                <Loader2 size={12} className="animate-spin" />
                {t('taskDetail.agentsWorking', { count: runningCount })}
              </span>
            )}
            {(inputTokens > 0 || outputTokens > 0) && (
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
            {t('taskDetail.conversationsAllAgents', { count: allMessages.filter(m => m.role === 'user').length })}
          </div>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-2)' }}>
          {/* Toggle to overview button */}
          {onToggleToOverview && (
            <button
              onClick={onToggleToOverview}
              className="focus-ring"
              title={t('taskDetail.switchToOverview')}
              style={{
                padding: '4px 8px',
                border: '1px solid var(--separator)',
                background: 'transparent',
                borderRadius: 'var(--radius-sm)',
                cursor: 'pointer',
                color: 'var(--text-secondary)',
                fontSize: 'var(--text-caption2)',
                display: 'flex',
                alignItems: 'center',
                gap: 'var(--space-1)',
              }}
            >
              <Activity size={12} />
              {t('taskDetail.switchToOverview')}
            </button>
          )}
          {onClose && (
            <button
              onClick={onClose}
              className="focus-ring"
              title={t('taskDetail.close')}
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

      {/* History Status Bar - 显示历史上下文状态 */}
      <HistoryStatusBar
        taskId={taskId}
        defaultAgentId={defaultAgentId}
      />

      {/* Messages using MessageList */}
      <div style={{
        flex: 1,
        overflow: 'auto',
        padding: 'var(--space-4)',
        background: 'var(--bg-secondary)',
      }}>
        <MessageList
          messages={allMessages}
          agents={agents?.map(a => ({ id: a.id, name: a.name, avatar: a.avatar }))}
          taskId={taskId}
          mode="group_chat"
          loading={!taskState.historyLoaded}
          loadingText={t('taskDetail.loadingWorkspaceMessages')}
          emptyText={t('taskDetail.noMessages')}
          emptySubText={t('taskDetail.sendMessageToStart')}
          sortPlaceholdersLast={false}
        />
      </div>

      {/* TargetedInputBox */}
      {agents && agents.length > 0 && (
        <TargetedInputBox
          taskId={taskId}
          agents={agents}
          selectedAgent={null}
          selectedFilePath={selectedFilePath}
          currentSelection={currentSelection}
        />
      )}
    </div>
  );
}