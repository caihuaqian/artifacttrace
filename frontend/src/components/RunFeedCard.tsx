//! Run Feed Card - 单个 RUN 的展示卡片
//!
//! 展示 RUN 的触发信息、进度、结果等

import { useState, useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { App } from 'antd';
import type { RunFeedCard } from '../types/runFeed';
import { truncateText } from '../types/runFeed';
import { runsStop, runsDelete, toolsCancel, toolsSwitchAsync } from '../services/api';
import { Loader2, Check, XCircle, User, ArrowRightLeft, CornerDownLeft, ChevronDown, ChevronUp, Square, Trash2, Copy, Download, X } from './Icons';

/// 状态图标组件
function StatusIcon({ status }: { status: string }) {
  switch (status) {
    case 'pending':
      return <span style={{ color: 'var(--text-tertiary)' }}>⏳</span>;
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

/// 触发类型图标
function TriggerIcon({ type }: { type: string }) {
  switch (type) {
    case 'user_input':
      return <User size={14} style={{ color: 'var(--system-blue)' }} />;
    case 'agent_request':
      return <ArrowRightLeft size={14} style={{ color: 'var(--system-purple)' }} />;
    case 'agent_return':
      return <CornerDownLeft size={14} style={{ color: 'var(--system-teal)' }} />;
    default:
      return <User size={14} />;
  }
}

/// 获取智能体头像边框颜色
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

/// 格式化时间
function formatTime(ts: number | undefined): string {
  if (!ts) return '';
  const date = new Date(ts);
  return date.toLocaleTimeString('zh-CN', { hour: '2-digit', minute: '2-digit' });
}

/// 格式化持续时间
function formatDuration(start?: number, end?: number, t?: (key: string, options?: any) => string): string {
  if (!start) return '';
  const diff = (end || Date.now()) - start;
  const seconds = Math.floor(diff / 1000);
  if (!t) return seconds < 60 ? `${seconds}秒` : `${Math.floor(seconds / 60)}分${seconds % 60}秒`;
  if (seconds < 60) return t('runFeed.seconds', { count: seconds });
  return t('runFeed.minutesSeconds', { min: Math.floor(seconds / 60), sec: seconds % 60 });
}

interface RunFeedCardProps {
  card: RunFeedCard;
  onClick?: () => void;
  onStop?: () => void;  // Callback after stop
  onDelete?: () => void;  // Callback after delete
}

export function RunFeedCardComponent({ card, onClick, onStop, onDelete }: RunFeedCardProps) {
  const { t } = useTranslation();
  const { modal, message } = App.useApp();
  const [expanded, setExpanded] = useState(false);
  const [replyExpanded, setReplyExpanded] = useState(false);
  const [isStopping, setIsStopping] = useState(false);
  const [isDeleting, setIsDeleting] = useState(false);
  const [isCancellingTool, setIsCancellingTool] = useState(false);
  const [isBackgroundingTool, setIsBackgroundingTool] = useState(false);
  const [toolDurationMs, setToolDurationMs] = useState(0);
  const avatarBorderColor = getAvatarBorderColor(card.agentId);

  // Track tool execution duration
  useEffect(() => {
    if (card.runningToolCall) {
      const interval = setInterval(() => {
        const elapsed = Date.now() - card.runningToolCall!.startedAt;
        setToolDurationMs(elapsed);
      }, 1000);
      return () => clearInterval(interval);
    } else {
      setToolDurationMs(0);
    }
  }, [card.runningToolCall]);

  // Show "background" button immediately when tool is running
  const showBackgroundButton = card.runningToolCall != null;

  // Handle cancel tool
  const handleCancelTool = async (e: React.MouseEvent) => {
    e.stopPropagation();
    if (!card.runningToolCall || isCancellingTool) return;

    setIsCancellingTool(true);
    try {
      await toolsCancel(card.runningToolCall.id);
      message.success(t('runFeed.toolCancelled'));
    } catch (err) {
      message.error(t('runFeed.toolCancelFailed', { error: err }));
    } finally {
      setIsCancellingTool(false);
    }
  };

  // Handle switch to background
  const handleBackgroundTool = async (e: React.MouseEvent) => {
    e.stopPropagation();
    if (!card.runningToolCall || isBackgroundingTool) return;

    setIsBackgroundingTool(true);
    try {
      const result = await toolsSwitchAsync(card.runningToolCall.id);
      message.success(t('runFeed.toolBackgrounded', { bgId: result.tool_context_id.slice(0, 8) }));
    } catch (err) {
      message.error(t('runFeed.toolBackgroundFailed', { error: err }));
    } finally {
      setIsBackgroundingTool(false);
    }
  };

  // Handle stop run
  const handleStop = async (e: React.MouseEvent) => {
    e.stopPropagation();
    if (isStopping) return;

    setIsStopping(true);
    try {
      await runsStop(card.runId);
      message.success(t('runFeed.stopped'));
      onStop?.();
    } catch (err) {
      message.error(t('runFeed.stopFailed', { error: err }));
    } finally {
      setIsStopping(false);
    }
  };

  // Handle delete run
  const handleDelete = (e: React.MouseEvent) => {
    e.stopPropagation();
    if (isDeleting) return;

    modal.confirm({
      title: t('runFeed.deleteConfirmTitle'),
      content: t('runFeed.deleteConfirmContent'),
      okText: t('runFeed.deleteOk'),
      okButtonProps: { danger: true },
      cancelText: t('common.cancel'),
      onOk: async () => {
        setIsDeleting(true);
        console.log('[RunFeedCard] Deleting run:', card.runId);
        try {
          const result = await runsDelete(card.runId);
          console.log('[RunFeedCard] Delete result:', result);
          message.success(t('runFeed.deleted'));
          console.log('[RunFeedCard] Calling onDelete callback');
          onDelete?.();
        } catch (err) {
          console.error('[RunFeedCard] Delete error:', err);
          // 忽略 "Run not found" 错误（可能是 StrictMode 重复调用）
          const errorMsg = String(err);
          if (!errorMsg.includes('not found')) {
            message.error(t('runFeed.deleteFailed', { error: err }));
          }
          // 即使报错也调用 onDelete，因为可能是已经删除过了
          console.log('[RunFeedCard] Calling onDelete callback (after error)');
          onDelete?.();
        } finally {
          setIsDeleting(false);
        }
      },
    });
  };

  // Handle copy trigger content (copy original full prompt)
  const handleCopy = (e: React.MouseEvent) => {
    e.stopPropagation();
    // Copy original prompt if available, otherwise copy displayed content
    const textToCopy = card.originalPrompt || card.triggerContent;
    navigator.clipboard.writeText(textToCopy);
    message.success(t('editor.copied'));
  };

  // 点击进 RunDetail；但如果用户在卡片里选中了文字（要复制），就不跳转。
  // 浏览器在真正点击(mousedown)时会先清空选区，所以正常点击不会误判；
  // 只有拖拽选完文字后的 click 才会带选区 → 拦截。
  const handleCardClick = () => {
    const sel = typeof window !== 'undefined' ? window.getSelection() : null;
    if (sel && sel.toString().trim().length > 0) {
      return;
    }
    onClick?.();
  };

  return (
    <div
      onClick={handleCardClick}
      style={{
        padding: 'var(--space-3) var(--space-4)',
        borderRadius: 'var(--radius-lg)',
        background: 'var(--bg-card)',
        border: '1px solid var(--separator)',
        boxShadow: 'var(--shadow-subtle)',
        cursor: onClick ? 'pointer' : 'default',
      }}
    >
      {/* Header: Agent + Status */}
      <div style={{
        display: 'flex',
        alignItems: 'center',
        gap: 'var(--space-2)',
        marginBottom: 'var(--space-3)',
      }}>
        {/* Avatar */}
        <div style={{
          width: 28,
          height: 28,
          borderRadius: 'var(--radius-sm)',
          background: 'var(--bg)',
          border: `2px solid ${avatarBorderColor}`,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          fontSize: 14,
          flexShrink: 0,
        }}>
          {card.agentAvatar || ''}
        </div>
        {/* Agent name */}
        <span style={{
          fontSize: 'var(--text-footnote)',
          fontWeight: 'var(--weight-medium)',
          color: 'var(--text-primary)',
        }}>
          {card.agentName}
        </span>
        {/* Status icon */}
        <StatusIcon status={card.status} />
        {/* Status text */}
        <span style={{
          fontSize: 'var(--text-caption2)',
          color: card.status === 'failed' ? 'var(--system-red)' : 'var(--text-tertiary)',
        }}>
          {card.status === 'running' ? t('runFeed.statusWorking') : card.status === 'completed' ? t('runFeed.statusCompleted') : card.status === 'failed' ? t('runFeed.statusFailed') : t('runFeed.statusWaiting')}
        </span>
        {/* Time */}
        <span style={{
          fontSize: 'var(--text-caption2)',
          color: 'var(--text-tertiary)',
        }}>
          {formatTime(card.startedAt)}
          {card.status !== 'pending' && (
            <span style={{ marginLeft: 'var(--space-1)' }}>
              · {formatDuration(card.startedAt, card.completedAt, t)}
            </span>
          )}
        </span>
        {/* Action buttons */}
        <div style={{ marginLeft: 'auto', display: 'flex', gap: 'var(--space-1)' }}>
          {/* Copy button */}
          <button
            onClick={handleCopy}
            title={t('editor.copyFileName')}
            style={{
              padding: '2px 6px',
              fontSize: 'var(--text-caption2)',
              color: 'var(--text-tertiary)',
              background: 'transparent',
              border: '1px solid var(--separator)',
              borderRadius: 'var(--radius-sm)',
              cursor: 'pointer',
              display: 'flex',
              alignItems: 'center',
              gap: '2px',
            }}
          >
            <Copy size={10} />
          </button>
          {/* Stop button - only when running */}
          {card.status === 'running' && (
            <button
              onClick={handleStop}
              disabled={isStopping}
              title={t('runFeed.stopRun')}
              style={{
                padding: '2px 6px',
                fontSize: 'var(--text-caption2)',
                color: 'var(--system-red)',
                background: 'transparent',
                border: '1px solid var(--system-red)',
                borderRadius: 'var(--radius-sm)',
                cursor: isStopping ? 'wait' : 'pointer',
                display: 'flex',
                alignItems: 'center',
                gap: '2px',
                opacity: isStopping ? 0.6 : 1,
              }}
            >
              <Square size={10} />
              {isStopping ? t('runFeed.stopping') : t('runFeed.stop')}
            </button>
          )}
          {/* Delete button - only when not running */}
          {card.status !== 'running' && card.status !== 'pending' && (
            <button
              onClick={handleDelete}
              disabled={isDeleting}
              title={t('runFeed.deleteRun')}
              style={{
                padding: '2px 6px',
                fontSize: 'var(--text-caption2)',
                color: 'var(--text-tertiary)',
                background: 'transparent',
                border: '1px solid var(--separator)',
                borderRadius: 'var(--radius-sm)',
                cursor: isDeleting ? 'wait' : 'pointer',
                display: 'flex',
                alignItems: 'center',
                gap: '2px',
              }}
            >
              <Trash2 size={10} />
            </button>
          )}
        </div>
      </div>

      {/* Trigger Section */}
      <div style={{
        display: 'flex',
        alignItems: 'flex-start',
        gap: 'var(--space-2)',
        marginBottom: 'var(--space-2)',
      }}>
        <TriggerIcon type={card.triggerType} />
        <div style={{ flex: 1 }}>
          {/* Source agent info (if agent_request) */}
          {card.triggerType === 'agent_request' && card.sourceAgentName && (
            <span style={{
              fontSize: 'var(--text-caption2)',
              color: 'var(--text-tertiary)',
              marginBottom: 'var(--space-1)',
            }}>
              {t('runFeed.fromAgent', { name: card.sourceAgentName })}
            </span>
          )}
          {/* Source agent info (if agent_return) */}
          {card.triggerType === 'agent_return' && card.sourceAgentName && (
            <span style={{
              fontSize: 'var(--text-caption2)',
              color: 'var(--text-tertiary)',
              marginBottom: 'var(--space-1)',
            }}>
              {t('runFeed.returnFrom', { name: card.sourceAgentName })}
            </span>
          )}
          {/* Trigger content */}
          <div style={{
            fontSize: 'var(--text-footnote)',
            color: 'var(--text-primary)',
            whiteSpace: 'pre-wrap',
            wordBreak: 'break-word',
            ...(expanded ? { maxHeight: 240, overflowY: 'auto' } : {}),
          }} onClick={(e) => e.stopPropagation()}>
            {expanded || card.triggerContent.length <= 100
              ? card.triggerContent
              : truncateText(card.triggerContent, 100)}
          </div>
          {/* Expand button */}
          {card.triggerContent.length > 100 && (
            <button
              onClick={(e) => { e.stopPropagation(); setExpanded(!expanded); }}
              style={{
                padding: '2px 6px',
                fontSize: 'var(--text-caption2)',
                color: 'var(--text-secondary)',
                background: 'transparent',
                border: 'none',
                cursor: 'pointer',
                display: 'flex',
                alignItems: 'center',
                gap: 'var(--space-1)',
              }}
            >
              {expanded ? <ChevronUp size={12} /> : <ChevronDown size={12} />}
              {expanded ? t('runFeed.collapse') : t('runFeed.expand')}
            </button>
          )}
        </div>
      </div>

      {/* Progress Section */}
      {card.status === 'running' && (
        <div style={{
          marginTop: 'var(--space-2)',
          padding: 'var(--space-2)',
          background: 'var(--bg-secondary)',
          borderRadius: 'var(--radius-sm)',
        }}>
          {/* Progress bar */}
          <div style={{
            height: 4,
            background: 'var(--fill-secondary)',
            borderRadius: 'var(--radius-sm)',
            overflow: 'hidden',
          }}>
            <div style={{
              height: '100%',
              width: '40%',
              background: 'var(--system-blue)',
              borderRadius: 'var(--radius-sm)',
              animation: 'pulse 1.5s ease-in-out infinite',
            }} />
          </div>
          {/* Step info */}
          <div style={{
            display: 'flex',
            alignItems: 'center',
            gap: 'var(--space-2)',
            marginTop: 'var(--space-1)',
          }}>
            <span style={{
              fontSize: 'var(--text-caption2)',
              color: 'var(--text-tertiary)',
            }}>
              Step {card.currentStep || 1}
            </span>
            {card.currentAction && (
              <span style={{
                fontSize: 'var(--text-caption2)',
                color: 'var(--system-blue)',
              }}>
                · {card.currentAction}
              </span>
            )}
          </div>
          {/* Tool control buttons */}
          {card.runningToolCall && (
            <div style={{
              display: 'flex',
              alignItems: 'center',
              gap: 'var(--space-2)',
              marginTop: 'var(--space-2)',
            }}>
              {/* Tool duration */}
              <span style={{
                fontSize: 'var(--text-caption2)',
                color: 'var(--text-tertiary)',
              }}>
                {Math.floor(toolDurationMs / 1000)}s
              </span>
              {/* Cancel tool button */}
              <button
                onClick={handleCancelTool}
                disabled={isCancellingTool}
                title={t('runFeed.cancelTool')}
                style={{
                  padding: '2px 6px',
                  fontSize: 'var(--text-caption2)',
                  color: 'var(--system-red)',
                  background: 'transparent',
                  border: '1px solid var(--system-red)',
                  borderRadius: 'var(--radius-sm)',
                  cursor: isCancellingTool ? 'wait' : 'pointer',
                  display: 'flex',
                  alignItems: 'center',
                  gap: '2px',
                  opacity: isCancellingTool ? 0.6 : 1,
                }}
              >
                <X size={10} />
                {isCancellingTool ? t('runFeed.cancelling') : t('runFeed.cancel')}
              </button>
              {/* Background tool button - show after 10 seconds */}
              {showBackgroundButton && (
                <button
                  onClick={handleBackgroundTool}
                  disabled={isBackgroundingTool}
                  title={t('runFeed.toolContext')}
                  style={{
                    padding: '2px 6px',
                    fontSize: 'var(--text-caption2)',
                    color: 'var(--system-purple)',
                    background: 'transparent',
                    border: '1px solid var(--system-purple)',
                    borderRadius: 'var(--radius-sm)',
                    cursor: isBackgroundingTool ? 'wait' : 'pointer',
                    display: 'flex',
                    alignItems: 'center',
                    gap: '2px',
                    opacity: isBackgroundingTool ? 0.6 : 1,
                  }}
                >
                  <Download size={10} />
                  {isBackgroundingTool ? t('runFeed.backgrounding') : t('runFeed.background')}
                </button>
              )}
            </div>
          )}
        </div>
      )}

      {/* Completed Status */}
      {card.status === 'completed' && card.totalSteps !== undefined && (
        <div style={{
          marginTop: 'var(--space-2)',
          fontSize: 'var(--text-caption2)',
          color: 'var(--text-tertiary)',
        }}>
          ✓ 共 {card.totalSteps} Steps
        </div>
      )}

      {/* Result Section */}
      {card.finalResponse && (
        <div style={{
          marginTop: 'var(--space-2)',
          padding: 'var(--space-2)',
          background: card.status === 'failed' ? 'var(--system-red-bg)' : 'var(--bg-secondary)',
          borderRadius: 'var(--radius-sm)',
        }}>
          <div style={{
            fontSize: 'var(--text-footnote)',
            color: card.status === 'failed' ? 'var(--system-red)' : 'var(--text-primary)',
            whiteSpace: 'pre-wrap',
            wordBreak: 'break-word',
            ...(replyExpanded ? { maxHeight: 240, overflowY: 'auto' } : {}),
          }} onClick={(e) => e.stopPropagation()}>
            {replyExpanded ? card.finalResponse : truncateText(card.finalResponse, 200)}
          </div>
          {card.finalResponse.length > 200 && (
            <button
              onClick={(e) => { e.stopPropagation(); setReplyExpanded(!replyExpanded); }}
              style={{
                padding: '2px 6px',
                fontSize: 'var(--text-caption2)',
                color: 'var(--text-secondary)',
                background: 'transparent',
                border: 'none',
                cursor: 'pointer',
                display: 'flex',
                alignItems: 'center',
                gap: 'var(--space-1)',
              }}
            >
              {replyExpanded ? <ChevronUp size={12} /> : <ChevronDown size={12} />}
              {replyExpanded ? t('runFeed.collapse') : t('runFeed.expand')}
            </button>
          )}
        </div>
      )}

      {/* Error Section */}
      {card.status === 'failed' && card.error && (
        <div style={{
          marginTop: 'var(--space-2)',
          padding: 'var(--space-2)',
          background: 'var(--system-red-bg)',
          borderRadius: 'var(--radius-sm)',
          fontSize: 'var(--text-footnote)',
          color: 'var(--system-red)',
        }}>
          ✗ {card.error}
        </div>
      )}
    </div>
  );
}

export default RunFeedCardComponent;