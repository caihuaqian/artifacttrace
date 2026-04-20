//! History Status Bar - 显示历史上下文状态和 Compact 按钮
//!
//! 显示：
//! - History Summary token 数（压缩后的摘要）
//! - Recent History token 数（未总结的历史消息）
//! - 总计 token 数
//! - Compact 按钮

import { useTranslation } from 'react-i18next';
import { compactHistory } from '../services/api';
import { useTaskChannelStore } from '../store/taskChannelStore';
import { Loader2, Compress } from './Icons';
import { App } from 'antd';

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
  const { message } = App.useApp();

  // 从 store 读取 history stats（包含 compactProgress 状态）
  const taskState = useTaskChannelStore((state) => state.taskStates[taskId]);
  const historyStats = taskState?.historyStats;
  const compactProgress = historyStats?.compactProgress;
  const isCompacting = compactProgress?.status === 'pending' || compactProgress?.status === 'running';

  // Handle compact
  async function handleCompact() {
    if (!defaultAgentId || isCompacting) return;

    try {
      console.log('[HistoryStatusBar] Calling compactHistory...');
      const result = await compactHistory(taskId, defaultAgentId, 5);
      console.log('[HistoryStatusBar] compactHistory result:', result);
      console.log('[HistoryStatusBar] result.status:', result.status, 'result.message:', result.message);
      // Handle "skipped" status (no runs to compact)
      if (result.status === 'skipped') {
        console.log('[HistoryStatusBar] Showing toast for skipped status');
        message.info(result.message || t('taskDetail.noRunsToCompact'));
      }
      // compactProgress 状态由 WebSocket 事件控制（compact_started/compact_progress/compact_completed）
    } catch (e) {
      console.error('Compact failed:', e);
      message.warning(t('taskDetail.compactFailed', { error: String(e) }));
    }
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
        title={isCompacting ? `压缩中 ${compactProgress?.progress || 0}%` : t('taskDetail.compactTooltip')}
        className="focus-ring"
        style={{
          padding: 'var(--space-1) var(--space-2)',
          borderRadius: 'var(--radius-sm)',
          display: 'flex',
          alignItems: 'center',
          gap: 'var(--space-1)',
          background: isCompacting ? 'var(--system-blue-transparent)' : 'var(--bg)',
          border: '1px solid var(--separator)',
          color: isCompacting ? 'var(--system-blue)' : 'var(--text-secondary)',
          cursor: isCompacting ? 'not-allowed' : 'pointer',
          fontSize: 'var(--text-caption2)',
        }}
      >
        {isCompacting ? (
          <>
            <Loader2 size={12} className="animate-spin" />
            <span>{compactProgress?.progress || 0}%</span>
          </>
        ) : (
          <>
            <Compress size={12} />
            <span>Compact</span>
          </>
        )}
      </button>
    </div>
  );
}