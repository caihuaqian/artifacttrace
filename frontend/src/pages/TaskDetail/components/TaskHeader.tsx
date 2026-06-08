//! TaskHeader component - shows task info at top with back button and agent status bar

import { useState } from 'react';
import { FolderIcon, ArrowLeft } from '../../../components/Icons';
import { STATUS_COLORS } from '../constants';
import type { Task } from '../../../services/api';
import { createImportRun, type CreateImportRunResponse } from '../../../services/memoryApi';

interface TaskHeaderProps {
  task: Task | null;
  isRunning: boolean;
  activeAgentCount: number;
  onBack: () => void;
  agentStatusBar?: React.ReactNode;
  toolOutputStatusBar?: React.ReactNode;
  t: (key: string, options?: any) => string;
}

export function TaskHeader({ task, isRunning, activeAgentCount, onBack, agentStatusBar, toolOutputStatusBar, t }: TaskHeaderProps) {
  const [importing, setImporting] = useState(false);
  const [importResult, setImportResult] = useState<CreateImportRunResponse | null>(null);
  const [importError, setImportError] = useState<string | null>(null);

  const handleImport = async () => {
    setImporting(true);
    setImportResult(null);
    setImportError(null);
    try {
      const result = await createImportRun([{ source_type: 'qwen' }]);
      setImportResult(result);
    } catch (e: any) {
      setImportError(e.message);
    } finally {
      setImporting(false);
    }
  };

  const getErrorMessage = (msg: string): string => {
    if (msg.includes('Browser is not available')) return t('memoryImport.error.BROWSER_UNAVAILABLE');
    if (msg.includes('login is required')) return t('memoryImport.error.SOURCE_LOGIN_REQUIRED');
    if (msg.includes('Playwright failed')) return t('memoryImport.error.PLAYWRIGHT_FAILED');
    if (msg.includes('Failed to collect')) return t('memoryImport.error.SOURCE_COLLECT_FAILED');
    if (msg.includes('TencentDB-Agent-Memory') || msg.includes('/seed')) {
      return t('memoryImport.error.TENCENTDB_SEED_FAILED');
    }
    if (msg.includes('Unsupported')) return t('memoryImport.error.UNSUPPORTED_SOURCE');
    if (msg.includes('Invalid parameters')) return t('memoryImport.error.INVALID_PARAMS');
    return t('memoryImport.error.default');
  };

  if (!task) return null;

  return (
    <div style={{
      padding: 'var(--space-3) var(--space-4)',
      borderBottom: '1px solid var(--separator)',
      display: 'flex',
      alignItems: 'center',
      justifyContent: 'space-between',
      flexShrink: 0,
      background: 'var(--bg)',
    }}>
      {/* Left: Back button + Task info */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-3)' }}>
        <button
          onClick={onBack}
          className="focus-ring"
          style={{
            padding: 'var(--space-1)',
            border: 'none',
            background: 'transparent',
            cursor: 'pointer',
            color: 'var(--text-secondary)',
            display: 'flex',
            alignItems: 'center',
          }}
        >
          <ArrowLeft size={18} />
        </button>
        <FolderIcon size={18} style={{ color: 'var(--text-tertiary)' }} />
        <div>
          <div style={{
            fontSize: 'var(--text-footnote)',
            fontWeight: 'var(--weight-semibold)',
            color: 'var(--text-primary)',
          }}>
            {task.title || task.id}
          </div>
          <div style={{
            fontSize: 'var(--text-caption2)',
            color: 'var(--text-tertiary)',
            display: 'flex',
            alignItems: 'center',
            gap: 'var(--space-2)',
          }}>
            <span style={{ display: 'flex', alignItems: 'center', gap: 3 }}>
              <span style={{
                width: 5,
                height: 5,
                borderRadius: '50%',
                background: isRunning ? 'var(--system-blue)' : STATUS_COLORS[task.status] || 'var(--text-tertiary)',
              }} />
              {isRunning ? 'running' : task.status || 'idle'}
            </span>
            {activeAgentCount > 0 && (
              <span style={{ color: 'var(--system-blue)' }}>
                {t('taskDetail.agentActive', { count: activeAgentCount })}
              </span>
            )}
          </div>
        </div>
      </div>

      {/* Right: Import button + result + Agent status bar + Tool output status bar */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-2)' }}>
        {/* Import result / error */}
        {importResult && (
          <span style={{ fontSize: 'var(--text-caption2)', color: 'var(--system-green)' }}>
            {t('memoryImport.result.conversations')}: {importResult.conversation_count}
            {' | '}
            {t('memoryImport.result.messages')}: {importResult.message_count}
          </span>
        )}
        {importError && (
          <span style={{ fontSize: 'var(--text-caption2)', color: 'var(--system-red)' }}>
            {getErrorMessage(importError)}
          </span>
        )}

        <button
          onClick={handleImport}
          disabled={importing}
          style={{
            padding: '4px 12px',
            fontSize: 'var(--text-caption2)',
            border: '1px solid var(--separator)',
            borderRadius: 'var(--radius-sm)',
            background: importing ? 'var(--bg-secondary)' : 'var(--bg)',
            cursor: importing ? 'not-allowed' : 'pointer',
            color: 'var(--text-secondary)',
            whiteSpace: 'nowrap',
          }}
        >
          {importing ? t('memoryImport.importing') : t('memoryImport.button')}
        </button>

        {toolOutputStatusBar}
        {agentStatusBar}
      </div>
    </div>
  );
}
