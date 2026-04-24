//! Message bubble component
//!
//! Layout: User messages on the left, Agent/System messages on the right
//! Supports tool call rendering with cancel/background buttons

import { useState, useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { App } from 'antd';
import { Copy, Check, X, Download, Loader2 } from './Icons';
import { toolsCancel, toolsSwitchAsync } from '../services/api';
import { ToolCallControl } from './ToolCallControl';

export interface ToolCall {
  id: string;
  name: string;
  arguments: any;
  /// Tool call status: running, completed, failed, cancelled
  status?: 'running' | 'completed' | 'failed' | 'cancelled';
  /// Tool call start timestamp (for duration calculation)
  startedAt?: number;
}

export interface ChatMessage {
  id: string;
  role: 'user' | 'assistant' | 'system';
  content: string;
  timestamp: number;
  runId?: string;
  toolCalls?: ToolCall[];
  /// Tool call ID (for system messages about tool execution)
  toolCallId?: string;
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
  /// Task ID for tool call control (needed to look up runningToolCall from store)
  taskId?: string;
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

export function MessageBubble({ message, agents, taskId }: MessageBubbleProps) {
  const { t } = useTranslation();
  const { message: antdMessage } = App.useApp();
  const isUser = message.role === 'user';
  const isSystem = message.role === 'system';
  const [expanded, setExpanded] = useState(false);
  const [copied, setCopied] = useState(false);

  // Extract tool call info from system message (e.g., "🔧 执行工具: shell(command=xxx)")
  // Format: "🔧 执行工具: toolName(args)" or "🔧 正在构造 toolName..."
  const isToolMessage = isSystem && message.content.startsWith('🔧');
  const toolCallIdFromMessage = message.toolCallId;

  // Tool call control state
  const [cancellingTools, setCancellingTools] = useState<Set<string>>(new Set());
  const [backgroundingTools, setBackgroundingTools] = useState<Set<string>>(new Set());
  const [toolDurations, setToolDurations] = useState<Map<string, number>>(new Map());

  // Track running tool durations
  useEffect(() => {
    const runningTools = message.toolCalls?.filter(tc => tc.status === 'running') || [];
    if (runningTools.length === 0) return;

    const interval = setInterval(() => {
      const now = Date.now();
      const newDurations = new Map(toolDurations);
      for (const tc of runningTools) {
        if (tc.startedAt) {
          newDurations.set(tc.id, now - tc.startedAt);
        }
      }
      setToolDurations(newDurations);
    }, 1000);

    return () => clearInterval(interval);
  }, [message.toolCalls]);

  const isLongContent = message.content.length > MAX_PREVIEW_LENGTH;
  const displayContent = expanded || !isLongContent
    ? message.content
    : message.content.substring(0, MAX_PREVIEW_LENGTH) + '...';

  const handleCopy = () => {
    navigator.clipboard.writeText(message.content);
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  };

  // Handle cancel tool
  const handleCancelTool = async (toolCallId: string) => {
    if (cancellingTools.has(toolCallId)) return;
    setCancellingTools(prev => new Set(prev).add(toolCallId));
    try {
      await toolsCancel(toolCallId);
      antdMessage.success(t('runFeed.toolCancelled'));
    } catch (err) {
      antdMessage.error(t('runFeed.toolCancelFailed', { error: String(err) }));
    } finally {
      setCancellingTools(prev => {
        const next = new Set(prev);
        next.delete(toolCallId);
        return next;
      });
    }
  };

  // Handle switch to background
  const handleBackgroundTool = async (toolCallId: string) => {
    if (backgroundingTools.has(toolCallId)) return;
    setBackgroundingTools(prev => new Set(prev).add(toolCallId));
    try {
      const result = await toolsSwitchAsync(toolCallId);
      antdMessage.success(t('runFeed.toolBackgrounded', { bgId: result.tool_context_id.slice(0, 8) }));
    } catch (err) {
      antdMessage.error(t('runFeed.toolBackgroundFailed', { error: String(err) }));
    } finally {
      setBackgroundingTools(prev => {
        const next = new Set(prev);
        next.delete(toolCallId);
        return next;
      });
    }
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
          {/* Tool call control - show for running tool messages */}
          {isToolMessage && message.runId && taskId && toolCallIdFromMessage && (
            <ToolCallControl
              toolCallId={toolCallIdFromMessage || ''}
              taskId={taskId}
              runId={message.runId}
              startedAt={message.timestamp}
            />
          )}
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
            {message.toolCalls.map((tc, idx) => {
              const isRunning = tc.status === 'running';
              const durationMs = toolDurations.get(tc.id) || 0;
              const showBackgroundButton = isRunning && durationMs >= 10000;
              const isCancelling = cancellingTools.has(tc.id);
              const isBackgrounding = backgroundingTools.has(tc.id);

              return (
                <div key={tc.id || idx} style={{
                  marginBottom: idx < message.toolCalls!.length - 1 ? 'var(--space-2)' : 0,
                  display: 'flex',
                  alignItems: 'center',
                  gap: 'var(--space-2)',
                  flexWrap: 'wrap',
                }}>
                  {/* Status icon */}
                  {isRunning ? (
                    <span style={{ color: 'var(--system-blue)' }}><Loader2 size={12} className="animate-spin" /></span>
                  ) : tc.status === 'completed' ? (
                    <span style={{ color: 'var(--system-green)' }}><Check size={12} /></span>
                  ) : tc.status === 'failed' ? (
                    <span style={{ color: 'var(--system-red)' }}><X size={12} /></span>
                  ) : (
                    <span style={{ color: 'var(--text-tertiary)' }}>🔧</span>
                  )}
                  {/* Tool name */}
                  <strong>{tc.name}</strong>
                  {/* Arguments */}
                  {tc.arguments && Object.keys(tc.arguments).length > 0 && (
                    <span style={{ opacity: 0.7 }}>
                      ({JSON.stringify(tc.arguments)})
                    </span>
                  )}
                  {/* Duration */}
                  {isRunning && (
                    <span style={{
                      fontSize: 'var(--text-caption2)',
                      color: 'var(--text-tertiary)',
                    }}>
                      {Math.floor(durationMs / 1000)}s
                    </span>
                  )}
                  {/* Control buttons - only for running tools */}
                  {isRunning && (
                    <>
                      {/* Cancel button */}
                      <button
                        onClick={() => handleCancelTool(tc.id)}
                        disabled={isCancelling}
                        title={t('runFeed.cancelTool')}
                        style={{
                          padding: '1px 4px',
                          fontSize: 'var(--text-caption2)',
                          color: 'var(--system-red)',
                          background: 'transparent',
                          border: '1px solid var(--system-red)',
                          borderRadius: 'var(--radius-sm)',
                          cursor: isCancelling ? 'wait' : 'pointer',
                          display: 'flex',
                          alignItems: 'center',
                          gap: '2px',
                          opacity: isCancelling ? 0.6 : 1,
                        }}
                      >
                        <X size={8} />
                        {isCancelling ? t('runFeed.cancelling') : t('runFeed.cancel')}
                      </button>
                      {/* Background button - show after 10 seconds */}
                      {showBackgroundButton && (
                        <button
                          onClick={() => handleBackgroundTool(tc.id)}
                          disabled={isBackgrounding}
                          title={t('runFeed.toolContext')}
                          style={{
                            padding: '1px 4px',
                            fontSize: 'var(--text-caption2)',
                            color: 'var(--system-purple)',
                            background: 'transparent',
                            border: '1px solid var(--system-purple)',
                            borderRadius: 'var(--radius-sm)',
                            cursor: isBackgrounding ? 'wait' : 'pointer',
                            display: 'flex',
                            alignItems: 'center',
                            gap: '2px',
                            opacity: isBackgrounding ? 0.6 : 1,
                          }}
                        >
                          <Download size={8} />
                          {isBackgrounding ? t('runFeed.backgrounding') : t('runFeed.background')}
                        </button>
                      )}
                    </>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}