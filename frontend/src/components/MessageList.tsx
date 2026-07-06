//! Message list component - reusable message display with loading and empty states

import { useEffect, useRef, useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { MessageBubble, type ChatMessage } from './MessageBubble';
import { User, Loader2 } from './Icons';

export interface MessageListProps {
  /// Messages to display
  messages: ChatMessage[];
  /// Agents list for avatar lookup
  agents?: { id: string; name: string; avatar?: string }[];
  /// Task ID for tool call control lookup
  taskId?: string;
  /// Display mode: 'default' shows all, 'group_chat' filters agent_request/agent_result
  mode?: 'default' | 'group_chat';
  /// Loading state
  loading?: boolean;
  /// Loading text
  loadingText?: string;
  /// Empty state text
  emptyText?: string;
  /// Empty state sub text
  emptySubText?: string;
  /// Whether to sort placeholders last (default: true)
  sortPlaceholdersLast?: boolean;
  /// Additional className for container
  className?: string;
  /// Custom empty state component
  customEmptyState?: React.ReactNode;
  /// Whether to auto-scroll to bottom on new messages (default: true)
  autoScroll?: boolean;
}

/// Filter out agent_request/agent_result messages in group chat mode
/// These are messages with sourceAgentId (from another agent)
function filterInterAgentMessages(messages: ChatMessage[], mode: 'default' | 'group_chat'): ChatMessage[] {
  if (mode !== 'group_chat') return messages;

  // In group chat mode, filter out messages that are inter-agent communication
  // - User messages with sourceAgentId (agent_request from another agent)
  // - User messages that look like agent_result (child_result)
  return messages.filter(msg => {
    // Keep all assistant messages (agent responses)
    if (msg.role === 'assistant') return true;
    // Keep system messages
    if (msg.role === 'system') return true;
    // For user messages, only keep ones WITHOUT sourceAgentId
    // sourceAgentId indicates this message came from another agent (agent_request/agent_result)
    if (msg.role === 'user') {
      return !msg.sourceAgentId;
    }
    return true;
  });
}

/// Deduplicate user messages sent to multiple agents
/// When @n agents, n runs start with same user message content
/// Only keep the first one, mark it with sentToAgents info
function dedupeUserMessages(messages: ChatMessage[]): ChatMessage[] {
  // Time window for grouping duplicate messages (3 seconds)
  const TIME_WINDOW_MS = 3000;

  // Track which user messages to skip (by id)
  const skipIds = new Set<string>();

  // Find duplicate user messages
  for (let i = 0; i < messages.length; i++) {
    const msg = messages[i];
    if (msg.role !== 'user' || skipIds.has(msg.id)) continue;

    const content = (msg.content || '').trim();
    if (!content) continue;

    // Look for duplicates after this message
    for (let j = i + 1; j < messages.length; j++) {
      const other = messages[j];
      if (other.role !== 'user') continue;

      const otherContent = (other.content || '').trim();
      if (otherContent === content && Math.abs(other.timestamp - msg.timestamp) <= TIME_WINDOW_MS) {
        // Found duplicate - skip it
        skipIds.add(other.id);
      }
    }
  }

  // Filter out duplicates
  return messages.filter(msg => !skipIds.has(msg.id));
}

/// Sort messages:
/// - 不同 run：按 timestamp
/// - 同一 run：user 消息永远在最前（修 Bug 1：避免占位/工具消息排到用户消息前面），
///   其余按 timestamp，stream-* 占位排最后
function sortMessagesWithPlaceholdersLast(messages: ChatMessage[]): ChatMessage[] {
  return [...messages].sort((a, b) => {
    if (a.runId !== b.runId) {
      return a.timestamp - b.timestamp;
    }
    // 同一 run：user 置顶
    const aUser = a.role === 'user' ? 0 : 1;
    const bUser = b.role === 'user' ? 0 : 1;
    if (aUser !== bUser) return aUser - bUser;
    // stream-* 占位排最后
    const aIsPlaceholder = a.id.startsWith('stream-');
    const bIsPlaceholder = b.id.startsWith('stream-');
    if (aIsPlaceholder && !bIsPlaceholder) return 1;
    if (!aIsPlaceholder && bIsPlaceholder) return -1;
    return a.timestamp - b.timestamp;
  });
}

export function MessageList({
  messages,
  agents,
  taskId,
  mode = 'default',
  loading,
  loadingText,
  emptyText,
  emptySubText,
  sortPlaceholdersLast = true,
  customEmptyState,
  autoScroll = true,
}: MessageListProps) {
  const { t } = useTranslation();
  const messagesEndRef = useRef<HTMLDivElement>(null);
  const isFirstRender = useRef(true);

  // Sort and deduplicate messages
  const sortedMessages = useMemo(() => {
    // First filter inter-agent messages in group chat mode
    const filtered = filterInterAgentMessages(messages, mode);

    // Then dedupe user messages (same content to multiple agents)
    const deduped = dedupeUserMessages(filtered);

    // Then sort if needed
    if (!sortPlaceholdersLast) return deduped;
    return sortMessagesWithPlaceholdersLast(deduped);
  }, [messages, mode, sortPlaceholdersLast]);

  // Auto-scroll only on first render (initial load)
  // After that, never auto-scroll - let user's scroll position stay
  useEffect(() => {
    if (!autoScroll) return;

    // Only scroll on first render
    if (isFirstRender.current) {
      messagesEndRef.current?.scrollIntoView({ behavior: 'instant' });
      isFirstRender.current = false;
    }
    // Subsequent renders: don't auto-scroll
  }, [sortedMessages, autoScroll]);

  // Loading state
  if (loading) {
    return (
      <div style={{
        height: '100%',
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        justifyContent: 'center',
        gap: 'var(--space-2)',
        color: 'var(--text-tertiary)',
      }}>
        <Loader2 size={20} className="animate-spin" />
        <span style={{ fontSize: 'var(--text-caption1)' }}>{loadingText || t('message.loading')}</span>
      </div>
    );
  }

  // Empty state (after filtering)
  if (sortedMessages.length === 0) {
    if (customEmptyState) {
      return <>{customEmptyState}</>;
    }
    return (
      <div style={{
        height: '100%',
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        justifyContent: 'center',
        color: 'var(--text-tertiary)',
        fontSize: 'var(--text-caption1)',
        textAlign: 'center',
      }}>
        <User size={32} style={{ opacity: 0.3, marginBottom: 'var(--space-2)' }} />
        <div>{emptyText || t('message.noMessages')}</div>
        {emptySubText && (
          <div style={{ fontSize: 'var(--text-caption2)', marginTop: 'var(--space-1)', opacity: 0.6 }}>
            {emptySubText}
          </div>
        )}
      </div>
    );
  }

  // Messages list
  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 'var(--space-4)' }}>
      {sortedMessages.map((msg) => (
        <MessageBubble key={msg.id} message={msg} agents={agents} taskId={taskId} />
      ))}
      <div ref={messagesEndRef} />
    </div>
  );
}