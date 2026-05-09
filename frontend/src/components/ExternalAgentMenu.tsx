//! External agent dropdown menu component
//!
//! Provides actions for external agents:
//! - Status: Query current status
//! - Update Context: Update agent's context
//! - Takeover: Takeover the session (returns URL/command)
//! - Send Message: Select agent and send message
//! - Delete: Delete the instance

import { useState, useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { message } from 'antd';
import {
  externalAgentsStatus,
  externalAgentsUpdateContext,
  externalAgentsTakeover,
  externalAgentsDelete,
  subscribeTakeoverCompleted,
  type InitializedExternalAgent,
  type TakeoverCompletedEvent,
} from '../services/agentApi';
import { InfoCircle, RefreshCw, GameController, MessageSquare, Trash2 } from './Icons';

interface ExternalAgentMenuProps {
  /// Agent info
  agent: InitializedExternalAgent;
  /// Current task ID
  taskId: string;
  /// Menu position (relative to parent)
  position: { x: number; y: number };
  /// Close menu callback
  onClose: () => void;
  /// Select agent callback (for send message)
  onSelectAgent: (agentId: string) => void;
}

export function ExternalAgentMenu({
  agent,
  taskId,
  position,
  onClose,
  onSelectAgent,
}: ExternalAgentMenuProps) {
  const { t } = useTranslation();
  const [loading, setLoading] = useState<string | null>(null);
  const [pendingTakeoverRunId, setPendingTakeoverRunId] = useState<string | null>(null);

  // Subscribe to takeover_completed events
  useEffect(() => {
    const unsub = subscribeTakeoverCompleted((event: TakeoverCompletedEvent) => {
      // Check if this event is for our pending takeover
      if (pendingTakeoverRunId && event.run_id === pendingTakeoverRunId) {
        console.log('Takeover completed event:', event);
        setPendingTakeoverRunId(null);
        setLoading(null);

        // Handle takeover result based on type
        if (event.takeover_type === 'web' && event.takeover_url) {
          navigator.clipboard.writeText(event.takeover_url);
          message.success(t('agentStatus.takeoverUrlCopied') || '接管链接已复制到剪贴板');
        } else if (event.takeover_type === 'cli' && event.takeover_command) {
          navigator.clipboard.writeText(event.takeover_command);
          message.success(t('agentStatus.takeoverCommandCopied') || '接管命令已复制到剪贴板');
        } else {
          message.info(event.status || 'Takeover completed');
        }
        onClose();
      }
    });
    return unsub;
  }, [pendingTakeoverRunId, t, onClose]);

  // Session status: uninitialized, ready
  const isUninitialized = agent.status === 'uninitialized';

  // Handle status query
  async function handleStatus() {
    setLoading('status');
    try {
      const result = await externalAgentsStatus(taskId, agent.agent_id);
      console.log('Status result:', result);
      message.success(t('agentStatus.status') + ': ' + result.session_status);
    } catch (e) {
      console.error('Status failed:', e);
      message.error(t('agentStatus.statusFailed'));
    } finally {
      setLoading(null);
      onClose();
    }
  }

  // Handle update context
  async function handleUpdateContext() {
    setLoading('updateContext');
    try {
      const result = await externalAgentsUpdateContext(taskId, agent.agent_id);
      console.log('Update context result:', result);
      message.success(t('agentStatus.updateContext') + ' ' + result.status);
    } catch (e) {
      console.error('Update context failed:', e);
      message.error(t('agentStatus.updateContextFailed'));
    } finally {
      setLoading(null);
      onClose();
    }
  }

  // Handle takeover
  async function handleTakeover() {
    setLoading('takeover');
    try {
      const result = await externalAgentsTakeover(taskId, agent.agent_id);
      console.log('Takeover started:', result);

      // Store run_id to match with takeover_completed event
      if (result.run_id) {
        setPendingTakeoverRunId(result.run_id);
        message.info(t('agentStatus.takeoverStarting') || '接管已启动，等待完成...');
      } else {
        // No run_id, something went wrong
        message.error(t('agentStatus.takeoverFailed'));
        setLoading(null);
        onClose();
      }
    } catch (e) {
      console.error('Takeover failed:', e);
      message.error(t('agentStatus.takeoverFailed'));
      setLoading(null);
      onClose();
    }
  }

  // Handle send message (select agent)
  function handleSendMessage() {
    onSelectAgent(agent.agent_id);
    onClose();
  }

  // Handle delete
  async function handleDelete() {
    const confirmed = window.confirm(t('agentStatus.confirmDelete', { name: agent.agent_id }));
    if (!confirmed) return;

    setLoading('delete');
    try {
      await externalAgentsDelete(taskId, agent.agent_id);
      message.success(t('agentStatus.deleteSuccess') || '已删除');
      setLoading(null);
      onClose();
    } catch (e) {
      console.error('Delete failed:', e);
      message.error(t('agentStatus.deleteFailed') || '删除失败');
      setLoading(null);
      onClose();
    }
  }

  return (
    <div
      className="external-agent-menu"
      style={{
        position: 'fixed',
        left: position.x,
        top: position.y,
        zIndex: 1000,
        background: 'var(--bg)',
        border: '1px solid var(--separator)',
        borderRadius: 'var(--radius-sm)',
        boxShadow: '0 2px 8px rgba(0,0,0,0.15)',
        minWidth: 160,
        padding: 'var(--space-1)',
      }}
      onClick={(e) => e.stopPropagation()}
    >
      {/* Status */}
          <button
            onClick={handleStatus}
            disabled={loading !== null}
            style={{
              width: '100%',
              display: 'flex',
              alignItems: 'center',
              gap: 'var(--space-2)',
              padding: 'var(--space-2) var(--space-3)',
              border: 'none',
              background: loading === 'status' ? 'var(--bg-secondary)' : 'transparent',
              cursor: loading !== null ? 'wait' : 'pointer',
              borderRadius: 'var(--radius-sm)',
              fontSize: 'var(--text-footnote)',
              color: 'var(--text-primary)',
              opacity: loading !== null && loading !== 'status' ? 0.5 : 1,
            }}
          >
            <InfoCircle size={14} />
            {loading === 'status' ? '...' : t('agentStatus.status')}
          </button>

          {/* Update Context (only for ready) */}
          {!isUninitialized && (
            <button
              onClick={handleUpdateContext}
              disabled={loading !== null}
              style={{
                width: '100%',
                display: 'flex',
                alignItems: 'center',
                gap: 'var(--space-2)',
                padding: 'var(--space-2) var(--space-3)',
                border: 'none',
                background: loading === 'updateContext' ? 'var(--bg-secondary)' : 'transparent',
                cursor: loading !== null ? 'wait' : 'pointer',
                borderRadius: 'var(--radius-sm)',
                fontSize: 'var(--text-footnote)',
                color: 'var(--text-primary)',
                opacity: loading !== null && loading !== 'updateContext' ? 0.5 : 1,
              }}
            >
              <RefreshCw size={14} />
              {loading === 'updateContext' ? '...' : t('agentStatus.updateContext')}
            </button>
          )}

          {/* Takeover (only for ready) */}
          {!isUninitialized && (
            <button
              onClick={handleTakeover}
              disabled={loading !== null}
              style={{
                width: '100%',
                display: 'flex',
                alignItems: 'center',
                gap: 'var(--space-2)',
                padding: 'var(--space-2) var(--space-3)',
                border: 'none',
                background: loading === 'takeover' ? 'var(--bg-secondary)' : 'transparent',
                cursor: loading !== null ? 'wait' : 'pointer',
                borderRadius: 'var(--radius-sm)',
                fontSize: 'var(--text-footnote)',
                color: 'var(--text-primary)',
                opacity: loading !== null && loading !== 'takeover' ? 0.5 : 1,
              }}
            >
              <GameController size={14} />
              {loading === 'takeover' ? '...' : t('agentStatus.takeover')}
            </button>
          )}

          {/* Send Message (only for ready) */}
          {!isUninitialized && (
            <button
              onClick={handleSendMessage}
              disabled={loading !== null}
              style={{
                width: '100%',
                display: 'flex',
                alignItems: 'center',
                gap: 'var(--space-2)',
                padding: 'var(--space-2) var(--space-3)',
                border: 'none',
                background: 'transparent',
                cursor: loading !== null ? 'wait' : 'pointer',
                borderRadius: 'var(--radius-sm)',
                fontSize: 'var(--text-footnote)',
                color: 'var(--system-blue)',
                opacity: loading !== null ? 0.5 : 1,
              }}
            >
              <MessageSquare size={14} />
              {t('agentStatus.sendMessage')}
            </button>
          )}

          {/* Separator */}
          <div style={{
            height: 1,
            background: 'var(--separator)',
            margin: 'var(--space-1) 0',
          }} />

          {/* Delete */}
          <button
            onClick={handleDelete}
            disabled={loading !== null}
            style={{
              width: '100%',
              display: 'flex',
              alignItems: 'center',
              gap: 'var(--space-2)',
              padding: 'var(--space-2) var(--space-3)',
              border: 'none',
              background: 'transparent',
              cursor: loading !== null ? 'wait' : 'pointer',
              borderRadius: 'var(--radius-sm)',
              fontSize: 'var(--text-footnote)',
              color: 'var(--system-red)',
              opacity: loading !== null ? 0.5 : 1,
            }}
          >
            <Trash2 size={14} />
            {t('agentStatus.delete')}
          </button>
    </div>
  );
}