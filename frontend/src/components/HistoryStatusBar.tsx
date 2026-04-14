//! History Status Bar - 显示历史上下文状态和 Compact 按钮
//!
//! 显示：
//! - History Summary token 数（压缩后的摘要）
//! - Recent History token 数（未总结的历史消息）
//! - 总计 token 数
//! - Compact 按钮

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { compactHistory } from '../services/api';
import { useTaskChannelStore } from '../store/taskChannelStore';
import { Loader2, Compress } from './Icons';

/// Format token number for display
function formatToken(n: number): string {
  if (n >= 1000000) return (n / 1000000).toFixed(1) + 'm';
  if (n >= 1000) return (n / 1000).toFixed(1) + 'k';
  return n.toString();
}

/// Get token color based on count
function getTokenColor(tokens: number): string {
  if (tokens < 4000) return 'var(--system-green)';
  if (tokens < 8000) return 'var(--system-orange)';
  if (tokens < 16000) return 'var(--system-orange)';
  return 'var(--system-red)';
}

interface HistoryStatusBarProps {
  /// 当前任务 ID
  taskId: string;
  /// 默认 Agent ID（用于 Compact）
  defaultAgentId?: string;
}

export function HistoryStatusBar({ taskId, defaultAgentId }: HistoryStatusBarProps) {
  const { t } = useTranslation();
  const [isCompacting, setIsCompacting] = useState(false);

  // 从 store 读取 history stats
  const taskState = useTaskChannelStore((state) => state.taskStates[taskId]);
  const historyStats = taskState?.historyStats;

  // Handle compact
  async function handleCompact() {
    if (!defaultAgentId) return;

    setIsCompacting(true);
    try {
      const result = await compactHistory(taskId, defaultAgentId, 5);
      if (result.message) {
        alert(result.message);
      }
      // Stats update will come from backend via WebSocket
    } catch (e) {
      console.error('Compact failed:', e);
      alert(t('taskDetail.compactFailed', { error: String(e) }));
    }
    setIsCompacting(false);
  }

  if (!historyStats) {
    return null;
  }

  return (
    <div style={{
      padding: 'var(--space-2) var(--space-4)',
      borderBottom: '1px solid var(--separator)',
      flexShrink: 0,
      background: 'var(--bg-secondary)',
      display: 'flex',
      alignItems: 'center',
      justifyContent: 'space-between',
      fontSize: 'var(--text-caption2)',
    }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-4)' }}>
        {/* History Summary */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-1)' }}>
          <span style={{ color: 'var(--text-tertiary)' }}>{t('taskDetail.summary')}</span>
          <span style={{ color: historyStats.hasSummary ? getTokenColor(historyStats.historySummaryTokens) : 'var(--text-tertiary)' }}>
            {historyStats.hasSummary ? `~${formatToken(historyStats.historySummaryTokens)}` : t('taskDetail.summaryNone')}
          </span>
        </div>

        {/* Recent History */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-1)' }}>
          <span style={{ color: 'var(--text-tertiary)' }}>{t('taskDetail.uncompressedMessages')}</span>
          <span style={{ color: getTokenColor(historyStats.historyMessagesTokens) }}>
            ~{formatToken(historyStats.historyMessagesTokens)}
            {historyStats.recentMessagesCount > 0 && (
              <span style={{ color: 'var(--text-tertiary)', marginLeft: 4 }}>
                {t('taskDetail.messagesCount', { count: historyStats.recentMessagesCount })}
              </span>
            )}
          </span>
        </div>

        {/* Total */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-1)' }}>
          <span style={{ color: 'var(--text-tertiary)' }}>{t('taskDetail.total')}</span>
          <span style={{ color: getTokenColor(historyStats.historySummaryTokens + historyStats.historyMessagesTokens), fontWeight: 'var(--weight-medium)' }}>
            ~{formatToken(historyStats.historySummaryTokens + historyStats.historyMessagesTokens)}
          </span>
        </div>
      </div>

      {/* Compact 按钮 */}
      <button
        onClick={handleCompact}
        disabled={isCompacting}
        title={t('taskDetail.compactTooltip')}
        className="focus-ring"
        style={{
          padding: 'var(--space-1) var(--space-2)',
          borderRadius: 'var(--radius-sm)',
          display: 'flex',
          alignItems: 'center',
          gap: 'var(--space-1)',
          background: 'var(--bg)',
          border: '1px solid var(--separator)',
          color: 'var(--text-secondary)',
          cursor: 'pointer',
          fontSize: 'var(--text-caption2)',
        }}
      >
        {isCompacting ? (
          <Loader2 size={12} className="animate-spin" />
        ) : (
          <Compress size={12} />
        )}
        <span>Compact</span>
      </button>
    </div>
  );
}