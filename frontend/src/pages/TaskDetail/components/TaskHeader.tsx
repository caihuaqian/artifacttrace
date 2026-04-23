//! TaskHeader component - shows task info at top with back button and agent status bar

import { FolderIcon, ArrowLeft } from '../../../components/Icons';
import { STATUS_COLORS } from '../constants';
import type { Task } from '../../../services/api';

interface TaskHeaderProps {
  task: Task | null;
  isRunning: boolean;
  activeAgentCount: number;
  onBack: () => void;
  agentStatusBar?: React.ReactNode;
  toolOutputStatusBar?: React.ReactNode;
  t: (key: string, options?: any) => string;
}

export function TaskHeader({ task, isRunning, activeAgentCount, onBack, agentStatusBar, toolOutputStatusBar, t }: TaskHeaderProps) {
  if (!task) return null;

  return (
    <div style={{
      padding: 'var(--space-3) var(--space-4)',
      borderBottom: '1px solid var(--separator)',
      display: 'flex',
      alignItems: 'center',
      justifyContent: 'space-between',
      flexShrink: 0,
      background: 'var(--bg)',
    }}>
      {/* Left: Back button + Task info */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-3)' }}>
        <button
          onClick={onBack}
          className="focus-ring"
          style={{
            padding: 'var(--space-1)',
            border: 'none',
            background: 'transparent',
            cursor: 'pointer',
            color: 'var(--text-secondary)',
            display: 'flex',
            alignItems: 'center',
          }}
        >
          <ArrowLeft size={18} />
        </button>
        <FolderIcon size={18} style={{ color: 'var(--text-tertiary)' }} />
        <div>
          <div style={{
            fontSize: 'var(--text-footnote)',
            fontWeight: 'var(--weight-semibold)',
            color: 'var(--text-primary)',
          }}>
            {task.title || task.id}
          </div>
          <div style={{
            fontSize: 'var(--text-caption2)',
            color: 'var(--text-tertiary)',
            display: 'flex',
            alignItems: 'center',
            gap: 'var(--space-2)',
          }}>
            <span style={{ display: 'flex', alignItems: 'center', gap: 3 }}>
              <span style={{
                width: 5,
                height: 5,
                borderRadius: '50%',
                background: isRunning ? 'var(--system-blue)' : STATUS_COLORS[task.status] || 'var(--text-tertiary)',
              }} />
              {isRunning ? 'running' : task.status || 'idle'}
            </span>
            {activeAgentCount > 0 && (
              <span style={{ color: 'var(--system-blue)' }}>
                {t('taskDetail.agentActive', { count: activeAgentCount })}
              </span>
            )}
          </div>
        </div>
      </div>

      {/* Right: Agent status bar + Tool output status bar */}
      <div style={{ display: 'flex', alignItems: 'flex-start', gap: 'var(--space-2)' }}>
        {toolOutputStatusBar}
        {agentStatusBar}
      </div>
    </div>
  );
}