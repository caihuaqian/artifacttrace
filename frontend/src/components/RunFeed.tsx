//! Run Feed - RUN Feed 列表展示
//!
//! 以 RUN 为粒度展示，替代 MessageList
//! 支持向上滚动加载更多历史记录（滚动事件由父组件处理）

import { useRef } from 'react';
import { useTranslation } from 'react-i18next';
import type { RunFeedCard } from '../types/runFeed';
import { RunFeedCardComponent } from './RunFeedCard';
import { Loader2, Inbox } from './Icons';

interface RunFeedProps {
  /// Feed cards (按时间倒序，最新的在前)
  feedCards: RunFeedCard[];
  /// Loading state
  loading?: boolean;
  /// Loading text
  loadingText?: string;
  /// Empty text
  emptyText?: string;
  /// Empty sub text
  emptySubText?: string;
  /// Click callback
  onCardClick?: (card: RunFeedCard) => void;
  /// Stop callback (for running cards)
  onStop?: (card: RunFeedCard) => void;
  /// Delete callback (for completed/failed cards)
  onDelete?: (card: RunFeedCard) => void;
  /// 是否有更多历史记录可加载
  hasMore?: boolean;
  /// 正在加载更多
  loadingMore?: boolean;
}

export function RunFeed({
  feedCards,
  loading,
  loadingText,
  emptyText,
  emptySubText,
  onCardClick,
  onStop,
  onDelete,
  hasMore = false,
  loadingMore = false,
}: RunFeedProps) {
  const { t } = useTranslation();
  const feedEndRef = useRef<HTMLDivElement>(null);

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

  // Empty state
  if (feedCards.length === 0) {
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
        <Inbox size={32} style={{ opacity: 0.3, marginBottom: 'var(--space-2)' }} />
        <div>{emptyText || t('taskDetail.noExecutionRecords')}</div>
        {emptySubText && (
          <div style={{ fontSize: 'var(--text-caption2)', marginTop: 'var(--space-1)', opacity: 0.6 }}>
            {emptySubText}
          </div>
        )}
      </div>
    );
  }

  // Feed list (newest at top, scroll to bottom shows newest)
  // Reverse for display: oldest first in DOM, newest scrolls into view
  const displayCards = [...feedCards].reverse();

  return (
    <div style={{
      display: 'flex',
      flexDirection: 'column',
      gap: 'var(--space-3)',
    }}>
      {/* Load more indicator at top */}
      {hasMore && (
        <div style={{
          display: 'flex',
          justifyContent: 'center',
          padding: 'var(--space-2)',
          color: 'var(--text-tertiary)',
        }}>
          {loadingMore ? (
            <Loader2 size={16} className="animate-spin" />
          ) : (
            <span style={{ fontSize: 'var(--text-caption2)' }}>
              ↑ 向上滚动加载更多
            </span>
          )}
        </div>
      )}
      {displayCards.map((card) => (
        <RunFeedCardComponent
          key={card.runId}
          card={card}
          onClick={onCardClick ? () => onCardClick(card) : undefined}
          onStop={onStop ? () => {
            console.log('[RunFeed] onStop callback for:', card.runId);
            onStop(card);
          } : undefined}
          onDelete={onDelete ? () => {
            console.log('[RunFeed] onDelete callback for:', card.runId);
            onDelete(card);
          } : undefined}
        />
      ))}
      <div ref={feedEndRef} />
    </div>
  );
}

export default RunFeed;