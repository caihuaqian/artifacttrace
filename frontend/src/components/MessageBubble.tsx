//! Message bubble component
//!
//! Layout: User messages on the left, Agent/System messages on the right
//! Supports tool call rendering with cancel/background buttons
//! Tool call messages: merged started/completed into single bubble

import { useState, useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { App } from 'antd';
import { Copy, Check, X, Download, Loader2, Terminal } from './Icons';
import { toolsCancel, toolsSwitchAsync } from '../services/api';
import { ToolCallControl } from './ToolCallControl';
import { useEditorStore } from '../store/editor';

export interface ToolCall {
  id: string;
  name: string;
  arguments: any;
  /// Tool call status: running, completed, failed, cancelled
  status?: 'running' | 'completed' | 'failed' | 'cancelled';
  /// Tool call start timestamp (for duration calculation)
  startedAt?: number;
}

/// Tool call context for merged tool call messages (started + completed/failed)
export interface ToolCallContext {
  /// Tool call ID
  toolCallId: string;
  /// Status: running, completed, failed, background
  status: 'running' | 'completed' | 'failed' | 'background';
  /// Tool name
  name: string;
  /// Tool arguments (formatted for display)
  args?: string;
  /// Tool result (completed)
  result?: string;
  /// Tool error (failed)
  error?: string;
  /// Tool execution duration (ms)
  duration?: number;
  /// Tool context ID (for background tools)
  toolContextId?: string;
  /// Started timestamp
  startedAt: number;
}

/// Maximum characters before showing expand/collapse for tool result
const MAX_TOOL_RESULT_LENGTH = 500;

/// Maximum characters before showing expand/collapse for tool arguments
/// （长参数如 write_file 的 content 也走可收缩滚动框，避免撑爆消息）
const MAX_TOOL_ARGS_LENGTH = 80;

/// Tool call content renderer
function ToolCallContent({
  toolCallContext,
  taskId,
  runId,
  durationMs,
  expanded,
  setExpanded,
}: {
  toolCallContext: ToolCallContext;
  taskId?: string;
  runId?: string;
  durationMs: number;
  expanded: boolean;
  setExpanded: (v: boolean) => void;
}) {
  const { t } = useTranslation();
  const openTerminalTab = useEditorStore((state) => state.openTerminalTab);
  const { name, args, status, result, error, toolCallId, toolContextId, startedAt } = toolCallContext;

  // Status icon
  const statusIcon = status === 'running'
    ? <Loader2 size={12} className="animate-spin" style={{ color: 'var(--system-blue)' }} />
    : status === 'completed'
      ? <Check size={12} style={{ color: 'var(--system-green)' }} />
      : status === 'failed'
        ? <span style={{ color: 'var(--system-red)' }}><X size={12} /></span>
        : <span style={{ color: 'var(--system-purple)' }}><Download size={12} /></span>;

  // Result/error truncation
  const resultContent = result || error || '';
  const isLongResult = resultContent.length > MAX_TOOL_RESULT_LENGTH;
  const displayResult = expanded || !isLongResult
    ? resultContent
    : resultContent.substring(0, MAX_TOOL_RESULT_LENGTH) + '...';

  // Arguments truncation：长参数（如 write_file 的 content）也走可收缩滚动框
  const [argsExpanded, setArgsExpanded] = useState(false);
  const argsStr = args != null ? String(args) : '';
  const isLongArgs = argsStr.length > MAX_TOOL_ARGS_LENGTH;
  const displayArgs = argsExpanded || !isLongArgs
    ? argsStr
    : argsStr.substring(0, MAX_TOOL_ARGS_LENGTH) + '...';

  return (
    <div style={{
      display: 'flex',
      flexDirection: 'column',
      gap: 'var(--space-2)',
    }}>
      {/* Header: 🔧 + tool name + args + status */}
      <div style={{
        display: 'flex',
        alignItems: 'center',
        gap: 'var(--space-2)',
        flexWrap: 'wrap',
      }}>
        {/* Tool icon */}
        <span style={{ fontSize: 12 }}>🔧</span>
        {/* Status icon */}
        {statusIcon}
        {/* Tool name */}
        <strong style={{ fontSize: 'var(--text-footnote)' }}>{name}</strong>
        {/* Arguments - 短参数内联；长参数放到下方可收缩块 */}
        {args && !isLongArgs && (
          <span style={{
            fontSize: 'var(--text-caption1)',
            color: 'var(--text-secondary)',
            opacity: 0.8,
          }}>
            ({args})
          </span>
        )}
        {/* Duration */}
        {(status === 'running' || durationMs > 0) && (
          <span style={{
            fontSize: 'var(--text-caption2)',
            color: 'var(--text-tertiary)',
          }}>
            {Math.floor(durationMs / 1000)}s
          </span>
        )}
        {/* ToolCallControl for running status */}
        {status === 'running' && taskId && runId && (
          <ToolCallControl
            toolCallId={toolCallId}
            taskId={taskId}
            runId={runId}
            startedAt={toolCallContext.startedAt}
          />
        )}
        {/* Terminal button for shell tools */}
        {status === 'running' && name === 'shell' && toolContextId && taskId && runId && (
          <button
            onClick={(e) => {
              e.stopPropagation();
              // Extract command from args (e.g., "command=ls -la")
              const commandMatch = args?.match(/command=(.+)/);
              const command = commandMatch ? commandMatch[1] : 'shell';
              openTerminalTab(
                toolContextId,
                toolCallId,
                name,
                command,
                startedAt,
                'running',
                runId,
                taskId
              );
            }}
            title={t('runFeed.openTerminal')}
            style={{
              padding: '1px 4px',
              fontSize: 'var(--text-caption2)',
              color: 'var(--system-blue)',
              background: 'transparent',
              border: '1px solid var(--system-blue)',
              borderRadius: 'var(--radius-sm)',
              cursor: 'pointer',
              display: 'inline-flex',
              alignItems: 'center',
              gap: '2px',
            }}
          >
            <Terminal size={8} />
            {t('runFeed.terminal')}
          </button>
        )}
      </div>

      {/* Long arguments - 可收缩滚动框（与 Result 一致），避免长参数撑爆消息 */}
      {args && isLongArgs && (
        <div style={{
          marginTop: 'var(--space-2)',
          padding: 'var(--space-2)',
          background: 'rgba(0,0,0,0.05)',
          borderRadius: 'var(--radius-sm)',
          fontSize: 'var(--text-caption1)',
          color: 'var(--text-secondary)',
          whiteSpace: 'pre-wrap',
          wordBreak: 'break-word',
          maxHeight: argsExpanded ? '300px' : 'none',
          overflowY: argsExpanded ? 'auto' : 'visible',
        }}>
          ({displayArgs})
          <div>
            <button
              onClick={() => setArgsExpanded(!argsExpanded)}
              style={{
                marginTop: 'var(--space-1)',
                padding: '1px 6px',
                fontSize: 'var(--text-caption2)',
                color: 'var(--text-secondary)',
                background: 'transparent',
                border: 'none',
                cursor: 'pointer',
              }}
            >
              {argsExpanded ? t('message.collapse') : t('message.expandFull', { count: argsStr.length })}
            </button>
          </div>
        </div>
      )}

      {/* Result/Error section */}
      {(result || error) && (
        <div style={{
          padding: 'var(--space-2)',
          background: status === 'failed'
            ? 'rgba(255,0,0,0.1)'
            : 'rgba(0,0,0,0.05)',
          borderRadius: 'var(--radius-sm)',
          fontSize: 'var(--text-caption1)',
          maxHeight: expanded ? '300px' : 'none',
          overflowY: expanded ? 'auto' : 'visible',
        }}>
          {status === 'background' && (
            <div style={{
              color: 'var(--system-purple)',
              marginBottom: 'var(--space-1)',
            }}>
              {t('runFeed.toolBackgrounded', { bgId: toolCallContext.toolContextId?.slice(0, 8) || '' })}
            </div>
          )}
          {displayResult}
          {isLongResult && (
            <button
              onClick={() => setExpanded(!expanded)}
              style={{
                marginTop: 'var(--space-1)',
                padding: '2px 8px',
                fontSize: 'var(--text-caption2)',
                color: 'var(--text-secondary)',
                background: 'transparent',
                border: 'none',
                cursor: 'pointer',
                textDecoration: 'underline',
              }}
            >
              {expanded ? t('message.collapse') : t('message.expandFull', { count: resultContent.length })}
            </button>
          )}
        </div>
      )}
    </div>
  );
}

/// 外部智能体流式输出的一段（来自 ExternalCallOutputChunk，经 Rust 端解析）
/// content_type: message | action | result | error | thinking | text
export interface ExternalChunk {
  content: string;
  content_type: string;
}

export interface ChatMessage {
  id: string;
  role: 'user' | 'assistant' | 'system';
  content: string;
  timestamp: number;
  runId?: string;
  toolCalls?: ToolCall[];
  /// Tool call ID (for system messages about tool execution - legacy)
  toolCallId?: string;
  /// Tool call context (for merged tool call messages)
  toolCallContext?: ToolCallContext;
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
  /// Whether this message is external agent output (for styling)
  isExternalOutput?: boolean;
  /// Whether this message is external agent error output (stderr)
  isExternalError?: boolean;
  /// 外部智能体流式输出的分段（结构化渲染，按 content_type 区分样式）
  externalChunks?: ExternalChunk[];
  /// Whether this is a system message (e.g., agent joined/left)
  isSystemMessage?: boolean;
  /// Additional metadata for system messages
  metadata?: Record<string, any>;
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
  // For toolCallContext messages, use agent name
  if (message.toolCallContext) {
    return message.agentName || message.agentId || 'Agent';
  }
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
  // For toolCallContext messages, use agent avatar
  if (message.toolCallContext) {
    if (message.agentAvatar) return message.agentAvatar;
    if (message.agentId || message.agentName) {
      const agent = agents?.find(
        a => a.id === message.agentId || a.name === message.agentName
      );
      if (agent?.avatar) return agent.avatar;
    }
    if (message.agentName) return message.agentName.charAt(0).toUpperCase();
    return '🤖';
  }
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
  // For toolCallContext messages, use agent color
  if (message.toolCallContext && message.agentId) {
    const colors = [
      'var(--system-purple)',
      'var(--system-orange)',
      'var(--system-green)',
      'var(--system-pink)',
      'var(--system-teal)',
      'var(--system-blue)',
    ];
    let hash = 0;
    for (let i = 0; i < message.agentId.length; i++) {
      hash = message.agentId.charCodeAt(i) + ((hash << 5) - hash);
    }
    return colors[Math.abs(hash) % colors.length];
  }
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

/// 渲染外部智能体的流式输出分段（按 content_type 区分样式）
function ExternalChunksContent({ chunks }: { chunks: ExternalChunk[] }) {
  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 'var(--space-2)' }}>
      {chunks.map((chunk, idx) => {
        const type = chunk.content_type;
        const content = chunk.content;

        // action: 命令/搜索等，等宽 + 左边框
        if (type === 'action') {
          return (
            <div key={idx} style={{
              fontFamily: 'var(--font-mono, ui-monospace, SFMono-Regular, Menlo, monospace)',
              fontSize: 'var(--text-caption)',
              padding: '4px 8px',
              background: 'var(--fill-secondary)',
              borderLeft: '3px solid var(--accent)',
              borderRadius: 'var(--radius-sm)',
              whiteSpace: 'pre-wrap',
              wordBreak: 'break-word',
              color: 'var(--text-primary)',
            }}>
              {content}
            </div>
          );
        }

        // result: 命令输出，代码块
        if (type === 'result') {
          return (
            <pre key={idx} style={{
              fontFamily: 'var(--font-mono, ui-monospace, SFMono-Regular, Menlo, monospace)',
              fontSize: 'var(--text-caption)',
              margin: 0,
              padding: '6px 8px',
              background: 'rgba(0,0,0,0.06)',
              borderRadius: 'var(--radius-sm)',
              whiteSpace: 'pre-wrap',
              wordBreak: 'break-word',
              color: 'var(--text-primary)',
              maxHeight: 240,
              overflowY: 'auto',
            }}>
              {content}
            </pre>
          );
        }

        // error: 红色
        if (type === 'error') {
          return (
            <div key={idx} style={{
              fontFamily: 'var(--font-mono, ui-monospace, SFMono-Regular, Menlo, monospace)',
              fontSize: 'var(--text-caption)',
              padding: '4px 8px',
              background: 'var(--fill-secondary)',
              borderLeft: '3px solid var(--status-error, #d32029)',
              borderRadius: 'var(--radius-sm)',
              whiteSpace: 'pre-wrap',
              wordBreak: 'break-word',
              color: 'var(--status-error, #d32029)',
            }}>
              {content}
            </div>
          );
        }

        // thinking: 灰色斜体
        if (type === 'thinking') {
          return (
            <div key={idx} style={{
              fontSize: 'var(--text-caption)',
              fontStyle: 'italic',
              color: 'var(--text-tertiary)',
              whiteSpace: 'pre-wrap',
              wordBreak: 'break-word',
            }}>
              {content}
            </div>
          );
        }

        // message / text / 未知: 正常文本
        return (
          <div key={idx} style={{
            whiteSpace: 'pre-wrap',
            wordBreak: 'break-word',
          }}>
            {content}
          </div>
        );
      })}
    </div>
  );
}

export function MessageBubble({ message, agents, taskId }: MessageBubbleProps) {
  const { t } = useTranslation();
  const { message: antdMessage } = App.useApp();
  const isUser = message.role === 'user';
  const isSystem = message.role === 'system';
  const [expanded, setExpanded] = useState(false);
  const [copied, setCopied] = useState(false);

  // Check if this is a tool call message with toolCallContext
  const isToolCallMessage = message.toolCallContext !== undefined;
  const toolCallContext = message.toolCallContext;

  // Legacy: Extract tool call info from system message content
  const isToolMessage = isSystem && message.content.startsWith('🔧');
  const toolCallIdFromMessage = message.toolCallId;

  // Tool call control state
  const [cancellingTools, setCancellingTools] = useState<Set<string>>(new Set());
  const [backgroundingTools, setBackgroundingTools] = useState<Set<string>>(new Set());
  const [toolDurations, setToolDurations] = useState<Map<string, number>>(new Map());

  // Track running tool durations for toolCallContext
  useEffect(() => {
    if (!isToolCallMessage || toolCallContext?.status !== 'running') return;
    if (!toolCallContext.startedAt) return;

    const interval = setInterval(() => {
      const now = Date.now();
      setToolDurations(prev => {
        const next = new Map(prev);
        next.set(toolCallContext.toolCallId, now - toolCallContext.startedAt);
        return next;
      });
    }, 1000);

    return () => clearInterval(interval);
  }, [isToolCallMessage, toolCallContext?.status, toolCallContext?.startedAt, toolCallContext?.toolCallId]);

  // Track running tool durations for legacy toolCalls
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

  // For toolCallContext messages, compute display content from context
  const effectiveContent = isToolCallMessage
    ? ''  // Will render from toolCallContext separately
    : message.content;

  const isLongContent = effectiveContent.length > MAX_PREVIEW_LENGTH;
  const displayContent = expanded || !isLongContent
    ? effectiveContent
    : effectiveContent.substring(0, MAX_PREVIEW_LENGTH) + '...';

  const handleCopy = () => {
    // For toolCallContext, copy the result or args
    const copyContent = isToolCallMessage
      ? (toolCallContext?.result || toolCallContext?.error || `${toolCallContext?.name}(${toolCallContext?.args || ''})`)
      : message.content;
    navigator.clipboard.writeText(copyContent);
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
          {/* Tool call context rendering */}
          {isToolCallMessage && toolCallContext && (
            <ToolCallContent
              toolCallContext={toolCallContext}
              taskId={taskId}
              runId={message.runId}
              durationMs={toolDurations.get(toolCallContext.toolCallId) || toolCallContext.duration || 0}
              expanded={expanded}
              setExpanded={setExpanded}
            />
          )}
          {/* Legacy: regular content */}
          {!isToolCallMessage && message.externalChunks && message.externalChunks.length > 0
            ? <ExternalChunksContent chunks={message.externalChunks} />
            : (!isToolCallMessage && displayContent)}
          {/* Legacy: Tool call control for old-style tool messages */}
          {!isToolCallMessage && isToolMessage && message.runId && taskId && toolCallIdFromMessage && (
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