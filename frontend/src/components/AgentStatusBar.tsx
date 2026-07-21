//! Agent status bar component - shows all available agents with running status
//!
//! Can be placed at the top of the Detail View panel
//! Features:
//! - Shows running agents with stop button
//! - Shows queued count with expandable queue list and cancel button
//! - Shows external agents (initialized for current task) with dropdown menu
//! - Model selector dropdown for each agent (set default model)

import { useState, useEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import type { Agent, QueueItem } from '../services/api';
import type { ModelProvider } from '../types/settings';
import { useTaskChannelStore } from '../store/taskChannelStore';
import { runsStop, runsCancelQueued } from '../services/api';
import { externalAgentsList, subscribeExternalAgentCreated, subscribeExternalAgentInitialized, subscribeExternalAgentDeleted, subscribeExternalAgentQueueUpdated, type InitializedExternalAgent } from '../services/agentApi';
import { ExternalAgentMenu } from './ExternalAgentMenu';
import { ModelSelectorButton } from './ModelSelectorButton';
import { StopCircle, Clock, X, ChevronDown, RefreshCw } from './Icons';

/// Active agent item for status bar
interface ActiveAgentItem {
  agentId: string;
  agentName: string;
  summary: string;
  status: 'running' | 'active';
  runId: string;
}

interface AgentStatusBarProps {
  /// Current task ID
  taskId: string;
  /// All available agents
  agents: Agent[];
  /// All model providers from settings (for model selector)
  modelProviders?: Record<string, ModelProvider>;
  /// Global default model
  globalDefaultModel?: string;
  /// Callback when agent is selected (click on agent button)
  onSelectAgent: (agentName: string) => void;
  /// Callback when agent model is updated
  onAgentModelUpdated?: (agent: Agent) => void;
  /// 刷新本地 claude/codex session 并挂为 external_agent（「刷新本地智能体」按钮）
  onScanLocalAgents?: () => void;
}

/// Default empty task state
const DEFAULT_TASK_STATE = {
  runs: {} as Record<string, any>,
  runIds: [] as string[],
  runningRunIds: [] as string[],
  activities: [] as any[],
  historyLoaded: false,
  pendingQueue: [] as any[],
  agentQueues: {} as Record<string, { items: QueueItem[]; updatedAt: number }>,
};

export function AgentStatusBar({ taskId, agents, modelProviders, globalDefaultModel, onSelectAgent, onAgentModelUpdated, onScanLocalAgents }: AgentStatusBarProps) {
  const { t } = useTranslation();
  const taskState = useTaskChannelStore((state) => state.taskStates[taskId] || DEFAULT_TASK_STATE);
  const removeQueueItem = useTaskChannelStore((state) => state.removeQueueItem);
  const [expandedQueue, setExpandedQueue] = useState<string | null>(null);
  const [externalAgents, setExternalAgents] = useState<InitializedExternalAgent[]>([]);
  // External agent menu state
  const [menuOpen, setMenuOpen] = useState<string | null>(null);
  const [menuPosition, setMenuPosition] = useState<{ x: number; y: number }>({ x: 0, y: 0 });
  const menuButtonRefs = useRef<Record<string, HTMLButtonElement | null>>({});

  // Load external agents on mount and when taskId changes
  useEffect(() => {
    externalAgentsList(taskId)
      .then(setExternalAgents)
      .catch((e) => {
        // Don't log "WebSocket disconnected" errors - this is expected when connection closes
        if (!(e instanceof Error && e.message === 'WebSocket disconnected')) {
          console.error('Failed to load external agents:', e);
        }
        setExternalAgents([]);
      });
  }, [taskId]);

  // Subscribe to external_agent events to refresh list
  useEffect(() => {
    // Subscribe to created/initialized/deleted events - 直接使用推送的 agents 列表
    const unsubCreated = subscribeExternalAgentCreated((event) => {
      console.log('[AgentStatusBar] external_agent_created event:', event);
      if (event.agents) {
        setExternalAgents(event.agents);
      }
    });

    const unsubInitialized = subscribeExternalAgentInitialized((event) => {
      console.log('[AgentStatusBar] external_agent_initialized event:', event);
      if (event.agents) {
        setExternalAgents(event.agents);
      }
    });

    const unsubDeleted = subscribeExternalAgentDeleted((event) => {
      console.log('[AgentStatusBar] external_agent_deleted event:', event);
      if (event.agents) {
        setExternalAgents(event.agents);
      }
    });

    const unsubQueueUpdated = subscribeExternalAgentQueueUpdated((event) => {
      console.log('[AgentStatusBar] external_agent_queue_updated event:', event);
      if (event.agents) {
        setExternalAgents(event.agents);
      }
    });

    return () => {
      unsubCreated();
      unsubInitialized();
      unsubDeleted();
      unsubQueueUpdated();
    };
  }, [taskId]);

  // Close menu when clicking outside
  useEffect(() => {
    if (!menuOpen) return;

    function handleClickOutside(e: MouseEvent) {
      const target = e.target as HTMLElement;
      // Check if click is outside menu and menu button
      if (menuOpen) {
        const menuButton = menuButtonRefs.current[menuOpen];
        if (menuButton && !menuButton.contains(target) && !target.closest('.external-agent-menu')) {
          setMenuOpen(null);
        }
      }
    }

    document.addEventListener('click', handleClickOutside);
    return () => document.removeEventListener('click', handleClickOutside);
  }, [menuOpen]);

  // Toggle menu for external agent
  function toggleMenu(agentId: string, event: React.MouseEvent<HTMLButtonElement>) {
    const button = event.currentTarget;
    const rect = button.getBoundingClientRect();

    // Calculate menu width (estimated: 160px minimum)
    const menuWidth = 180;
    const menuHeight = 200;

    // Adjust position to stay within viewport
    let x = rect.left;
    let y = rect.bottom + 4;

    // Check right boundary
    if (x + menuWidth > window.innerWidth) {
      x = window.innerWidth - menuWidth - 8;
    }

    // Check bottom boundary
    if (y + menuHeight > window.innerHeight) {
      y = rect.top - menuHeight - 4;
    }

    // Ensure minimum left position
    if (x < 8) {
      x = 8;
    }

    if (menuOpen === agentId) {
      setMenuOpen(null);
    } else {
      setMenuOpen(agentId);
      setMenuPosition({ x, y });
      menuButtonRefs.current[agentId] = button;
    }
  }

  // Build active agents list from running runs
  const activeAgents: ActiveAgentItem[] = taskState.runningRunIds
    .map(runId => {
      const run = taskState.runs[runId];
      if (!run) return null;
      const summary = run.userPrompt
        ? run.userPrompt.slice(0, 20) + (run.userPrompt.length > 20 ? '...' : '')
        : t('agentStatus.working');
      return {
        agentId: run.agentId,
        agentName: run.agentName,
        summary,
        status: 'running' as const,
        runId: run.runId,
      };
    })
    .filter((a): a is NonNullable<typeof a> => a !== null);

  // Build maps for quick lookup
  const runningAgentNames = new Set(activeAgents.map(a => a.agentName));
  const runningAgentByAgentName = new Map(activeAgents.map(a => [a.agentName, a]));

  // Get queue count for each agent (internal agents only)
  const getQueueCount = (agentId: string): number => {
    return taskState.agentQueues[agentId]?.items.length || 0;
  };

  const getQueueItems = (agentId: string): QueueItem[] => {
    return taskState.agentQueues[agentId]?.items || [];
  };

  // Handle stop run
  async function handleStop(runId: string) {
    const confirmed = window.confirm(t('agentStatus.confirmStopRun'));
    if (!confirmed) return;

    try {
      await runsStop(runId);
    } catch (e) {
      console.error('Failed to stop run:', e);
      alert(t('agentStatus.stopFailed'));
    }
  }

  // Handle cancel queued item
  async function handleCancelQueued(queueId: string) {
    try {
      await runsCancelQueued(queueId);
      removeQueueItem(taskId, queueId);
    } catch (e) {
      console.error('Failed to cancel queued item:', e);
      alert(t('agentStatus.cancelFailed'));
    }
  }

  // Toggle queue expansion
  function toggleQueueExpand(agentId: string) {
    setExpandedQueue(expandedQueue === agentId ? null : agentId);
  }

  return (
    <div style={{
      display: 'flex',
      alignItems: 'flex-start',
      gap: 'var(--space-2)',
      flexWrap: 'wrap',
    }}>
      {/* Internal Agents */}
      <span style={{ fontSize: 'var(--text-caption2)', color: 'var(--text-tertiary)' }}>{t('agentStatus.availableAgents')}</span>
      {agents.map((agent) => {
        const isRunning = runningAgentNames.has(agent.name);
        const activeAgent = runningAgentByAgentName.get(agent.name);
        const queueCount = getQueueCount(agent.id);
        const queueItems = getQueueItems(agent.id);
        const isExpanded = expandedQueue === agent.id;

        return (
          <div key={agent.id} style={{ display: 'flex', flexDirection: 'column', gap: 'var(--space-1)' }}>
            <span style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-1)' }}>
              <button
                onClick={() => onSelectAgent(agent.name)}
                className="focus-ring"
                style={{
                  padding: '2px 6px',
                  border: isRunning ? '1px solid var(--system-red)' : '1px solid var(--separator)',
                  background: isRunning ? 'rgba(255, 77, 79, 0.1)' : 'transparent',
                  cursor: 'pointer',
                  color: isRunning ? 'var(--system-red)' : 'var(--system-blue)',
                  fontWeight: 'var(--weight-medium)',
                  fontSize: 'var(--text-caption2)',
                  borderRadius: 'var(--radius-sm)',
                }}
              >
                @{agent.name}
                {isRunning && ` (${t('agentStatus.working')})`}
              </button>
              {/* Model selector dropdown */}
              <ModelSelectorButton
                agent={agent}
                modelProviders={modelProviders || {}}
                globalDefaultModel={globalDefaultModel}
                onModelUpdated={onAgentModelUpdated}
                size={10}
              />
              {/* Queue count badge */}
              {queueCount > 0 && (
                <button
                  onClick={() => toggleQueueExpand(agent.id)}
                  className="focus-ring"
                  title={t('agentStatus.viewQueue')}
                  style={{
                    padding: '1px 4px',
                    border: '1px solid var(--system-orange)',
                    background: 'rgba(250, 173, 20, 0.1)',
                    cursor: 'pointer',
                    color: 'var(--system-orange)',
                    fontSize: 'var(--text-caption2)',
                    borderRadius: 'var(--radius-sm)',
                    display: 'flex',
                    alignItems: 'center',
                    gap: 2,
                  }}
                >
                  <Clock size={10} />
                  {queueCount}
                </button>
              )}
              {/* Stop button for running agent */}
              {isRunning && activeAgent && (
                <button
                  onClick={() => handleStop(activeAgent.runId)}
                  title={t('agentStatus.stop')}
                  className="focus-ring"
                  style={{
                    padding: '1px 4px',
                    border: '1px solid var(--system-red)',
                    background: 'transparent',
                    cursor: 'pointer',
                    color: 'var(--system-red)',
                    fontSize: 'var(--text-caption2)',
                    borderRadius: 'var(--radius-sm)',
                    display: 'flex',
                    alignItems: 'center',
                  }}
                >
                  <StopCircle size={10} />
                </button>
              )}
            </span>
            {/* Expandable queue list */}
            {isExpanded && queueItems.length > 0 && (
              <div style={{
                marginLeft: 'var(--space-2)',
                padding: 'var(--space-1) var(--space-2)',
                background: 'var(--bg-secondary)',
                borderRadius: 'var(--radius-sm)',
                border: '1px solid var(--separator)',
                fontSize: 'var(--text-caption2)',
                maxWidth: 300,
              }}>
                <div style={{ color: 'var(--text-tertiary)', marginBottom: 'var(--space-1)' }}>
                  {t('agentStatus.queuedMessages', { count: queueItems.length })}
                </div>
                {queueItems.map((item, index) => (
                  <div key={item.queue_id} style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: 'var(--space-1)',
                    padding: '2px 0',
                    borderBottom: index < queueItems.length - 1 ? '1px solid var(--separator)' : 'none',
                  }}>
                    <span style={{
                      color: 'var(--text-secondary)',
                      flex: 1,
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      whiteSpace: 'nowrap',
                    }}>
                      {index + 1}. {item.prompt_summary || t('agentStatus.noSummary')}
                    </span>
                    <button
                      onClick={() => handleCancelQueued(item.queue_id)}
                      title={t('agentStatus.cancel')}
                      className="focus-ring"
                      style={{
                        padding: '1px 2px',
                        border: 'none',
                        background: 'transparent',
                        cursor: 'pointer',
                        color: 'var(--text-tertiary)',
                        fontSize: 'var(--text-caption2)',
                        display: 'flex',
                        alignItems: 'center',
                      }}
                    >
                      <X size={10} />
                    </button>
                  </div>
                ))}
              </div>
            )}
          </div>
        );
      })}

      {/* External Agents */}
      {/* External Agents 标签 + 刷新本地智能体（总是显示：刷新后才产生 external agent） */}
      <span style={{
        fontSize: 'var(--text-caption2)',
        color: 'var(--text-tertiary)',
        marginLeft: 'var(--space-2)',
        paddingLeft: 'var(--space-2)',
        borderLeft: '1px solid var(--separator)',
      }}>
        {t('agentStatus.externalAgents')}
      </span>
      {onScanLocalAgents && (
        <button
          onClick={onScanLocalAgents}
          className="focus-ring"
          title={t('taskDetail.scanLocal')}
          onMouseEnter={(e) => { e.currentTarget.style.background = 'var(--fill-tertiary)'; }}
          onMouseLeave={(e) => { e.currentTarget.style.background = 'transparent'; }}
          style={{
            padding: '2px 4px',
            border: '1px solid var(--separator)',
            background: 'transparent',
            cursor: 'pointer',
            color: 'var(--text-secondary)',
            borderRadius: 'var(--radius-sm)',
            display: 'flex',
            alignItems: 'center',
            flexShrink: 0,
            transition: 'background 0.15s ease',
          }}
        >
          <RefreshCw size={11} />
        </button>
      )}
      {externalAgents.length > 0 && (
        <>
          {externalAgents.map((extAgent) => {
            // 外部智能体运行状态优先从 taskState.runningRunIds 查找（实时更新）
            // 如果 taskState 中有该 agent 的运行 run，则认为正在运行
            const activeAgent = activeAgents.find(a => a.agentId === extAgent.agent_id);
            const isRunningFromTaskState = !!activeAgent;
            // API 返回的 is_running 作为 fallback（可能有延迟）
            const isRunning = isRunningFromTaskState || extAgent.is_running;
            const queueCount = extAgent.queue_length;
            const queueItems = extAgent.queue_items;
            return (
              <div key={extAgent.agent_id} style={{ display: 'flex', flexDirection: 'column', gap: 'var(--space-1)' }}>
                <span style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-1)' }}>
                  <button
                    onClick={() => onSelectAgent(extAgent.agent_id)}
                    className="focus-ring"
                    title={extAgent.last_run_summary || ''}
                    style={{
                      padding: '2px 6px',
                      border: isRunning || extAgent.status === 'init_failed' || extAgent.status === 'context_full'
                        ? '1px solid var(--system-red)'
                        : '1px solid var(--separator)',
                      background: isRunning || extAgent.status === 'init_failed' || extAgent.status === 'context_full'
                        ? 'rgba(255, 77, 79, 0.1)'
                        : 'transparent',
                      cursor: 'pointer',
                      color: isRunning || extAgent.status === 'init_failed' || extAgent.status === 'context_full'
                        ? 'var(--system-red)'
                        : extAgent.status === 'uninitialized'
                          ? 'var(--text-tertiary)'
                          : 'var(--system-green)',
                      fontWeight: 'var(--weight-medium)',
                      fontSize: 'var(--text-caption2)',
                      borderRadius: 'var(--radius-sm)',
                    }}
                  >
                    @{extAgent.agent_id}
                    {isRunning && ` (${t('agentStatus.working')})`}
                    {!isRunning && extAgent.status === 'uninitialized' && ` (${t('agentStatus.needsInit')})`}
                    {!isRunning && extAgent.status === 'init_failed' && ` (${t('agentStatus.initFailed')})`}
                    {!isRunning && extAgent.status === 'context_full' && ` (${t('agentStatus.contextFull')})`}
                  </button>
                  {/* Queue count badge */}
                  {queueCount > 0 && (
                    <button
                      onClick={() => toggleQueueExpand(extAgent.agent_id)}
                      className="focus-ring"
                      title={t('agentStatus.viewQueue')}
                      style={{
                        padding: '1px 4px',
                        border: '1px solid var(--system-orange)',
                        background: 'rgba(250, 173, 20, 0.1)',
                        cursor: 'pointer',
                        color: 'var(--system-orange)',
                        fontSize: 'var(--text-caption2)',
                        borderRadius: 'var(--radius-sm)',
                        display: 'flex',
                        alignItems: 'center',
                        gap: 2,
                      }}
                    >
                      <Clock size={10} />
                      {queueCount}
                    </button>
                  )}
                  {/* Stop button for running external agent */}
                  {isRunning && activeAgent && (
                    <button
                      onClick={() => handleStop(activeAgent.runId)}
                      title={t('agentStatus.stop')}
                      className="focus-ring"
                      style={{
                        padding: '1px 4px',
                        border: '1px solid var(--system-red)',
                        background: 'transparent',
                        cursor: 'pointer',
                        color: 'var(--system-red)',
                        fontSize: 'var(--text-caption2)',
                        borderRadius: 'var(--radius-sm)',
                        display: 'flex',
                        alignItems: 'center',
                      }}
                    >
                      <StopCircle size={10} />
                    </button>
                  )}
                  {/* Dropdown menu button */}
                  <button
                    onClick={(e) => toggleMenu(extAgent.agent_id, e)}
                    ref={(el) => { menuButtonRefs.current[extAgent.agent_id] = el; }}
                    title={t('agentStatus.viewActions')}
                    className="focus-ring"
                    style={{
                      padding: '1px 4px',
                      border: menuOpen === extAgent.agent_id ? '1px solid var(--system-blue)' : '1px solid var(--separator)',
                      background: menuOpen === extAgent.agent_id ? 'rgba(0, 122, 255, 0.1)' : 'transparent',
                      cursor: 'pointer',
                      color: menuOpen === extAgent.agent_id ? 'var(--system-blue)' : 'var(--text-tertiary)',
                      fontSize: 'var(--text-caption2)',
                      borderRadius: 'var(--radius-sm)',
                      display: 'flex',
                      alignItems: 'center',
                    }}
                  >
                    <ChevronDown size={10} />
                  </button>
                </span>
                {/* External agent menu */}
                {menuOpen === extAgent.agent_id && (
                  <ExternalAgentMenu
                    agent={extAgent}
                    taskId={taskId}
                    position={menuPosition}
                    onClose={() => setMenuOpen(null)}
                    onSelectAgent={onSelectAgent}
                  />
                )}
                {/* Expandable queue list */}
                {expandedQueue === extAgent.agent_id && queueItems.length > 0 && (
                  <div style={{
                    marginLeft: 'var(--space-2)',
                    padding: 'var(--space-1) var(--space-2)',
                    background: 'var(--bg-secondary)',
                    borderRadius: 'var(--radius-sm)',
                    border: '1px solid var(--separator)',
                    fontSize: 'var(--text-caption2)',
                    maxWidth: 300,
                  }}>
                    <div style={{ color: 'var(--text-tertiary)', marginBottom: 'var(--space-1)' }}>
                      {t('agentStatus.queuedMessages', { count: queueItems.length })}
                    </div>
                    {queueItems.map((item, index) => (
                      <div key={item.request_id} style={{
                        display: 'flex',
                        alignItems: 'center',
                        gap: 'var(--space-1)',
                        padding: '2px 0',
                        borderBottom: index < queueItems.length - 1 ? '1px solid var(--separator)' : 'none',
                      }}>
                        <span style={{
                          color: 'var(--text-secondary)',
                          flex: 1,
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}>
                          {index + 1}. [{item.command}] {item.prompt_summary || t('agentStatus.noSummary')}
                        </span>
                        <button
                          onClick={() => handleCancelQueued(item.request_id)}
                          title={t('agentStatus.cancel')}
                          className="focus-ring"
                          style={{
                            padding: '1px 2px',
                            border: 'none',
                            background: 'transparent',
                            cursor: 'pointer',
                            color: 'var(--text-tertiary)',
                            fontSize: 'var(--text-caption2)',
                            display: 'flex',
                            alignItems: 'center',
                          }}
                        >
                          <X size={10} />
                        </button>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            );
          })}
        </>
      )}
    </div>
  );
}