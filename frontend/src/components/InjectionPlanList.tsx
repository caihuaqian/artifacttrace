//! Injection Plan List - 显示上下文注入列表
//!
//! 在 TargetedInputBox 上方显示：
//! - 每项：[注入模式] 文件路径 token数 原因 ✕(移除)
//! - 移除后显示"已移除 xxx 撤销"
//! - 底部显示总 token 数

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { InjectionPlan, InjectMode } from '../services/api';
import { X, Undo } from './Icons';

interface InjectionPlanListProps {
  /// 当前注入计划
  plan: InjectionPlan;
  /// 移除文件回调
  onRemove: (path: string) => void;
  /// 撤销移除回调
  onUndoRemove: (path: string) => void;
  /// 是否展开显示
  expanded: boolean;
  /// 切换展开状态
  onToggleExpand: () => void;
}

/// 格式化 token 数显示
function formatTokens(tokens: number): string {
  if (tokens >= 1000) {
    return `${(tokens / 1000).toFixed(1)}K`;
  }
  return tokens.toString();
}

/// 注入模式显示文本
function getInjectModeText(mode: InjectMode): string {
  switch (mode) {
    case 'full':
      return '全文';
    case 'excerpt':
      return '片段';
    case 'none':
      return '不注入';
    default:
      return mode;
  }
}

/// 注入模式颜色
function getInjectModeColor(mode: InjectMode): string {
  switch (mode) {
    case 'full':
      return 'var(--system-green)';
    case 'excerpt':
      return 'var(--system-orange)';
    case 'none':
      return 'var(--text-tertiary)';
    default:
      return 'var(--text-secondary)';
  }
}

export function InjectionPlanList({
  plan,
  onRemove,
  onUndoRemove,
  expanded,
  onToggleExpand,
}: InjectionPlanListProps) {
  const { t } = useTranslation();
  const [removedPath, setRemovedPath] = useState<string | null>(null);

  // 合并所有注入项，过滤掉已移除的
  const allItems = [...plan.task_items, ...plan.working_items, ...plan.manual_items];
  const injectableItems = allItems.filter(item =>
    item.inject_mode !== 'none' && !plan.removed_items.includes(item.path)
  );

  // 处理移除
  function handleRemove(path: string) {
    onRemove(path);
    setRemovedPath(path);
    // 3秒后自动清除撤销提示
    setTimeout(() => setRemovedPath(null), 3000);
  }

  // 处理撤销
  function handleUndo() {
    if (removedPath) {
      onUndoRemove(removedPath);
      setRemovedPath(null);
    }
  }

  return (
    <div style={{
      marginBottom: 'var(--space-2)',
      fontSize: 'var(--text-caption2)',
    }}>
      {/* 摘要行（折叠时显示） */}
      <div
        onClick={onToggleExpand}
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: 'var(--space-1)',
          cursor: 'pointer',
          color: 'var(--text-secondary)',
          padding: 'var(--space-1)',
          borderRadius: 'var(--radius-sm)',
          background: expanded ? 'var(--bg-secondary)' : 'transparent',
        }}
      >
        <span style={{ fontWeight: 'var(--weight-medium)' }}>
          {t('injectionPlan.contextToInject', '将注入的上下文')}
        </span>
        <span style={{ color: 'var(--text-tertiary)' }}>
          ({injectableItems.length} 项)
        </span>
        <span style={{
          marginLeft: 'auto',
          color: getTokenColor(plan.total_estimated_tokens),
          fontWeight: 'var(--weight-medium)',
        }}>
          {plan.summary}
        </span>
        <span style={{ fontSize: 'var(--text-caption1)' }}>
          {expanded ? '▼' : '▶'}
        </span>
      </div>

      {/* 详细列表（展开时显示） */}
      {expanded && (
        <div style={{
          marginTop: 'var(--space-1)',
          padding: 'var(--space-2)',
          background: 'var(--bg-secondary)',
          borderRadius: 'var(--radius-sm)',
          maxHeight: 200,
          overflow: 'auto',
        }}>
          {/* 移除撤销提示 */}
          {removedPath && (
            <div style={{
              padding: 'var(--space-1) var(--space-2)',
              background: 'rgba(250, 173, 20, 0.1)',
              borderRadius: 'var(--radius-sm)',
              marginBottom: 'var(--space-1)',
              display: 'flex',
              alignItems: 'center',
              gap: 'var(--space-1)',
            }}>
              <span style={{ color: 'var(--system-orange)' }}>
                已移除 {removedPath}
              </span>
              <button
                onClick={handleUndo}
                style={{
                  padding: '1px 4px',
                  border: '1px solid var(--system-orange)',
                  background: 'transparent',
                  color: 'var(--system-orange)',
                  borderRadius: 'var(--radius-sm)',
                  cursor: 'pointer',
                  fontSize: 'var(--text-caption2)',
                  display: 'flex',
                  alignItems: 'center',
                  gap: 2,
                }}
              >
                <Undo size={10} />
                撤销
              </button>
            </div>
          )}

          {/* 注入项列表 */}
          {injectableItems.map((item, index) => (
            <div
              key={`${item.path}-${index}`}
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 'var(--space-1)',
                padding: 'var(--space-1)',
                borderBottom: index < injectableItems.length - 1 ? '1px solid var(--separator)' : 'none',
              }}
            >
              {/* 注入模式 */}
              <span style={{
                padding: '1px 4px',
                background: `${getInjectModeColor(item.inject_mode)}20`,
                color: getInjectModeColor(item.inject_mode),
                borderRadius: 'var(--radius-sm)',
                fontSize: 'var(--text-caption1)',
              }}>
                {getInjectModeText(item.inject_mode)}
              </span>

              {/* 评分 */}
              {item.score > 0 && (
                <span style={{
                  padding: '1px 4px',
                  background: 'rgba(0, 122, 255, 0.1)',
                  color: 'var(--system-blue)',
                  borderRadius: 'var(--radius-sm)',
                  fontSize: 'var(--text-caption1)',
                  fontWeight: 'var(--weight-medium)',
                }}>
                  {item.score}
                </span>
              )}

              {/* 文件路径 */}
              <span style={{
                flex: 1,
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
                color: 'var(--text-primary)',
              }}>
                {item.path}
              </span>

              {/* token 数 */}
              <span style={{
                color: getTokenColor(item.estimated_tokens),
                fontWeight: 'var(--weight-medium)',
              }}>
                {formatTokens(item.estimated_tokens)}
              </span>

              {/* 原因 */}
              <span style={{
                color: 'var(--text-tertiary)',
                fontSize: 'var(--text-caption1)',
              }}>
                {item.reason}
              </span>

              {/* 移除按钮 */}
              <button
                onClick={() => handleRemove(item.path)}
                title={t('injectionPlan.remove', '移除')}
                style={{
                  padding: '1px 2px',
                  border: 'none',
                  background: 'transparent',
                  cursor: 'pointer',
                  color: 'var(--text-tertiary)',
                  fontSize: 'var(--text-caption2)',
                  display: 'flex',
                  alignItems: 'center',
                }}
              >
                <X size={10} />
              </button>
            </div>
          ))}

          {/* 排除的文件 */}
          {plan.excluded_items.length > 0 && (
            <div style={{
              marginTop: 'var(--space-1)',
              padding: 'var(--space-1)',
              background: 'rgba(255, 77, 79, 0.05)',
              borderRadius: 'var(--radius-sm)',
              color: 'var(--text-tertiary)',
            }}>
              <div style={{ fontWeight: 'var(--weight-medium)', marginBottom: 'var(--space-1)' }}>
                {t('injectionPlan.excluded', '已排除的文件')}
              </div>
              {plan.excluded_items.map((item, index) => (
                <div key={index} style={{ fontSize: 'var(--text-caption1)' }}>
                  {item.path}: {item.reason}
                </div>
              ))}
            </div>
          )}

          {/* 底部统计 */}
          <div style={{
            marginTop: 'var(--space-2)',
            display: 'flex',
            justifyContent: 'space-between',
            color: 'var(--text-tertiary)',
            fontSize: 'var(--text-caption1)',
          }}>
            <span>
              {injectableItems.length} 个文件，其中 {
                injectableItems.filter(i => i.inject_mode === 'excerpt').length
              } 个为片段
            </span>
            <span style={{ color: getTokenColor(plan.total_estimated_tokens) }}>
              {plan.summary}
            </span>
          </div>
        </div>
      )}
    </div>
  );
}

/// Token color based on count
function getTokenColor(tokens: number): string {
  if (tokens < 4000) return 'var(--system-green)';
  if (tokens < 8000) return 'var(--system-orange)';
  return 'var(--system-red)';
}