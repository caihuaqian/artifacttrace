//! Message bubble component
//!
//! Layout: User messages on the left, Agent/System messages on the right

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Copy, Check } from './Icons';

export interface ToolCall {
  id: string;
  name: string;
  arguments: any;
}

export interface ChatMessage {
  id: string;
  role: 'user' | 'assistant' | 'system';
  content: string;
  timestamp: number;
  runId?: string;
  toolCalls?: ToolCall[];
  /// Agent ID (for assistant messages in workspace view)
  agentId?: string;
  /// Agent name (for assistant messages in workspace view)
  agentName?: string;
  /// Agent avatar (emoji or single character)
  agentAvatar?: string;
  /// Whether this message is still streaming (receiving chunks)
  isStreaming?: boolean;
  /// Source agent ID (for agent_request type - when another agent sent this message)
  sourceAgentId?: string;
  /// Source agent name
  sourceAgentName?: string;
  /// Source agent avatar
  sourceAgentAvatar?: string;
}

interface MessageBubbleProps {
  message: ChatMessage;
  /// Optional agents list for avatar lookup
  agents?: { id: string; name: string; avatar?: string }[];
}

/// Maximum characters before showing expand/collapse
const MAX_PREVIEW_LENGTH = 500;

/// Get display name for message sender
function getSenderName(message: ChatMessage, t: (key: string) => string): string {
  if (message.role === 'user') {
    // If there's a source agent, this message is from another agent
    if (message.sourceAgentName) {
      return message.sourceAgentName;
    }
    return t('message.user');
  }
  if (message.role === 'system') return t('message.system');
  return message.agentName || message.agentId || 'Agent';
}

/// Get avatar character for message sender
function getAvatarChar(message: ChatMessage, agents?: { id: string; name: string; avatar?: string }[]): string {
  if (message.role === 'user') {
    // If there's a source agent, use their avatar
    if (message.sourceAgentAvatar) return message.sourceAgentAvatar;
    if (message.sourceAgentId || message.sourceAgentName) {
      // Try to find avatar from agents list
      const sourceAgent = agents?.find(
        a => a.id === message.sourceAgentId || a.name === message.sourceAgentName
      );
      if (sourceAgent?.avatar) return sourceAgent.avatar;
    }
    if (message.sourceAgentName) return message.sourceAgentName.charAt(0).toUpperCase();
    return '👤';
  }
  if (message.role === 'system') return '⚙️';
  // Try agentAvatar first
  if (message.agentAvatar) return message.agentAvatar;
  // Then try to find from agents list
  if (message.agentId || message.agentName) {
    const agent = agents?.find(
      a => a.id === message.agentId || a.name === message.agentName
    );
    if (agent?.avatar) return agent.avatar;
  }
  if (message.agentName) return message.agentName.charAt(0).toUpperCase();
  return '🤖';
}

/// Get avatar border color based on agent
function getAvatarBorderColor(message: ChatMessage): string {
  // For user messages with source agent, use the source agent's color
  if (message.role === 'user' && message.sourceAgentId) {
    const colors = [
      'var(--system-purple)',
      'var(--system-orange)',
      'var(--system-green)',
      'var(--system-pink)',
      'var(--system-teal)',
      'var(--system-blue)',
    ];
    let hash = 0;
    for (let i = 0; i < message.sourceAgentId.length; i++) {
      hash = message.sourceAgentId.charCodeAt(i) + ((hash << 5) - hash);
    }
    return colors[Math.abs(hash) % colors.length];
  }
  if (message.role === 'user') return 'var(--system-blue)';
  if (message.role === 'system') return 'var(--separator)';
  // Use agentId to generate consistent color
  const colors = [
    'var(--system-purple)',
    'var(--system-orange)',
    'var(--system-green)',
    'var(--system-pink)',
    'var(--system-teal)',
    'var(--system-blue)',
  ];
  if (message.agentId) {
    let hash = 0;
    for (let i = 0; i < message.agentId.length; i++) {
      hash = message.agentId.charCodeAt(i) + ((hash << 5) - hash);
    }
    return colors[Math.abs(hash) % colors.length];
  }
  return colors[0];
}

export function MessageBubble({ message, agents }: MessageBubbleProps) {
  const { t } = useTranslation();
  const isUser = message.role === 'user';
  const isSystem = message.role === 'system';
  const [expanded, setExpanded] = useState(false);
  const [copied, setCopied] = useState(false);

  const isLongContent = message.content.length > MAX_PREVIEW_LENGTH;
  const displayContent = expanded || !isLongContent
    ? message.content
    : message.content.substring(0, MAX_PREVIEW_LENGTH) + '...';

  const handleCopy = () => {
    navigator.clipboard.writeText(message.content);
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  };

  const senderName = getSenderName(message, t);
  const avatarChar = getAvatarChar(message, agents);
  const avatarBorderColor = getAvatarBorderColor(message);

  // User messages: right-aligned, Agent/System: left-aligned
  return (
    <div style={{
      display: 'flex',
      flexDirection: 'column',
      alignItems: isUser ? 'flex-end' : 'flex-start',
      gap: 'var(--space-1)',
    }}>
      {/* Header: avatar + name */}
      <div style={{
        display: 'flex',
        alignItems: 'center',
        gap: 'var(--space-2)',
        flexDirection: isUser ? 'row-reverse' : 'row',
      }}>
        {/* Avatar */}
        <div style={{
          width: 24,
          height: 24,
          borderRadius: 'var(--radius-sm)',
          background: 'var(--bg)',
          border: `2px solid ${avatarBorderColor}`,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          fontSize: 12,
          flexShrink: 0,
        }}>
          {avatarChar.length <= 2 ? avatarChar : avatarChar.charAt(0)}
        </div>
        {/* Name */}
        <span style={{
          fontSize: 'var(--text-caption2)',
          fontWeight: 'var(--weight-medium)',
          color: 'var(--text-secondary)',
        }}>
          {senderName}
        </span>
      </div>

      {/* Message bubble */}
      <div style={{
        maxWidth: '85%',
        padding: 'var(--space-2) var(--space-3)',
        borderRadius: 'var(--radius-lg)',
        background: isUser
          ? 'var(--accent)'
          : isSystem
            ? 'var(--fill-secondary)'
            : 'var(--bg-card)',
        color: isUser ? 'var(--accent-contrast)' : 'var(--text-primary)',
        fontSize: 'var(--text-footnote)',
        lineHeight: 'var(--leading-relaxed)',
        boxShadow: 'var(--shadow-subtle)',
        whiteSpace: 'pre-wrap',
        wordBreak: 'break-word',
      }}>
        <div style={{
          maxHeight: expanded ? '400px' : 'none',
          overflowY: expanded ? 'auto' : 'visible',
        }}>
          {displayContent}
        </div>
        {/* Footer with copy and expand buttons */}
        <div style={{
          display: 'flex',
          alignItems: 'center',
          gap: 'var(--space-2)',
          marginTop: 'var(--space-1)',
        }}>
          {isLongContent && (
            <button
              onClick={() => setExpanded(!expanded)}
              style={{
                padding: '2px 8px',
                fontSize: 'var(--text-caption2)',
                color: isUser ? 'var(--accent-contrast)' : 'var(--text-secondary)',
                background: 'transparent',
                border: 'none',
                cursor: 'pointer',
                textDecoration: 'underline',
              }}
            >
              {expanded ? t('message.collapse') : t('message.expandFull', { count: message.content.length })}
            </button>
          )}
          <button
            onClick={handleCopy}
            title={t('message.copyContent')}
            style={{
              padding: '2px 6px',
              fontSize: 'var(--text-caption2)',
              color: isUser ? 'rgba(255,255,255,0.7)' : 'var(--text-tertiary)',
              background: 'transparent',
              border: 'none',
              cursor: 'pointer',
              display: 'flex',
              alignItems: 'center',
              gap: 4,
              marginLeft: 'auto',
            }}
          >
            {copied ? (
              <>
                <Check size={12} />
                {t('message.copied')}
              </>
            ) : (
              <Copy size={12} />
            )}
          </button>
        </div>
        {message.toolCalls && message.toolCalls.length > 0 && (
          <div style={{
            marginTop: 'var(--space-2)',
            padding: 'var(--space-2)',
            background: 'rgba(0,0,0,0.05)',
            borderRadius: 'var(--radius-sm)',
            fontSize: 'var(--text-caption)',
          }}>
            {message.toolCalls.map((tc, idx) => (
              <div key={tc.id || idx} style={{ marginBottom: idx < message.toolCalls!.length - 1 ? 'var(--space-1)' : 0 }}>
                🔧 <strong>{tc.name}</strong>
                {tc.arguments && Object.keys(tc.arguments).length > 0 && (
                  <span style={{ opacity: 0.7 }}>
                    {' '}({JSON.stringify(tc.arguments)})
                  </span>
                )}
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}