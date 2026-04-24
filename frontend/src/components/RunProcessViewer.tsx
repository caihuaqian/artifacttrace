//! Run Process Viewer - 展示 Run 的执行过程（消息流）
//!
//! 可复用组件，用于 Tasks 页面和 Trace 页面
//! 支持两种调用方式：
//! 1. 传入 run 对象 (推荐): <RunProcessViewer run={run} taskId={taskId} />
//! 2. 传入单独属性 (向后兼容): <RunProcessViewer runId={...} taskId={...} ... />

import { useEffect, useState } from 'react';
import { runsList } from '../services/api';
import type { TraceEvent } from '../services/api';
import type { RunState } from '../store/taskChannelStore';
import { parseTraceEventsToMessages } from '../utils/traceEventParser';
import { MessageList } from './MessageList';
import type { ChatMessage } from './MessageBubble';
import { Loader2, Check, XCircle, User } from './Icons';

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

/// Run data structure for RunProcessViewer
/// Can be either a RunState from taskChannelStore, or a simplified object
export interface RunData {
  runId: string;
  agentId?: string;
  agentName?: string;
  agentAvatar?: string;
  status: 'running' | 'completed' | 'failed' | 'cancelled';
  startedAt?: number;
  completedAt?: number;
  messages?: ChatMessage[];
  inputTokens?: number;
  outputTokens?: number;
}

export interface RunProcessViewerProps {
  /// Run state object (from taskChannelStore or simplified)
  run?: RunState | RunData | undefined;
  /// Task ID (required for API calls)
  taskId?: string;
  /// Agents list for avatar lookup (optional)
  agents?: { id: string; name: string; avatar?: string }[];
  /// --- Legacy props (for backward compatibility) ---
  /// Run ID (legacy, use run object instead)
  runId?: string;
  /// Agent name for display (legacy)
  agentName?: string;
  /// Run status (legacy)
  status?: string;
  /// Started at timestamp (legacy)
  startedAt?: number;
  /// Completed at timestamp (legacy)
  completedAt?: number;
  /// Pre-loaded messages (legacy)
  messages?: ChatMessage[];
}

/// Status icon component
function StatusIcon({ status }: { status: string }) {
  switch (status) {
    case 'running':
      return <Loader2 size={14} className="animate-spin" style={{ color: 'var(--system-blue)' }} />;
    case 'completed':
      return <Check size={14} style={{ color: 'var(--system-green)' }} />;
    case 'failed':
      return <XCircle size={14} style={{ color: 'var(--system-red)' }} />;
    default:
      return null;
  }
}

/// Format timestamp to time string
function formatTime(ts: number | undefined) {
  if (!ts) return '';
  const date = new Date(ts);
  return date.toLocaleTimeString();
}

/// Empty run state component
function EmptyRunState() {
  return (
    <div style={{
      display: 'flex',
      flexDirection: 'column',
      alignItems: 'center',
      justifyContent: 'center',
      height: '100%',
      color: 'var(--text-tertiary)',
      fontSize: 'var(--text-caption1)',
      gap: 'var(--space-2)',
      background: 'var(--bg-secondary)',
    }}>
      <User size={24} style={{ opacity: 0.2 }} />
      <span>选择 Run 查看详情</span>
    </div>
  );
}

/// Helper: extract run data from props (support both new and legacy formats)
function extractRunData(props: RunProcessViewerProps): RunData | undefined {
  // New format: run object provided
  if (props.run) {
    const r = props.run;
    return {
      runId: r.runId,
      agentId: r.agentId,
      agentName: r.agentName,
      agentAvatar: r.agentAvatar,
      status: r.status,
      startedAt: r.startedAt,
      completedAt: r.completedAt,
      messages: r.messages,
      inputTokens: 'inputTokens' in r ? r.inputTokens : undefined,
      outputTokens: 'outputTokens' in r ? r.outputTokens : undefined,
    };
  }

  // Legacy format: individual props provided
  if (props.runId) {
    return {
      runId: props.runId,
      agentName: props.agentName,
      status: (props.status as 'running' | 'completed' | 'failed') || 'completed',
      startedAt: props.startedAt,
      completedAt: props.completedAt,
      messages: props.messages,
    };
  }

  return undefined;
}

export function RunProcessViewer(props: RunProcessViewerProps) {
  // Extract run data from props (support both formats)
  const runData = extractRunData(props);
  const taskId = props.taskId;

  // If no run data, show empty state
  if (!runData) {
    return <EmptyRunState />;
  }

  const { runId, agentName, status: propStatus, startedAt, completedAt, messages: propMessages, inputTokens, outputTokens } = runData;

  const [loading, setLoading] = useState(false);
  const [messages, setMessages] = useState<ChatMessage[]>(propMessages || []);
  const [status, setStatus] = useState(propStatus);

  // Sync status from props
  useEffect(() => {
    if (propStatus) {
      setStatus(propStatus);
    }
  }, [propStatus]);

  // Fetch run events if messages not provided
  useEffect(() => {
    if (propMessages && propMessages.length > 0) {
      setMessages(propMessages);
      return;
    }

    if (!taskId || !runId) return;

    setLoading(true);
    runsList({ task_id: taskId, count: 100 })
      .then((result) => {
        const run = result.runs.find(r => r.id === runId);
        if (run) {
          // Only update status if propStatus is not provided (avoid overwriting real-time status)
          if (!propStatus) {
            setStatus(run.status as 'running' | 'completed' | 'failed');
          }
          if (run.events && run.events.length > 0) {
            // Build agents list: current agent from runData + any additional agents from props
            const agentsList = props.agents || [];
            const currentAgentIncluded = agentsList.some(a => a.id === runData?.agentId);
            const allAgents = currentAgentIncluded
              ? agentsList
              : runData?.agentId
                ? [...agentsList, { id: runData.agentId, name: runData.agentName || runData.agentId, avatar: runData.agentAvatar }]
                : agentsList;
            const parsedMessages = parseTraceEventsToMessages(run.events as TraceEvent[], runId, allAgents);
            setMessages(parsedMessages);
          }
        }
      })
      .catch((err) => {
        console.error('Failed to load run history:', err);
      })
      .finally(() => {
        setLoading(false);
      });
  }, [runId, taskId, propMessages, propStatus]);

  // Use MessageList component for rendering messages
  return (
    <div style={{
      display: 'flex',
      flexDirection: 'column',
      height: '100%',
      overflow: 'hidden',
    }}>
      {/* Header */}
      <div style={{
        padding: 'var(--space-3) var(--space-4)',
        borderBottom: '1px solid var(--separator)',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        flexShrink: 0,
      }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-2)' }}>
          <StatusIcon status={status} />
          <span style={{
            fontSize: 'var(--text-footnote)',
            fontWeight: 'var(--weight-medium)',
            color: 'var(--text-primary)',
          }}>
            {agentName || runId.slice(0, 15) + '...'}
          </span>
          <span style={{
            fontSize: 'var(--text-caption2)',
            color: 'var(--text-tertiary)',
          }}>
            {status === 'running' ? '正在执行...' : formatTime(completedAt || startedAt)}
          </span>
        </div>
        {/* Token usage display */}
        {inputTokens !== undefined && outputTokens !== undefined && (
          <span style={{
            fontSize: 'var(--text-caption1)',
            color: 'var(--text-tertiary)',
          }}>
            {formatTokenUsage(inputTokens, outputTokens)}
          </span>
        )}
      </div>

      {/* Messages area using MessageList */}
      <div style={{
        flex: 1,
        overflow: 'auto',
        padding: 'var(--space-4)',
        background: 'var(--bg-secondary)',
      }}>
        <MessageList
          messages={messages}
          agents={props.agents}
          taskId={taskId}
          loading={loading}
          loadingText="加载 Run 过程..."
          emptyText="暂无消息记录"
          sortPlaceholdersLast={true}
        />
      </div>
    </div>
  );
}