//! Task channel component - Run Feed 模式
//!
//! 显示 Run Feed（以 RUN 为粒度的执行记录）、WorkspaceChatView（工作群消息）、AgentChatPanel（单个 agent 聊天）或 RunProcessViewer（单个 RUN 详情）
//! 当 showInput=true 时，底部使用 TargetedInputBox
//! mode: 'overview' 显示 Run Feed, 'workspace' 显示 WorkspaceChatView, 'agent' 显示 AgentChatPanel, 'run_detail' 显示 RunProcessViewer

import { useState, useEffect, useLayoutEffect, useRef } from 'react';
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
import { Activity, Users, X, Loader2, ChevronLeft } from './Icons';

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
  /// Whether to hide the header (when external header is used)
  hideHeader?: boolean;
  /// Callback when channel is collapsed
  onCollapse?: () => void;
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
  totalRunsCount: 0,
  historyOffset: 0,
  hasMoreHistory: false,
};

export function TaskChannel({ taskId, agents, onRunSelect, currentSelection, selectedFilePath, selectedAgent, selectedRunId, showInput = true, mode = 'overview', onCloseAgent, onToggleChannelMode, onCloseRunDetail, hideHeader = false, onCollapse }: TaskChannelProps) {
  const { t } = useTranslation();

  // All hooks must be called before any early returns
  const taskState = useTaskChannelStore((state) => state.taskStates[taskId] || DEFAULT_TASK_STATE);
  const loadHistoryRuns = useTaskChannelStore((state) => state.loadHistoryRuns);
  const appendHistoryRuns = useTaskChannelStore((state) => state.appendHistoryRuns);
  const setHistoryLoaded = useTaskChannelStore((state) => state.setHistoryLoaded);
  const removeFeedCard = useTaskChannelStore((state) => state.removeFeedCard);
  const updateFeedCard = useTaskChannelStore((state) => state.updateFeedCard);
  const setTaskTokens = useTaskChannelStore((state) => state.setTaskTokens);
  const [loadingHistory, setLoadingHistory] = useState(false);
  const [loadingMore, setLoadingMore] = useState(false);
  const [loadingTriggered, setLoadingTriggered] = useState(false);

  // Scroll refs for each mode
  const overviewScrollRef = useRef<HTMLDivElement>(null);
  const workspaceScrollRef = useRef<HTMLDivElement>(null);
  const runDetailScrollRef = useRef<HTMLDivElement>(null);
  // Track previous scroll position when loading more
  const prevScrollHeightRef = useRef<number>(0);
  // Track which mode triggered the load (to adjust scroll for that mode)
  const loadTriggeredModeRef = useRef<'overview' | 'workspace' | null>(null);
  // Track initial scroll for each mode
  const initialScrollDoneRef = useRef<Record<string, boolean>>({
    overview: false,
    workspace: false,
    run_detail: false,
  });

  // Initial scroll to bottom when content is loaded
  useEffect(() => {
    // Skip agent mode (handled by AgentChatPanel's MessageList)
    if (mode === 'agent') return;

    const activeMode = mode as 'overview' | 'workspace' | 'run_detail';
    const scrollRefMap: Record<'overview' | 'workspace' | 'run_detail', React.RefObject<HTMLDivElement | null>> = {
      overview: overviewScrollRef,
      workspace: workspaceScrollRef,
      run_detail: runDetailScrollRef,
    };

    const isReady: Record<'overview' | 'workspace' | 'run_detail', boolean> = {
      overview: taskState.feedCardsLoaded,
      workspace: mode === 'workspace',
      run_detail: Boolean(mode === 'run_detail' && selectedRunId && (taskState?.runs[selectedRunId]?.messages?.length ?? 0) > 0),
    };

    // Scroll current active mode to bottom if not done yet
    const ref = scrollRefMap[activeMode];
    if (ref?.current && isReady[activeMode] && !initialScrollDoneRef.current[activeMode]) {
      ref.current.scrollTop = ref.current.scrollHeight;
      initialScrollDoneRef.current[activeMode] = true;
    }
  }, [mode as TaskChannelMode, taskState.feedCardsLoaded, selectedRunId ?? '', taskState?.runs[selectedRunId ?? '']?.messages?.length ?? 0]);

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

  // Handle load more history runs
  const handleLoadMore = () => {
    if (!taskState.hasMoreHistory || loadingMore || loadingHistory) return;

    console.log('[TaskChannel] handleLoadMore triggered');
    // Note: scroll height is recorded in handleScroll before calling this

    setLoadingMore(true);
    const offset = taskState.historyOffset;
    runsList({ task_id: taskId, offset, count: 20 })
      .then((result) => {
        console.log('[TaskChannel] load more result:', result);
        appendHistoryRuns(taskId, result.runs, agents, result.total);
      })
      .catch((e) => {
        if (!(e instanceof Error && e.message === 'WebSocket disconnected')) {
          console.error('Failed to load more runs:', e);
        }
      })
      .finally(() => {
        setLoadingMore(false);
      });
  };

  // Handle scroll event for load more (works for overview and workspace modes)
  const handleScroll = (e: React.UIEvent<HTMLDivElement>) => {
    // Skip agent and run_detail modes (no load more needed)
    if (mode === 'agent' || mode === 'run_detail') return;

    const container = e.currentTarget;
    const scrollTop = container.scrollTop;
    const scrollHeight = container.scrollHeight;
    const clientHeight = container.clientHeight;

    console.log('[TaskChannel] scroll event:', {
      mode,
      scrollTop,
      scrollHeight,
      clientHeight,
      hasMoreHistory: taskState.hasMoreHistory,
      loadingMore,
      loadingTriggered,
    });

    if (scrollHeight <= clientHeight) {
      return;
    }

    // Simple detection: near top and not already loading
    if (scrollTop < 100 && taskState.hasMoreHistory && !loadingMore && !loadingTriggered) {
      console.log('[TaskChannel] triggering load more, scrollTop:', scrollTop, 'mode:', mode);
      console.log('[TaskChannel] recording scroll height:', container.scrollHeight);
      setLoadingTriggered(true);

      // Record scroll height before loading - use the actual container from the event
      prevScrollHeightRef.current = container.scrollHeight;
      // Also record which mode triggered this load
      loadTriggeredModeRef.current = mode as 'overview' | 'workspace';

      handleLoadMore();
    }
  };

  // Reset loadingTriggered when loadingMore changes
  // Use useLayoutEffect to adjust scroll position BEFORE browser paints
  useLayoutEffect(() => {
    if (!loadingMore) {
      setLoadingTriggered(false);

      // After loading more, adjust scroll position to maintain visual position
      // Use the mode that triggered the load, not the current active mode
      const triggeredMode = loadTriggeredModeRef.current;
      if (!triggeredMode) return;

      const containerMap = {
        overview: overviewScrollRef.current,
        workspace: workspaceScrollRef.current,
      };

      const container = containerMap[triggeredMode];
      if (container && prevScrollHeightRef.current > 0) {
        const newScrollHeight = container.scrollHeight;
        const addedHeight = newScrollHeight - prevScrollHeightRef.current;
        console.log('[TaskChannel] adjusting scroll:', {
          triggeredMode,
          activeMode: mode,
          addedHeight,
          prevScrollHeight: prevScrollHeightRef.current,
          newScrollHeight,
          oldScrollTop: container.scrollTop,
          newScrollTop: container.scrollTop + addedHeight,
        });
        // Adjust scrollTop to account for added content at top
        container.scrollTop = container.scrollTop + addedHeight;
        prevScrollHeightRef.current = 0;
        loadTriggeredModeRef.current = null;
      }
    }
  }, [loadingMore, mode]);

  // Load history runs on mount - wait for agents to be loaded first
  useEffect(() => {
    // Wait for agents to be available before loading history
    if (taskId && agents && agents.length > 0 && !taskState.historyLoaded && !loadingHistory) {
      setLoadingHistory(true);
      runsList({ task_id: taskId, count: 20 })
        .then((result) => {
          console.log('[TaskChannel] runsList result:', result);
          loadHistoryRuns(taskId, result.runs, agents, result.total);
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

  // Render all views simultaneously, use display:none to toggle
  // This preserves scroll position for each view
  return (
    <div style={{
      height: '100%',
      position: 'relative',
    }}>
      {/* Overview mode */}
      <div style={{
        display: mode === 'overview' ? 'flex' : 'none',
        flexDirection: 'column',
        height: '100%',
        background: 'var(--bg)',
      }}>
      {/* Header with mode label, toggle button, and Task token stats */}
      {!hideHeader && (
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
                : taskState.hasMoreHistory
                  ? `${taskState.totalRunsCount} 条执行记录（已加载 ${taskState.feedCards.length} 条）`
                  : `${taskState.totalRunsCount} 条执行记录（已全部加载）`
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
          {/* Collapse button */}
          {onCollapse && (
            <button
              onClick={onCollapse}
              title={t('taskDetail.collapseChannel') || '收起'}
              style={{
                width: '20px',
                height: '20px',
                padding: 0,
                border: '1px solid var(--separator)',
                background: 'var(--fill-secondary)',
                cursor: 'pointer',
                color: 'var(--text-tertiary)',
                borderRadius: '3px',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              <ChevronLeft size={10} />
            </button>
          )}
        </div>
      </div>
      )}

      {/* History Status Bar - 显示历史上下文状态 */}
      <HistoryStatusBar
        taskId={taskId}
        defaultAgentId={defaultAgentId}
      />

      {/* Run Feed area */}
      <div
        ref={overviewScrollRef}
        onScroll={handleScroll}
        style={{
          flex: 1,
          minHeight: 0,
          overflow: 'auto',
          padding: 'var(--space-4)',
          background: 'var(--bg-secondary)',
        }}
      >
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
          hasMore={taskState.hasMoreHistory}
          loadingMore={loadingMore}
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

      {/* Workspace mode */}
      <div style={{
        display: mode === 'workspace' ? 'flex' : 'none',
        flexDirection: 'column',
        height: '100%',
        background: 'var(--bg)',
      }}>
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
              <Users size={14} />
              {t('taskDetail.workspaceChat')}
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
                : taskState.hasMoreHistory
                  ? `${taskState.totalRunsCount} 条执行记录（已加载 ${taskState.feedCards.length} 条）`
                  : `${taskState.totalRunsCount} 条执行记录（已全部加载）`
              }
            </div>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-2)' }}>
            {onToggleChannelMode && (
              <button
                onClick={onToggleChannelMode}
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
          </div>
        </div>

        {/* History Status Bar */}
        <HistoryStatusBar
          taskId={taskId}
          defaultAgentId={defaultAgentId}
        />

        {/* Workspace messages */}
        <div
          ref={workspaceScrollRef}
          onScroll={handleScroll}
          style={{
            flex: 1,
            minHeight: 0,
            overflow: 'auto',
            padding: 'var(--space-4)',
            background: 'var(--bg-secondary)',
          }}
        >
          {/* Load more indicator */}
          {taskState.hasMoreHistory && (
            <div style={{
              display: 'flex',
              justifyContent: 'center',
              padding: 'var(--space-2)',
              color: 'var(--text-tertiary)',
            }}>
              {loadingMore ? (
                <Loader2 size={16} className="animate-spin" />
              ) : (
                <span style={{ fontSize: 'var(--text-caption2)' }}>
                  ↑ 向上滚动加载更多
                </span>
              )}
            </div>
          )}
          <WorkspaceChatView
            taskId={taskId}
            agents={agents}
          />
        </div>

        {/* Input area */}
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

      {/* Agent mode - only render when selectedAgent exists to avoid null access */}
      {(mode === 'agent' && selectedAgent) && (
        <div style={{
          display: 'flex',
          flexDirection: 'column',
          height: '100%',
        }}>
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
        </div>
      )}

      {/* Run detail mode */}
      <div style={{
        display: mode === 'run_detail' && selectedRunId ? 'flex' : 'none',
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
        <div
          ref={runDetailScrollRef}
          style={{ flex: 1, overflow: 'auto' }}
        >
          <RunProcessViewer
            run={taskState?.runs[selectedRunId!] ? {
              runId: taskState.runs[selectedRunId!].runId,
              agentId: taskState.runs[selectedRunId!].agentId,
              agentName: taskState.runs[selectedRunId!].agentName,
              agentAvatar: taskState.runs[selectedRunId!].agentAvatar,
              status: taskState.runs[selectedRunId!].status,
              startedAt: taskState.runs[selectedRunId!].startedAt,
              completedAt: taskState.runs[selectedRunId!].completedAt,
              messages: taskState.runs[selectedRunId!].messages,
            } as RunState : undefined}
            runId={selectedRunId!}
            taskId={taskId}
            agents={agents.map(a => ({ id: a.id, name: a.name, avatar: a.avatar }))}
          />
        </div>
      </div>
    </div>
  );
}