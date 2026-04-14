//! Agent status bar component - shows all available agents with running status
//!
//! Can be placed at the top of the Detail View panel
//! Features:
//! - Shows running agents with stop button
//! - Shows queued count with expandable queue list and cancel button

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { Agent, QueueItem } from '../services/api';
import { useTaskChannelStore } from '../store/taskChannelStore';
import { runsStop, runsCancelQueued } from '../services/api';
import { StopCircle, Clock, X } from './Icons';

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
  /// Callback when agent is selected (click on agent button)
  onSelectAgent: (agentName: string) => void;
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

export function AgentStatusBar({ taskId, agents, onSelectAgent }: AgentStatusBarProps) {
  const { t } = useTranslation();
  const taskState = useTaskChannelStore((state) => state.taskStates[taskId] || DEFAULT_TASK_STATE);
  const removeQueueItem = useTaskChannelStore((state) => state.removeQueueItem);
  const [expandedQueue, setExpandedQueue] = useState<string | null>(null);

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

  // Get queue count for each agent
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
    </div>
  );
}