//! Artifact Trace 抽屉组件
//!
//! 以侧边抽屉形式展示 Artifact 的形成历程

import { useState, useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { runsHistory } from '../services/api';
import {
  filterEventsForArtifact,
  formatTimelineTime,
  getStepTypeText,
  getStepTypeColor,
  type ArtifactTraceData,
  type TimelineItem,
} from '../utils/artifactTrace';
import { X, GitBranch, FileIcon, User, Loader2 } from './Icons';

interface ArtifactTraceDrawerProps {
  /// 是否显示
  visible: boolean;
  /// 关闭回调
  onClose: () => void;
  /// Task ID
  taskId: string;
  /// Artifact 文件路径
  artifactPath: string;
}

export function ArtifactTraceDrawer({ visible, onClose, taskId, artifactPath }: ArtifactTraceDrawerProps) {
  const { t } = useTranslation();
  const [loading, setLoading] = useState(false);
  const [data, setData] = useState<ArtifactTraceData | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [selectedItem, setSelectedItem] = useState<TimelineItem | null>(null);

  // 加载 trace 数据
  useEffect(() => {
    if (!visible || !taskId || !artifactPath) return;

    setLoading(true);
    setError(null);

    runsHistory({ task_id: taskId, count: 50 })
      .then((result) => {
        // 将 runs.history 返回的数据转换为 TraceEventLike 数组
        const allEvents: any[] = [];
        for (const run of result.runs) {
          if (run.events && Array.isArray(run.events)) {
            for (const event of run.events) {
              // 注入 run_id 和 agent_name
              allEvents.push({
                ...event,
                run_id: run.id,
              });
            }
          }
        }

        const traceData = filterEventsForArtifact(allEvents, artifactPath);
        setData(traceData);
      })
      .catch((e) => {
        console.error('Failed to load trace:', e);
        setError(t('trace.loadTraceFailed'));
      })
      .finally(() => {
        setLoading(false);
      });
  }, [visible, taskId, artifactPath, t]);

  // 重置选中项
  useEffect(() => {
    if (!visible) {
      setSelectedItem(null);
    }
  }, [visible]);

  if (!visible) return null;

  const fileName = artifactPath.split('/').pop() || artifactPath;
  const ext = artifactPath.split('.').pop() || '';

  return (
    <>
      {/* Backdrop */}
      <div
        onClick={onClose}
        style={{
          position: 'fixed',
          top: 0,
          left: 0,
          right: 0,
          bottom: 0,
          background: 'rgba(0, 0, 0, 0.3)',
          zIndex: 1000,
        }}
      />

      {/* Drawer */}
      <div
        style={{
          position: 'fixed',
          top: 0,
          right: 0,
          bottom: 0,
          width: 480,
          background: 'var(--bg)',
          boxShadow: '-2px 0 8px rgba(0, 0, 0, 0.15)',
          zIndex: 1001,
          display: 'flex',
          flexDirection: 'column',
          overflow: 'hidden',
        }}
      >
        {/* Header */}
        <div
          style={{
            padding: 'var(--space-3) var(--space-4)',
            borderBottom: '1px solid var(--separator)',
            display: 'flex',
            alignItems: 'center',
            gap: 'var(--space-3)',
          }}
        >
          <GitBranch size={18} style={{ color: 'var(--system-purple)' }} />
          <span style={{ fontSize: 'var(--text-body)', fontWeight: 'var(--weight-semibold)', flex: 1 }}>
            Artifact Trace
          </span>
          <button
            onClick={onClose}
            style={{
              padding: 'var(--space-1)',
              border: 'none',
              background: 'transparent',
              cursor: 'pointer',
              color: 'var(--text-secondary)',
            }}
          >
            <X size={18} />
          </button>
        </div>

        {/* Content */}
        <div style={{ flex: 1, overflow: 'auto', padding: 'var(--space-4)' }}>
          {loading ? (
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', padding: 'var(--space-8)', gap: 'var(--space-2)', color: 'var(--text-tertiary)' }}>
              <Loader2 size={16} className="animate-spin" />
              <span>{t('common.loading')}</span>
            </div>
          ) : error ? (
            <div style={{ color: 'var(--system-red)', textAlign: 'center', padding: 'var(--space-8)' }}>
              {error}
            </div>
          ) : data ? (
            <>
              {/* 基本信息 */}
              <section style={{ marginBottom: 'var(--space-4)' }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-2)', marginBottom: 'var(--space-2)' }}>
                  <FileIcon size={16} ext={ext} />
                  <span style={{ fontSize: 'var(--text-body)', fontWeight: 'var(--weight-medium)' }}>
                    {fileName}
                  </span>
                </div>
                <div style={{ fontSize: 'var(--text-caption1)', color: 'var(--text-tertiary)' }}>
                  {artifactPath}
                </div>
              </section>

              {/* 摘要 */}
              <section style={{ marginBottom: 'var(--space-4)', padding: 'var(--space-3)', background: 'var(--fill-tertiary)', borderRadius: 'var(--radius-sm)' }}>
                <div style={{ fontSize: 'var(--text-footnote)', color: 'var(--text-secondary)', lineHeight: 1.5 }}>
                  {data.summary}
                </div>
              </section>

              {/* 时间线 */}
              <section style={{ marginBottom: 'var(--space-4)' }}>
                <h3 style={{ fontSize: 'var(--text-footnote)', fontWeight: 'var(--weight-semibold)', marginBottom: 'var(--space-3)', color: 'var(--text-secondary)' }}>
                  {t('trace.formationSteps')} ({data.timeline.length})
                </h3>
                {data.timeline.length === 0 ? (
                  <div style={{ color: 'var(--text-tertiary)', fontSize: 'var(--text-caption1)', textAlign: 'center', padding: 'var(--space-4)' }}>
                    {t('trace.noChangeRecords')}
                  </div>
                ) : (
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 'var(--space-1)' }}>
                    {data.timeline.map((item, idx) => (
                      <TimelineItemView
                        key={idx}
                        item={item}
                        selected={selectedItem === item}
                        onClick={() => setSelectedItem(selectedItem === item ? null : item)}
                      />
                    ))}
                  </div>
                )}
              </section>

              {/* 上游输入 */}
              {data.upstream.length > 0 && (
                <section style={{ marginBottom: 'var(--space-4)' }}>
                  <h3 style={{ fontSize: 'var(--text-footnote)', fontWeight: 'var(--weight-semibold)', marginBottom: 'var(--space-2)', color: 'var(--text-secondary)' }}>
                    {t('trace.upstreamInputs')} ({data.upstream.length})
                  </h3>
                  <div style={{ display: 'flex', flexWrap: 'wrap', gap: 'var(--space-2)' }}>
                    {data.upstream.map((item, idx) => (
                      <span
                        key={idx}
                        style={{
                          padding: 'var(--space-1) var(--space-2)',
                          background: 'var(--fill-secondary)',
                          borderRadius: 'var(--radius-sm)',
                          fontSize: 'var(--text-caption2)',
                          color: 'var(--text-secondary)',
                        }}
                      >
                        {item.name}
                      </span>
                    ))}
                  </div>
                </section>
              )}

              {/* 证据详情 */}
              {selectedItem && (
                <section style={{ marginBottom: 'var(--space-4)', padding: 'var(--space-3)', background: 'var(--fill-tertiary)', borderRadius: 'var(--radius-sm)' }}>
                  <h3 style={{ fontSize: 'var(--text-footnote)', fontWeight: 'var(--weight-semibold)', marginBottom: 'var(--space-2)', color: 'var(--text-secondary)' }}>
                    {t('trace.evidenceDetail')}
                  </h3>
                  <div style={{ fontSize: 'var(--text-caption1)', color: 'var(--text-secondary)' }}>
                    <div style={{ marginBottom: 'var(--space-1)' }}>
                      <strong>Run ID:</strong> {selectedItem.runId}
                    </div>
                    <div style={{ marginBottom: 'var(--space-1)' }}>
                      <strong>执行者:</strong> {selectedItem.executor}
                    </div>
                    <div style={{ marginBottom: 'var(--space-1)' }}>
                      <strong>时间:</strong> {formatTimelineTime(selectedItem.time)}
                    </div>
                    <div style={{ marginBottom: 'var(--space-1)' }}>
                      <strong>操作:</strong> {selectedItem.summary}
                    </div>
                    {selectedItem.inputs && selectedItem.inputs.length > 0 && (
                      <div style={{ marginBottom: 'var(--space-1)' }}>
                        <strong>输入:</strong> {selectedItem.inputs.join(', ')}
                      </div>
                    )}
                  </div>
                </section>
              )}
            </>
          ) : null}
        </div>
      </div>
    </>
  );
}

/// 时间线项视图
function TimelineItemView({ item, selected, onClick }: { item: TimelineItem; selected: boolean; onClick: () => void }) {
  return (
    <div
      onClick={onClick}
      style={{
        display: 'flex',
        alignItems: 'flex-start',
        gap: 'var(--space-3)',
        padding: 'var(--space-2) var(--space-3)',
        borderRadius: 'var(--radius-sm)',
        cursor: 'pointer',
        background: selected ? 'var(--system-blue-muted)' : 'transparent',
        transition: 'background 0.1s',
      }}
    >
      {/* 步骤类型标签 */}
      <span
        style={{
          padding: '2px 6px',
          borderRadius: 'var(--radius-sm)',
          fontSize: 'var(--text-caption2)',
          fontWeight: 'var(--weight-medium)',
          background: getStepTypeColor(item.stepType) + '20',
          color: getStepTypeColor(item.stepType),
          whiteSpace: 'nowrap',
        }}
      >
        {getStepTypeText(item.stepType)}
      </span>

      {/* 内容 */}
      <div style={{ flex: 1, minWidth: 0 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-2)', marginBottom: 'var(--space-1)' }}>
          <User size={12} style={{ color: 'var(--text-tertiary)' }} />
          <span style={{ fontSize: 'var(--text-footnote)', color: 'var(--text-primary)' }}>
            {item.executor}
          </span>
        </div>
        <div style={{ fontSize: 'var(--text-caption1)', color: 'var(--text-tertiary)' }}>
          {item.summary} · {formatTimelineTime(item.time)}
        </div>
      </div>
    </div>
  );
}