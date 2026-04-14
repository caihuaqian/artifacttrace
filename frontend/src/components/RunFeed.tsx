//! Run Feed - RUN Feed 列表展示
//!
//! 以 RUN 为粒度展示，替代 MessageList

import { useEffect, useRef } from 'react';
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
}: RunFeedProps) {
  const { t } = useTranslation();
  const feedEndRef = useRef<HTMLDivElement>(null);
  const isFirstRender = useRef(true);

  // Auto-scroll when cards change
  useEffect(() => {
    if (isFirstRender.current) {
      feedEndRef.current?.scrollIntoView({ behavior: 'instant' });
      isFirstRender.current = false;
    } else {
      feedEndRef.current?.scrollIntoView({ behavior: 'smooth' });
    }
  }, [feedCards]);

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
    <div style={{ display: 'flex', flexDirection: 'column', gap: 'var(--space-3)' }}>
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