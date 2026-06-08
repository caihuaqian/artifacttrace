//! Artifacts List page - 产物卡片列表页
//!
//! 功能:
//! - 顶部显示统计和搜索
//! - 卡片网格展示产物
//! - 前端分页
//! - 点击卡片进入详情页或追踪页
//! - 知识库同步功能

import { useEffect, useState, useMemo, useCallback } from 'react';
import { useNavigate } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import {
  artifactsGlobalList,
  artifactsFilters,
  knowledgeStatus,
  knowledgeSync,
  knowledgeRefreshToken,
  knowledgeList as fetchKnowledgeList,
} from '../services/api';
import type { ArtifactRecord, ArtifactsFiltersResponse, KnowledgeStatusResponse } from '../services/api';
import { connectWs } from '../services/ws';
import { FileIcon, Loader2, Search, ChevronLeft, ChevronRight, RefreshCw, GitBranch, Cloud, CloudOff, Check } from '../components/Icons';

/// Get file extension icon color
function getExtensionColor(ext: string): string {
  const colors: Record<string, string> = {
    'md': 'var(--system-blue)',
    'txt': 'var(--text-secondary)',
    'json': 'var(--system-orange)',
    'yaml': 'var(--system-green)',
    'yml': 'var(--system-green)',
    'py': 'var(--system-blue)',
    'rs': 'var(--system-orange)',
    'ts': 'var(--system-blue)',
    'tsx': 'var(--system-blue)',
    'js': 'var(--system-yellow)',
    'jsx': 'var(--system-yellow)',
    'html': 'var(--system-orange)',
    'css': 'var(--system-purple)',
    'png': 'var(--system-pink)',
    'jpg': 'var(--system-pink)',
    'jpeg': 'var(--system-pink)',
    'gif': 'var(--system-pink)',
    'svg': 'var(--system-teal)',
    'pdf': 'var(--system-red)',
  };
  return colors[ext.toLowerCase()] || 'var(--text-tertiary)';
}

/// Format file size
function formatSize(bytes: number | undefined): string {
  if (!bytes) return '-';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

/// Artifact card component
function ArtifactCard({ artifact, onClick, onTrace, viewTraceTitle }: {
  artifact: ArtifactRecord;
  onClick: () => void;
  onTrace: () => void;
  viewTraceTitle: string;
}) {
  const ext = artifact.name.split('.').pop() || '';
  const extColor = getExtensionColor(ext);

  return (
    <div
      style={{
        padding: 'var(--space-4)',
        background: 'var(--bg-card)',
        border: '1px solid var(--separator)',
        borderRadius: 'var(--radius-md)',
        transition: 'box-shadow 0.15s ease, border-color 0.15s ease',
      }}
      onMouseEnter={(e) => {
        e.currentTarget.style.boxShadow = 'var(--shadow-card)';
        e.currentTarget.style.borderColor = 'var(--accent)';
      }}
      onMouseLeave={(e) => {
        e.currentTarget.style.boxShadow = 'none';
        e.currentTarget.style.borderColor = 'var(--separator)';
      }}
    >
      {/* Header: icon + name */}
      <button
        onClick={onClick}
        className="focus-ring"
        style={{
          width: '100%',
          display: 'flex',
          alignItems: 'flex-start',
          gap: 'var(--space-3)',
          marginBottom: 'var(--space-3)',
          background: 'none',
          border: 'none',
          cursor: 'pointer',
          textAlign: 'left',
          padding: 0,
        }}
      >
        <FileIcon size={24} style={{ color: extColor, flexShrink: 0, marginTop: 2 }} />
        <div style={{ flex: 1, minWidth: 0 }}>
          <div style={{
            fontSize: 'var(--text-subheadline)',
            fontWeight: 'var(--weight-semibold)',
            color: 'var(--text-primary)',
            whiteSpace: 'nowrap',
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            marginBottom: 'var(--space-1)',
          }}>
            {artifact.name}
          </div>
          <div style={{
            fontSize: 'var(--text-caption2)',
            color: 'var(--text-tertiary)',
            whiteSpace: 'nowrap',
            overflow: 'hidden',
            textOverflow: 'ellipsis',
          }}>
            {artifact.path}
          </div>
        </div>
      </button>

      {/* Meta info */}
      <div style={{
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        paddingTop: 'var(--space-3)',
        borderTop: '1px solid var(--separator)',
      }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-2)' }}>
          {artifact.task_id && (
            <span style={{
              fontSize: 'var(--text-caption2)',
              color: 'var(--system-blue)',
              background: 'var(--accent-fill)',
              padding: '2px 6px',
              borderRadius: 'var(--radius-xs)',
            }}>
              {artifact.task_id}
            </span>
          )}
          <span style={{
            fontSize: 'var(--text-caption2)',
            color: 'var(--text-tertiary)',
          }}>
            {formatSize(artifact.size)}
          </span>
        </div>
        <button
          onClick={onTrace}
          className="focus-ring"
          title={viewTraceTitle}
          style={{
            padding: 'var(--space-1)',
            background: 'transparent',
            border: 'none',
            borderRadius: 'var(--radius-sm)',
            cursor: 'pointer',
            color: 'var(--text-secondary)',
            display: 'flex',
            alignItems: 'center',
          }}
        >
          <GitBranch size={14} />
        </button>
      </div>
    </div>
  );
}

/// Pagination component
function Pagination({ currentPage, totalPages, onPageChange }: {
  currentPage: number;
  totalPages: number;
  onPageChange: (page: number) => void;
}) {
  if (totalPages <= 1) return null;

  return (
    <div style={{
      display: 'flex',
      alignItems: 'center',
      justifyContent: 'center',
      gap: 'var(--space-2)',
      padding: 'var(--space-4)',
    }}>
      <button
        onClick={() => onPageChange(currentPage - 1)}
        disabled={currentPage <= 1}
        className="focus-ring"
        style={{
          padding: 'var(--space-1) var(--space-2)',
          background: 'var(--fill-tertiary)',
          border: 'none',
          borderRadius: 'var(--radius-sm)',
          cursor: currentPage > 1 ? 'pointer' : 'not-allowed',
          opacity: currentPage > 1 ? 1 : 0.5,
          display: 'flex',
          alignItems: 'center',
        }}
      >
        <ChevronLeft size={16} />
      </button>
      <span style={{
        fontSize: 'var(--text-caption1)',
        color: 'var(--text-secondary)',
        padding: '0 var(--space-2)',
      }}>
        {currentPage} / {totalPages}
      </span>
      <button
        onClick={() => onPageChange(currentPage + 1)}
        disabled={currentPage >= totalPages}
        className="focus-ring"
        style={{
          padding: 'var(--space-1) var(--space-2)',
          background: 'var(--fill-tertiary)',
          border: 'none',
          borderRadius: 'var(--radius-sm)',
          cursor: currentPage < totalPages ? 'pointer' : 'not-allowed',
          opacity: currentPage < totalPages ? 1 : 0.5,
          display: 'flex',
          alignItems: 'center',
        }}
      >
        <ChevronRight size={16} />
      </button>
    </div>
  );
}

export default function ArtifactsPage() {
  const navigate = useNavigate();
  const { t } = useTranslation();
  const [loading, setLoading] = useState(true);
  const [connecting, setConnecting] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [artifacts, setArtifacts] = useState<ArtifactRecord[]>([]);

  // Filters
  const [search, setSearch] = useState('');
  const [selectedTask, setSelectedTask] = useState<string | undefined>();
  const [filterOptions, setFilterOptions] = useState<ArtifactsFiltersResponse>({
    task_ids: [],
    extensions: [],
    roles: [],
  });

  // Pagination
  const [currentPage, setCurrentPage] = useState(1);
  const pageSize = 12; // 12 cards per page (3 rows of 4)

  // Knowledge sync state
  const [syncStatus, setSyncStatus] = useState<KnowledgeStatusResponse | null>(null);
  const [syncing, setSyncing] = useState(false);
  const [syncError, setSyncError] = useState<string | null>(null);

  // Knowledge selection state
  const [selectedKnowledgeId, setSelectedKnowledgeId] = useState<string | null>(() => {
    return localStorage.getItem('selected_knowledge_id');
  });
  const [selectedKnowledgeName, setSelectedKnowledgeName] = useState<string | null>(() => {
    return localStorage.getItem('selected_knowledge_name');
  });
  const [showKnowledgeSelector, setShowKnowledgeSelector] = useState(false);
  const [knowledgeList, setKnowledgeList] = useState<{id: string; name: string}[]>([]);
  const [loadingKnowledgeList, setLoadingKnowledgeList] = useState(false);

  // Initialize WebSocket connection
  useEffect(() => {
    initWs();
  }, []);

  async function initWs() {
    try {
      await connectWs();
      setConnecting(false);
      loadFilters();
      loadArtifacts();
    } catch (e) {
      setConnecting(false);
      setError(t('common.connectionFailed'));
      setLoading(false);
    }
  }

  async function loadFilters() {
    try {
      const filters = await artifactsFilters();
      setFilterOptions(filters);
    } catch (err) {
      console.error('Failed to load filters:', err);
    }
  }

  const loadArtifacts = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const result = await artifactsGlobalList({
        task_id: selectedTask,
        search: search || undefined,
        offset: 0,
        limit: 1000, // Load all, paginate on frontend
      });
      setArtifacts(result.artifacts);
    } catch (err) {
      console.error('Failed to load artifacts:', err);
      setError(t('artifacts.loadFailed'));
    } finally {
      setLoading(false);
    }
  }, [selectedTask, search, t]);

  useEffect(() => {
    if (!connecting) {
      loadArtifacts();
      loadSyncStatus();
    }
  }, [loadArtifacts, connecting]);

  // Load knowledge sync status
  async function loadSyncStatus() {
    try {
      const status = await knowledgeStatus();
      setSyncStatus(status);
      setSyncError(null);
    } catch (err) {
      console.error('Failed to load sync status:', err);
    }
  }

  // Handle sync button click
  async function handleSync() {
    if (syncing) return;

    // Check if knowledge is selected
    if (!selectedKnowledgeId) {
      // Load knowledge list and show selector
      await loadKnowledgeListAndShowSelector();
      return;
    }

    // Check if has web_token
    if (!syncStatus?.has_web_token) {
      // Try to refresh token first
      setSyncing(true);
      setSyncError(null);
      try {
        const refreshResult = await knowledgeRefreshToken();
        if (!refreshResult.success) {
          setSyncError(refreshResult.error || 'Failed to refresh token');
          setSyncing(false);
          return;
        }
        // Refresh sync status after token refresh
        await loadSyncStatus();
      } catch (err) {
        setSyncError('Failed to refresh token');
        setSyncing(false);
        return;
      }
    }

    // Perform sync with selected knowledge_id
    setSyncing(true);
    setSyncError(null);
    try {
      const result = await knowledgeSync({ knowledge_id: selectedKnowledgeId });
      if (!result.success) {
        setSyncError(result.error || 'Sync failed');
      } else {
        // Refresh sync status after sync
        await loadSyncStatus();
      }
    } catch (err) {
      console.error('Sync failed:', err);
      setSyncError('Sync failed');
    } finally {
      setSyncing(false);
    }
  }

  // Load knowledge list and show selector
  async function loadKnowledgeListAndShowSelector() {
    setLoadingKnowledgeList(true);
    try {
      const result = await fetchKnowledgeList();
      if (result.success) {
        setKnowledgeList(result.items);
        setShowKnowledgeSelector(true);
      } else {
        setSyncError(result.error || 'Failed to load knowledge list');
      }
    } catch (err) {
      console.error('Failed to load knowledge list:', err);
      setSyncError('Failed to load knowledge list');
    } finally {
      setLoadingKnowledgeList(false);
    }
  }

  // Handle knowledge selection
  function handleSelectKnowledge(knowledge: { id: string; name: string }) {
    setSelectedKnowledgeId(knowledge.id);
    setSelectedKnowledgeName(knowledge.name);
    localStorage.setItem('selected_knowledge_id', knowledge.id);
    localStorage.setItem('selected_knowledge_name', knowledge.name);
    setShowKnowledgeSelector(false);
  }

  // Handle clicking on knowledge name to change
  async function handleKnowledgeClick() {
    await loadKnowledgeListAndShowSelector();
  }

  // Filter artifacts by search and task
  const filteredArtifacts = useMemo(() => {
    let result = artifacts;
    if (selectedTask) {
      result = result.filter(a => a.task_id === selectedTask);
    }
    if (search.trim()) {
      const query = search.toLowerCase();
      result = result.filter(a =>
        a.name.toLowerCase().includes(query) ||
        a.path.toLowerCase().includes(query)
      );
    }
    return result;
  }, [artifacts, selectedTask, search]);

  // Paginate filtered artifacts
  const totalPages = Math.ceil(filteredArtifacts.length / pageSize);
  const paginatedArtifacts = useMemo(() => {
    const start = (currentPage - 1) * pageSize;
    return filteredArtifacts.slice(start, start + pageSize);
  }, [filteredArtifacts, currentPage, pageSize]);

  // Reset to page 1 when filters change
  useEffect(() => {
    setCurrentPage(1);
  }, [search, selectedTask]);

  // Navigate to artifact detail or trace
  function handleArtifactClick(artifact: ArtifactRecord) {
    navigate(`/artifacts/${artifact.id}`);
  }

  function handleTraceClick(artifact: ArtifactRecord) {
    navigate(`/trace?data_id=${encodeURIComponent(artifact.path)}${artifact.task_id ? `&task_id=${artifact.task_id}` : ''}`);
  }

  // Connection state
  if (connecting) {
    return (
      <div style={{
        height: '100%',
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        justifyContent: 'center',
        gap: 'var(--space-3)',
        color: 'var(--text-secondary)',
      }}>
        <Loader2 size={24} className="animate-spin" />
        <span style={{ fontSize: 'var(--text-footnote)' }}>{t('tasks.connectingBackend')}</span>
      </div>
    );
  }

  // Error state
  if (error && artifacts.length === 0) {
    return (
      <div style={{
        height: '100%',
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        justifyContent: 'center',
        gap: 'var(--space-3)',
        padding: 'var(--space-8)',
        textAlign: 'center',
      }}>
        <div style={{ color: 'var(--system-red)', fontSize: 'var(--text-footnote)' }}>{error}</div>
        <button
          onClick={loadArtifacts}
          className="btn-secondary focus-ring"
          style={{
            padding: '8px 16px',
            borderRadius: 'var(--radius-sm)',
            fontSize: 'var(--text-caption1)',
            fontWeight: 'var(--weight-medium)',
          }}
        >
          {t('common.retry')}
        </button>
      </div>
    );
  }

  return (
    <div style={{
      height: '100%',
      display: 'flex',
      flexDirection: 'column',
      background: 'var(--bg)',
      overflow: 'hidden',
    }}>
      {/* Top bar */}
      <div style={{
        padding: 'var(--space-3) var(--space-4)',
        borderBottom: '1px solid var(--separator)',
        flexShrink: 0,
      }}>
        <div style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          marginBottom: 'var(--space-3)',
        }}>
          <div style={{
            fontSize: 'var(--text-title3)',
            fontWeight: 'var(--weight-semibold)',
            color: 'var(--text-primary)',
          }}>
            {t('artifacts.title')}
            <span style={{
              fontSize: 'var(--text-caption1)',
              color: 'var(--text-tertiary)',
              marginLeft: 'var(--space-2)',
            }}>
              ({t('artifacts.total', { count: filteredArtifacts.length })})
            </span>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-2)' }}>
            {/* Selected knowledge display */}
            {selectedKnowledgeName ? (
              <button
                onClick={handleKnowledgeClick}
                className="focus-ring"
                title="Click to change knowledge base"
                style={{
                  borderRadius: 'var(--radius-sm)',
                  padding: '6px 10px',
                  fontSize: 'var(--text-caption1)',
                  fontWeight: 'var(--weight-medium)',
                  border: '1px solid var(--separator)',
                  background: 'var(--fill-secondary)',
                  display: 'flex',
                  alignItems: 'center',
                  gap: 4,
                  maxWidth: 180,
                  cursor: 'pointer',
                }}
              >
                <Cloud size={12} style={{ color: 'var(--system-blue)' }} />
                <span style={{
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                  whiteSpace: 'nowrap',
                }}>
                  {selectedKnowledgeName}
                </span>
              </button>
            ) : null}
            <button
              onClick={handleSync}
              className="btn-secondary focus-ring"
              disabled={syncing}
              title={syncError || (selectedKnowledgeId
                ? (syncStatus?.has_web_token
                  ? (syncStatus?.synced_count === syncStatus?.total_artifacts
                    ? 'All synced'
                    : `Sync ${syncStatus?.pending_count + syncStatus?.updated_count} files`)
                  : 'Refresh token to sync')
                : 'Select knowledge base first')}
              style={{
                borderRadius: 'var(--radius-sm)',
                padding: '6px 12px',
                fontSize: 'var(--text-caption1)',
                fontWeight: 'var(--weight-medium)',
                border: selectedKnowledgeId && syncStatus?.has_web_token ? 'none' : '1px solid var(--system-orange)',
                display: 'flex',
                alignItems: 'center',
                gap: 4,
                background: selectedKnowledgeId && syncStatus?.synced_count === syncStatus?.total_artifacts && syncStatus?.has_web_token
                  ? 'var(--fill-tertiary)'
                  : 'var(--fill-secondary)',
              }}
            >
              {syncing ? (
                <Loader2 size={14} className="animate-spin" />
              ) : selectedKnowledgeId && syncStatus?.has_web_token ? (
                syncStatus?.synced_count === syncStatus?.total_artifacts ? (
                  <Check size={14} style={{ color: 'var(--system-green)' }} />
                ) : (
                  <Cloud size={14} />
                )
              ) : (
                <CloudOff size={14} style={{ color: 'var(--system-orange)' }} />
              )}
              Sync
            </button>
            <button
              onClick={loadArtifacts}
              className="btn-secondary focus-ring"
              disabled={loading}
              style={{
                borderRadius: 'var(--radius-sm)',
                padding: '6px 12px',
                fontSize: 'var(--text-caption1)',
                fontWeight: 'var(--weight-medium)',
                border: 'none',
                display: 'flex',
                alignItems: 'center',
                gap: 4,
              }}
            >
              <RefreshCw size={14} className={loading ? 'animate-spin' : ''} />
              {t('common.refresh')}
            </button>
          </div>
        </div>

        {/* Search and filter */}
        <div style={{
          display: 'flex',
          alignItems: 'center',
          gap: 'var(--space-3)',
        }}>
          <div style={{
            flex: 1,
            display: 'flex',
            alignItems: 'center',
            gap: 'var(--space-2)',
            padding: 'var(--space-2) var(--space-3)',
            background: 'var(--fill-secondary)',
            borderRadius: 'var(--radius-sm)',
          }}>
            <Search size={16} style={{ color: 'var(--text-tertiary)' }} />
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder={t('artifacts.searchPlaceholder')}
              className="focus-ring"
              style={{
                flex: 1,
                border: 'none',
                background: 'transparent',
                fontSize: 'var(--text-footnote)',
                color: 'var(--text-primary)',
                outline: 'none',
              }}
            />
            {search && (
              <button
                onClick={() => setSearch('')}
                style={{
                  padding: 2,
                  border: 'none',
                  background: 'transparent',
                  cursor: 'pointer',
                  color: 'var(--text-tertiary)',
                }}
              >
                ×
              </button>
            )}
          </div>
          <select
            value={selectedTask || ''}
            onChange={(e) => setSelectedTask(e.target.value || undefined)}
            className="focus-ring"
            style={{
              padding: 'var(--space-2) var(--space-3)',
              borderRadius: 'var(--radius-sm)',
              border: '1px solid var(--separator)',
              background: 'var(--bg)',
              fontSize: 'var(--text-footnote)',
              color: 'var(--text-primary)',
              minWidth: 150,
            }}
          >
            <option value="">{t('artifacts.allTasks')}</option>
            {filterOptions.task_ids.map((id) => (
              <option key={id} value={id}>{id}</option>
            ))}
          </select>
        </div>
      </div>

      {/* Artifact cards grid */}
      <div style={{ flex: 1, overflow: 'auto', padding: 'var(--space-4)' }}>
        {loading ? (
          <div style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            height: 200,
            color: 'var(--text-tertiary)',
            gap: 'var(--space-2)',
          }}>
            <Loader2 size={20} className="animate-spin" />
            {t('common.loading')}
          </div>
        ) : paginatedArtifacts.length === 0 ? (
          <div style={{
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            justifyContent: 'center',
            height: 200,
            color: 'var(--text-tertiary)',
            fontSize: 'var(--text-caption1)',
          }}>
            <FileIcon size={32} style={{ opacity: 0.3, marginBottom: 'var(--space-3)' }} />
            {search || selectedTask ? t('artifacts.noMatchingArtifacts') : t('artifacts.noArtifacts')}
          </div>
        ) : (
          <div style={{
            display: 'grid',
            gridTemplateColumns: 'repeat(auto-fill, minmax(280px, 1fr))',
            gap: 'var(--space-4)',
          }}>
            {paginatedArtifacts.map((artifact) => (
              <ArtifactCard
                key={artifact.id}
                artifact={artifact}
                onClick={() => handleArtifactClick(artifact)}
                onTrace={() => handleTraceClick(artifact)}
                viewTraceTitle={t('artifacts.viewTrace')}
              />
            ))}
          </div>
        )}
      </div>

      {/* Pagination */}
      <Pagination
        currentPage={currentPage}
        totalPages={totalPages}
        onPageChange={setCurrentPage}
      />

      {/* Knowledge Selector Modal */}
      {showKnowledgeSelector && (
        <div style={{
          position: 'fixed',
          top: 0,
          left: 0,
          right: 0,
          bottom: 0,
          background: 'rgba(0, 0, 0, 0.5)',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          zIndex: 1000,
        }}>
          <div style={{
            background: 'var(--bg-card)',
            borderRadius: 'var(--radius-lg)',
            padding: 'var(--space-4)',
            maxWidth: 400,
            width: '90%',
            maxHeight: '80vh',
            overflow: 'auto',
          }}>
            <div style={{
              fontSize: 'var(--text-headline)',
              fontWeight: 'var(--weight-semibold)',
              marginBottom: 'var(--space-3)',
              color: 'var(--text-primary)',
            }}>
              Select Knowledge Base
            </div>
            {loadingKnowledgeList ? (
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', padding: 'var(--space-4)' }}>
                <Loader2 size={20} className="animate-spin" />
              </div>
            ) : (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 'var(--space-2)' }}>
                {knowledgeList.map((kb) => (
                  <button
                    key={kb.id}
                    onClick={() => handleSelectKnowledge(kb)}
                    className="focus-ring"
                    style={{
                      padding: 'var(--space-3)',
                      background: 'var(--fill-secondary)',
                      border: '1px solid var(--separator)',
                      borderRadius: 'var(--radius-sm)',
                      cursor: 'pointer',
                      textAlign: 'left',
                    }}
                  >
                    <div style={{
                      fontSize: 'var(--text-subheadline)',
                      fontWeight: 'var(--weight-medium)',
                      color: 'var(--text-primary)',
                    }}>
                      {kb.name}
                    </div>
                    <div style={{
                      fontSize: 'var(--text-caption2)',
                      color: 'var(--text-tertiary)',
                    }}>
                      ID: {kb.id.slice(0, 8)}...
                    </div>
                  </button>
                ))}
              </div>
            )}
            <button
              onClick={() => setShowKnowledgeSelector(false)}
              className="btn-secondary focus-ring"
              style={{
                marginTop: 'var(--space-3)',
                width: '100%',
                padding: 'var(--space-2)',
                borderRadius: 'var(--radius-sm)',
                fontSize: 'var(--text-caption1)',
              }}
            >
              Cancel
            </button>
          </div>
        </div>
      )}
    </div>
  );
}