//! BackgroundTool Output Tab Component
//!
//! Displays real-time output from BackgroundTool (shell, http, etc.)
//! - Shows stdout/stderr in terminal-like style
//! - Status bar shows full command, running time, status
//! - Cancel button when running
//! - Shows triggering message (user_message or call_agent)

import { useEffect, useRef, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button, Tag } from 'antd';
import { StopOutlined, CheckCircleOutlined, CloseCircleOutlined, MinusCircleOutlined, LoadingOutlined, MessageOutlined } from '@ant-design/icons';
import { useTaskChannelStore } from '../../store/taskChannel';
import { toolsCancel } from '../../services/api';
import type { Tab } from '../../store/editor/types';
import './BackgroundToolTab.css';

interface Props {
  //! Tab info
  tab: Tab;
  //! Task ID for cancel API
  taskId: string;
}

export default function BackgroundToolTab({ tab, taskId }: Props) {
  const { t } = useTranslation();
  const info = tab.toolContextInfo!;
  const bgId = info.toolContextId;

  //! Subscribe to tool output buffer
  const buffer = useTaskChannelStore(
    state => state.taskStates[taskId]?.toolOutputBuffers[bgId]
  );

  //! Get run state to find triggering message
  const runId = buffer?.runId || info.runId;
  const runState = useTaskChannelStore(
    state => state.taskStates[taskId]?.runs[runId]
  );

  //! Find the triggering message (first user message in run)
  const triggeringMessage = useMemo(() => {
    if (!runState?.messages) return null;
    //! Find first user message
    const userMsg = runState.messages.find(m => m.role === 'user');
    return userMsg;
  }, [runState?.messages]);

  //! Collapsible trigger message panel
  const [showTrigger, setShowTrigger] = useState(true);

  //! Track running time with interval
  const [elapsedTime, setElapsedTime] = useState(0);
  useEffect(() => {
    if (buffer?.status === 'running') {
      const interval = setInterval(() => {
        setElapsedTime(Math.floor((Date.now() - info.startTime) / 1000));
      }, 1000);
      return () => clearInterval(interval);
    } else {
      //! For completed tools, show final elapsed time
      setElapsedTime(Math.floor((Date.now() - info.startTime) / 1000));
    }
  }, [buffer?.status, info.startTime]);

  //! Format running time
  const runningTime = useMemo(() => {
    const elapsed = elapsedTime;
    if (elapsed < 60) return `${elapsed}s`;
    if (elapsed < 3600) return `${Math.floor(elapsed / 60)}m ${elapsed % 60}s`;
    return `${Math.floor(elapsed / 3600)}h ${Math.floor((elapsed % 3600) / 60)}m`;
  }, [elapsedTime]);

  //! Status config
  const statusConfig = {
    running: { color: 'processing', icon: <LoadingOutlined />, text: t('toolOutput.runningStatus') },
    completed: { color: 'success', icon: <CheckCircleOutlined />, text: t('toolOutput.completed') },
    failed: { color: 'error', icon: <CloseCircleOutlined />, text: t('toolOutput.failed') },
    cancelled: { color: 'warning', icon: <MinusCircleOutlined />, text: t('toolOutput.cancelled') },
  };
  const currentStatus = buffer?.status || info.status;
  const statusInfo = statusConfig[currentStatus];

  //! Handle cancel
  const handleCancel = async () => {
    try {
      await toolsCancel(bgId, true);  // true = isBackgroundTool
    } catch (e) {
      console.error('Failed to cancel tool:', e);
    }
  };

  //! Auto-scroll to bottom when output updates
  const outputRef = useRef<HTMLPreElement>(null);
  useEffect(() => {
    if (outputRef.current && buffer?.status === 'running') {
      outputRef.current.scrollTop = outputRef.current.scrollHeight;
    }
  }, [buffer?.output]);

  //! Get output content
  const output = buffer?.output || '';
  const toolName = buffer?.toolName || info.toolName;
  const command = buffer?.command || info.command;

  return (
    <div className="background-tool-tab">
      {/* Triggering message panel (collapsible) */}
      {triggeringMessage && (
        <div className="bg-trigger-panel">
          <div
            className="bg-trigger-header"
            onClick={() => setShowTrigger(!showTrigger)}
          >
            <MessageOutlined style={{ fontSize: 12, color: 'var(--text-secondary)' }} />
            <span className="bg-trigger-title">
              {t('toolOutput.triggerMessage')}
            </span>
            <span className="bg-trigger-agent">
              {runState?.agentName || ''}
            </span>
            <span style={{ marginLeft: 'auto', color: 'var(--text-tertiary)', fontSize: 10 }}>
              {showTrigger ? '▼' : '▶'}
            </span>
          </div>
          {showTrigger && (
            <div className="bg-trigger-content">
              {triggeringMessage.content}
            </div>
          )}
        </div>
      )}

      {/* Output area - terminal style */}
      <pre ref={outputRef} className="bg-output-area">
        {output || t('toolOutput.waiting')}
      </pre>

      {/* Status bar - similar to EditorStatusBar */}
      <div className="bg-status-bar">
        <div className="bg-status-left">
          {/* Tool name */}
          <span className="bg-tool-name">[{toolName}]</span>
          <span className="status-separator">|</span>
          {/* Full command */}
          <span className="bg-command-full" title={command}>
            {command}
          </span>
          <span className="status-separator">|</span>
          {/* Running time */}
          <span className="bg-time">{runningTime}</span>
          <span className="status-separator">|</span>
          {/* Status tag */}
          <Tag color={statusInfo.color}>
            {statusInfo.icon}
            {statusInfo.text}
          </Tag>
        </div>
        <div className="bg-status-right">
          {/* Cancel button when running */}
          {currentStatus === 'running' && (
            <Button size="small" danger icon={<StopOutlined />} onClick={handleCancel}>
              {t('toolOutput.cancel')}
            </Button>
          )}
        </div>
      </div>
    </div>
  );
}