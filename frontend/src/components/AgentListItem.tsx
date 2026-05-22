//! Agent list item component

import { useSettingsStore } from '../store/settingsStore';
import { ModelSelectorButton } from './ModelSelectorButton';
import type { Agent } from '../services/api';

interface AgentListItemProps {
  agent: Agent;
  isSelected: boolean;
  onClick: () => void;
  onModelUpdated?: (agent: Agent) => void;
}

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

export function AgentListItem({ agent, isSelected, onClick, onModelUpdated }: AgentListItemProps) {
  const avatarBorderColor = getAvatarBorderColor(agent.id);
  const { settings } = useSettingsStore();

  return (
    <div
      style={{
        width: '100%',
        padding: 'var(--space-3) var(--space-4)',
        display: 'flex',
        alignItems: 'center',
        gap: 'var(--space-3)',
        background: isSelected ? 'var(--accent-fill)' : 'transparent',
        borderBottom: '1px solid var(--separator)',
        cursor: 'pointer',
      }}
      onClick={onClick}
    >
      <div style={{
        width: 32,
        height: 32,
        borderRadius: 'var(--radius-md)',
        background: 'var(--bg)',
        border: `2px solid ${avatarBorderColor}`,
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        fontSize: 14,
        flexShrink: 0,
      }}>
        {agent.avatar || agent.name.charAt(0).toUpperCase()}
      </div>
      <div style={{ flex: 1, minWidth: 0 }}>
        <div style={{
          fontSize: 'var(--text-footnote)',
          fontWeight: 'var(--weight-medium)',
          color: 'var(--text-primary)',
          whiteSpace: 'nowrap',
          overflow: 'hidden',
          textOverflow: 'ellipsis',
        }}>
          {agent.name}
        </div>
        <div style={{
          fontSize: 'var(--text-caption2)',
          color: 'var(--text-tertiary)',
          whiteSpace: 'nowrap',
          overflow: 'hidden',
          textOverflow: 'ellipsis',
        }}>
          {agent.description || agent.id}
        </div>
      </div>
      {/* Model selector button */}
      <ModelSelectorButton
        agent={agent}
        modelProviders={settings?.modelProviders || {}}
        globalDefaultModel={settings?.defaultModel}
        onModelUpdated={onModelUpdated}
        size={10}
      />
    </div>
  );
}