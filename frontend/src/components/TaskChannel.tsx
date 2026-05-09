//! Task channel component - Run Feed 模式
//!
//! 显示 Run Feed（以 RUN 为粒度的执行记录）、WorkspaceChatView（工作群消息）、AgentChatPanel（单个 agent 聊天）或 RunProcessViewer（单个 RUN 详情）
//! 当 showInput=true 时，底部使用 TargetedInputBox
//! mode: 'overview' 显示 Run Feed, 'workspace' 显示 WorkspaceChatView, 'agent' 显示 AgentChatPanel, 'run_detail' 显示 RunProcessViewer

import { useState, useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { useTaskChannelStore } from '../store/taskChannelStore';
import type { RunFeedCard } from '../types/runFeed';
import type { Agent } from '../services/api';
import type { AgentInfo } from '../services/agentApi';
import type { RunState } from '../store/taskChannelStore';
import { runsList, runsTokenStats } from '../services/api';
import { TargetedInputBox } from './TargetedInputBox';
import { WorkspaceChatView } from './WorkspaceChatView';
import { AgentChatPanel } from './AgentChatPanel';
import { RunFeed } from './RunFeed';
import { RunProcessViewer } from './RunProcessViewer';
import { HistoryStatusBar } from './HistoryStatusBar';
import { Activity, Users, X } from './Icons';

export type TaskChannelMode = 'overview' | 'workspace' | 'agent' | 'run_detail';

/// Format token number (e.g., 1200 -> "1.2k")
function formatToken(n: number): string {
  if (n >= 1000000) return (n / 1000000).toFixed(1) + 'm';
  if (n >= 1000) return (n / 1000).toFixed(1) + 'k';
  return n.toString();
}

/// Format token usage display (e.g., "↑1.2k ↓800")
function formatTokenUsage(input: number, output: number): string {
  return `↑${formatToken(input)} ↓${formatToken(output)}`;
}

interface TaskChannelProps {
  /// Current task ID
  taskId: string;
  /// Available agents (for @mentions)
  agents: Agent[];
  /// Callback when run is selected
  onRunSelect: (runId: string) => void;
  /// Callback when file is selected
  onFileSelect?: (path: string) => void;
  /// Current text selection in file editor (for context)
  currentSelection?: { text: string; startLine: number; endLine: number; byteOffset: number; byteCount: number } | null;
  /// Currently selected file path in file tree
  selectedFilePath?: string | null;
  /// Currently selected agent (for default target or agent mode)
  selectedAgent?: AgentInfo | null;
  /// Currently selected run ID (for run_detail mode)
  selectedRunId?: string | null;
  /// Whether to show the input box (default: true)
  showInput?: boolean;
  /// View mode: 'overview' shows Run Feed, 'workspace' shows WorkspaceChatView, 'agent' shows AgentChatPanel, 'run_detail' shows RunProcessViewer
  mode?: TaskChannelMode;
  /// Callback when agent chat is closed (to return to overview)
  onCloseAgent?: () => void;
  /// Callback when channel mode is toggled (overview <-> workspace)
  onToggleChannelMode?: () => void;
  /// Callback when run detail is closed (to return to overview)
  onCloseRunDetail?: () => void;
}

/// Default empty task state (stable reference for zustand selector)
const DEFAULT_TASK_STATE = {
  runs: {} as Record<string, any>,
  runIds: [] as string[],
  runningRunIds: [] as string[],
  feedCards: [] as RunFeedCard[],
  feedCardsLoaded: false,
  historyLoaded: false,
  pendingQueue: [] as any[],
};

export function TaskChannel({ taskId, agents, onRunSelect, currentSelection, selectedFilePath, selectedAgent, selectedRunId, showInput = true, mode = 'overview', onCloseAgent, onToggleChannelMode, onCloseRunDetail }: TaskChannelProps) {
  const { t } = useTranslation();

  // All hooks must be called before any early returns
  const taskState = useTaskChannelStore((state) => state.taskStates[taskId] || DEFAULT_TASK_STATE);
  const loadHistoryRuns = useTaskChannelStore((state) => state.loadHistoryRuns);
  const setHistoryLoaded = useTaskChannelStore((state) => state.setHistoryLoaded);
  const removeFeedCard = useTaskChannelStore((state) => state.removeFeedCard);
  const updateFeedCard = useTaskChannelStore((state) => state.updateFeedCard);
  const setTaskTokens = useTaskChannelStore((state) => state.setTaskTokens);
  const [loadingHistory, setLoadingHistory] = useState(false);

  // Default agent for context estimation
  const defaultAgentId = agents[0]?.id;

  // Handle stop run - called after RunFeedCard successfully stopped
  const handleStopRun = (card: RunFeedCard) => {
    updateFeedCard(taskId, card.runId, { status: 'failed', error: t('taskDetail.userStopped') });
  };

  // Handle delete run - called after RunFeedCard successfully deleted
  const handleDeleteRun = (card: RunFeedCard) => {
    console.log('[TaskChannel] handleDeleteRun called for:', card.runId);
    console.log('[TaskChannel] taskId:', taskId);
    removeFeedCard(taskId, card.runId);
    console.log('[TaskChannel] removeFeedCard done');
  };

  // Load history runs on mount - wait for agents to be loaded first
  useEffect(() => {
    // Wait for agents to be available before loading history
    if (taskId && agents && agents.length > 0 && !taskState.historyLoaded && !loadingHistory) {
      setLoadingHistory(true);
      runsList({ task_id: taskId, count: 20 })
        .then((result) => {
          console.log('[TaskChannel] runsList result:', result);
          loadHistoryRuns(taskId, result.runs, agents);
        })
        .catch((e) => {
          // Don't log "WebSocket disconnected" errors - this is expected when connection closes
          if (!(e instanceof Error && e.message === 'WebSocket disconnected')) {
            console.error('Failed to load run history:', e);
          }
          setHistoryLoaded(taskId, true);
        })
        .finally(() => {
          setLoadingHistory(false);
        });
    }
  }, [taskId, agents, taskState.historyLoaded, loadingHistory]);

  // Fetch task-level token stats on mount
  useEffect(() => {
    async function fetchTokenStats() {
      try {
        const result = await runsTokenStats(taskId);
        setTaskTokens(taskId, result.input_tokens, result.output_tokens);
      } catch (e) {
        // Don't log "WebSocket disconnected" errors - this is expected when connection closes
        if (!(e instanceof Error && e.message === 'WebSocket disconnected')) {
          console.error('Failed to fetch token stats:', e);
        }
      }
    }
    fetchTokenStats();
  }, [taskId]);

  // 从 store 获取 token 统计（实时更新）
  const inputTokens = taskState.totalInputTokens;
  const outputTokens = taskState.totalOutputTokens;

  // Now we can do conditional rendering
  // If in workspace mode, render WorkspaceChatView instead
  if (mode === 'workspace') {
    return (
      <WorkspaceChatView
        taskId={taskId}
        agents={agents}
        selectedFilePath={selectedFilePath}
        currentSelection={currentSelection}
        onToggleToOverview={onToggleChannelMode}
      />
    );
  }

  // If in agent mode with a selected agent, render AgentChatPanel
  if (mode === 'agent' && selectedAgent) {
    return (
      <AgentChatPanel
        agent={selectedAgent}
        taskId={taskId}
        mode="task"
        showInput={true}
        onClose={onCloseAgent}
        agents={agents}
        selectedFilePath={selectedFilePath}
        currentSelection={currentSelection}
      />
    );
  }

  // If in run_detail mode with a selected run, render RunProcessViewer
  if (mode === 'run_detail' && selectedRunId) {
    const run = taskState?.runs[selectedRunId];

    return (
      <div style={{
        display: 'flex',
        flexDirection: 'column',
        height: '100%',
        background: 'var(--bg)',
      }}>
        {/* Header with close button */}
        <div style={{
          padding: 'var(--space-3) var(--space-4)',
          borderBottom: '1px solid var(--separator)',
          flexShrink: 0,
          background: 'var(--bg)',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
        }}>
          <div style={{
            fontSize: 'var(--text-footnote)',
            fontWeight: 'var(--weight-medium)',
            color: 'var(--text-primary)',
          }}>
            {t('taskDetail.runDetail')}
          </div>
          {onCloseRunDetail && (
            <button
              onClick={onCloseRunDetail}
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
        {/* RunProcessViewer */}
        <div style={{ flex: 1, overflow: 'hidden' }}>
          <RunProcessViewer
            run={run ? {
              runId: run.runId,
              agentId: run.agentId,
              agentName: run.agentName,
              agentAvatar: run.agentAvatar,
              status: run.status,
              startedAt: run.startedAt,
              completedAt: run.completedAt,
              messages: run.messages,
            } as RunState : undefined}
            runId={selectedRunId}
            taskId={taskId}
            agents={agents.map(a => ({ id: a.id, name: a.name, avatar: a.avatar }))}
          />
        </div>
      </div>
    );
  }

  // Below is the Run Feed (overview mode)

  return (
    <div style={{
      display: 'flex',
      flexDirection: 'column',
      height: '100%',
      background: 'var(--bg)',
    }}>
      {/* Header with mode label, toggle button, and Task token stats */}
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
            <Activity size={14} />
            {t('taskDetail.workingOverview')}
            {(inputTokens > 0 || outputTokens > 0) && (
              <span style={{
                fontSize: 'var(--text-caption2)',
                color: 'var(--text-tertiary)',
                marginLeft: 'var(--space-2)',
              }}>
                {formatTokenUsage(inputTokens, outputTokens)}
              </span>
            )}
          </div>
          <div style={{ fontSize: 'var(--text-caption2)', color: 'var(--text-tertiary)' }}>
            {taskState.runningRunIds.length > 0
              ? t('taskDetail.agentsWorking', { count: taskState.runningRunIds.length })
              : t('taskDetail.executionRecords', { count: taskState.feedCards.length })
            }
          </div>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-2)' }}>
          {/* Toggle button */}
          {onToggleChannelMode && (
            <button
              onClick={onToggleChannelMode}
              className="focus-ring"
              title={t('taskDetail.switchToWorkspace')}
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
              <Users size={12} />
              {t('taskDetail.switchToWorkspace')}
            </button>
          )}
        </div>
      </div>

      {/* History Status Bar - 显示历史上下文状态 */}
      <HistoryStatusBar
        taskId={taskId}
        defaultAgentId={defaultAgentId}
      />

      {/* Run Feed area */}
      <div style={{
        flex: 1,
        minHeight: 0,
        overflow: 'auto',
        padding: 'var(--space-4)',
        background: 'var(--bg-secondary)',
      }}>
        <RunFeed
          feedCards={taskState.feedCards}
          loading={!taskState.feedCardsLoaded}
          loadingText={t('taskDetail.loadingHistory')}
          emptyText={t('taskDetail.noExecutionRecords')}
          emptySubText={t('taskDetail.startWorkHint')}
          onCardClick={(card) => {
            onRunSelect(card.runId);
          }}
          onStop={handleStopRun}
          onDelete={handleDeleteRun}
        />
      </div>

      {/* Input area - use TargetedInputBox */}
      {showInput && (
        <TargetedInputBox
          taskId={taskId}
          agents={agents}
          selectedAgent={selectedAgent || null}
          selectedFilePath={selectedFilePath}
          currentSelection={currentSelection}
        />
      )}
    </div>
  );
}