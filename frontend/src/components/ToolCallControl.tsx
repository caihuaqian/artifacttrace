//! Tool Call Control component
//!
//! Provides cancel and background buttons for running tool calls
//! Used in both RunFeedCard and MessageBubble
//!
//! Show delay: Shows controls after 3 seconds (to avoid cluttering short tools like read_file)
//!
//! Logic: We check if the tool call is currently running by comparing startedAt with current time.
//! If startedAt is recent (within reasonable range) and no completed event has arrived,
//! we consider it running. The store's runningToolCall provides the most recent startedAt,
//! but we also accept passed startedAt for historical context.

import { useState, useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { App } from 'antd';
import { useTaskChannelStore } from '../store/taskChannel';
import { toolsCancel, toolsSwitchAsync } from '../services/api';
import type { RunningToolCall } from '../types/runFeed';
import { X, Download } from './Icons';

/// Minimum duration before showing controls (3 seconds)
const SHOW_CONTROLS_DELAY_MS = 3000;

/// Maximum time since startedAt to consider tool still running (5 minutes)
/// If startedAt is older than this, assume tool has completed/failed silently
const MAX_RUNNING_DURATION_MS = 5 * 60 * 1000;

interface ToolCallControlProps {
  /// Tool call ID to control
  toolCallId: string;
  /// Task ID for store lookup
  taskId: string;
  /// Run ID for store lookup
  runId: string;
  /// Optional: runningToolCall info (if already known, skip store lookup)
  runningToolCall?: RunningToolCall;
  /// Optional: startedAt timestamp from message (for historical tool calls)
  /// If provided and recent, consider this tool as running
  startedAt?: number;
}

export function ToolCallControl({
  toolCallId,
  taskId,
  runId,
  runningToolCall,
  startedAt,
}: ToolCallControlProps) {
  const { t } = useTranslation();
  const { message: antdMessage } = App.useApp();

  // Get running tool call from store if not provided
  const storeToolCall = useTaskChannelStore((state) => {
    const taskState = state.taskStates[taskId];
    if (!taskState) return undefined;
    const card = taskState.feedCards.find(c => c.runId === runId);
    return card?.runningToolCall;
  });

  const activeToolCall = runningToolCall || storeToolCall;

  // Determine if this tool call is running:
  // 1. If activeToolCall.id matches our toolCallId, use its startedAt
  // 2. If startedAt prop is provided and recent, use it (for historical messages)
  // 3. Otherwise, consider not running
  const now = Date.now();
  let actualStartedAt = 0;
  let isRunning = false;

  // Check if store's runningToolCall matches our toolCallId
  if (activeToolCall?.id === toolCallId) {
    actualStartedAt = activeToolCall.startedAt;
    isRunning = true;
  } else if (startedAt && (now - startedAt) < MAX_RUNNING_DURATION_MS) {
    // Use passed startedAt if it's recent (within 5 minutes)
    // This handles historical tool calls where store.runningToolCall may not match
    actualStartedAt = startedAt;
    isRunning = true;
  }

  // Track duration
  const [durationMs, setDurationMs] = useState(0);
  useEffect(() => {
    if (!isRunning || !actualStartedAt) {
      setDurationMs(0);
      return;
    }
    setDurationMs(Date.now() - actualStartedAt);
    const interval = setInterval(() => {
      setDurationMs(Date.now() - actualStartedAt);
    }, 1000);
    return () => clearInterval(interval);
  }, [isRunning, actualStartedAt]);

  // Control state
  const [isCancelling, setIsCancelling] = useState(false);
  const [isBackgrounding, setIsBackgrounding] = useState(false);
  const [hidden, setHidden] = useState(false);  // Hide after successful cancel/background

  // Only show controls after 3 seconds
  const showControls = durationMs >= SHOW_CONTROLS_DELAY_MS;

  // Handle cancel
  const handleCancel = async (e: React.MouseEvent) => {
    e.stopPropagation();
    if (isCancelling) return;

    setIsCancelling(true);
    try {
      await toolsCancel(toolCallId);
      antdMessage.success(t('runFeed.toolCancelled'));
      setHidden(true);  // Hide controls after successful cancel
    } catch (err) {
      antdMessage.error(t('runFeed.toolCancelFailed', { error: String(err) }));
    } finally {
      setIsCancelling(false);
    }
  };

  // Handle switch to background
  const handleBackground = async (e: React.MouseEvent) => {
    e.stopPropagation();
    if (isBackgrounding) return;

    setIsBackgrounding(true);
    try {
      const result = await toolsSwitchAsync(toolCallId);
      antdMessage.success(t('runFeed.toolBackgrounded', { bgId: result.tool_context_id.slice(0, 8) }));
      setHidden(true);  // Hide controls after successful background
    } catch (err) {
      antdMessage.error(t('runFeed.toolBackgroundFailed', { error: String(err) }));
    } finally {
      setIsBackgrounding(false);
    }
  };

  // Only show if running AND duration >= 3 seconds AND not hidden
  if (!isRunning || !showControls || hidden) return null;

  return (
    <span style={{
      display: 'inline-flex',
      alignItems: 'center',
      gap: 'var(--space-2)',
      marginLeft: 'var(--space-2)',
    }}>
      {/* Duration */}
      <span style={{
        fontSize: 'var(--text-caption2)',
        color: 'var(--text-tertiary)',
      }}>
        {Math.floor(durationMs / 1000)}s
      </span>

      {/* Cancel button */}
      <button
        onClick={handleCancel}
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
          display: 'inline-flex',
          alignItems: 'center',
          gap: '2px',
          opacity: isCancelling ? 0.6 : 1,
        }}
      >
        <X size={8} />
        {isCancelling ? t('runFeed.cancelling') : t('runFeed.cancel')}
      </button>

      {/* Background button */}
      <button
        onClick={handleBackground}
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
          display: 'inline-flex',
          alignItems: 'center',
          gap: '2px',
          opacity: isBackgrounding ? 0.6 : 1,
        }}
      >
        <Download size={8} />
        {isBackgrounding ? t('runFeed.backgrounding') : t('runFeed.background')}
      </button>
    </span>
  );
}