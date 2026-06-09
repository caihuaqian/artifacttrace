//! Memory white-box viewer.
//!
//! L2 scene blocks are read-only. L3 persona supports safe body editing.

import { useCallback, useEffect, useMemo, useState, type ReactNode } from 'react';
import { Spin } from 'antd';
import { useTranslation } from 'react-i18next';
import {
  getMemoryMarkdownFile,
  listMemoryMarkdownFiles,
  updateMemoryMarkdownFile,
  createImportRun,
  type MemoryMarkdownFileDetail,
  type MemoryMarkdownFileInfo,
  type MemoryMarkdownView,
  type CreateImportRunResponse,
} from '../services/api';
import MarkdownPreview from '../components/editor/MarkdownPreview';
import { Check, Edit3, FileIcon, Inbox, RefreshCw, User, X, Download } from '../components/Icons';

function formatDate(value?: string): string {
  if (!value) return '-';
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return date.toLocaleString();
}

function latestUpdated(files: MemoryMarkdownFileInfo[]): string {
  const latest = files
    .map((file) => new Date(file.updated_at).getTime())
    .filter((time) => Number.isFinite(time))
    .sort((a, b) => b - a)[0];
  return latest ? new Date(latest).toLocaleString() : '-';
}

function EmptyState({ title }: { title: string }) {
  return (
    <div style={{
      height: '100%',
      display: 'flex',
      flexDirection: 'column',
      alignItems: 'center',
      justifyContent: 'center',
      gap: 'var(--space-3)',
      color: 'var(--text-tertiary)',
    }}>
      <Inbox size={28} />
      <span style={{ fontSize: 'var(--text-subheadline)' }}>{title}</span>
    </div>
  );
}

function MemoryActionButton({
  icon,
  label,
  onClick,
  disabled = false,
  primary = false,
}: {
  icon: ReactNode;
  label: string;
  onClick: () => void;
  disabled?: boolean;
  primary?: boolean;
}) {
  return (
    <button
      onClick={onClick}
      disabled={disabled}
      className="focus-ring"
      style={{
        height: 32,
        padding: '0 var(--space-3)',
        border: primary ? '1px solid var(--accent)' : '1px solid var(--separator)',
        borderRadius: 'var(--radius-sm)',
        background: primary ? 'var(--accent)' : 'var(--bg-card)',
        color: primary ? 'white' : 'var(--text-secondary)',
        cursor: disabled ? 'not-allowed' : 'pointer',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        gap: 'var(--space-2)',
        fontSize: 'var(--text-footnote)',
        fontWeight: primary ? 'var(--weight-semibold)' : 400,
        opacity: disabled ? 0.55 : 1,
        whiteSpace: 'nowrap',
      }}
    >
      {icon}
      {label}
    </button>
  );
}

function SceneListItem({
  file,
  active,
  onClick,
}: {
  file: MemoryMarkdownFileInfo;
  active: boolean;
  onClick: () => void;
}) {
  return (
    <button
      onClick={onClick}
      className="focus-ring"
      style={{
        width: '100%',
        minHeight: 116,
        padding: 'var(--space-3)',
        display: 'flex',
        flexDirection: 'column',
        gap: 'var(--space-2)',
        textAlign: 'left',
        background: active ? 'var(--accent-fill)' : 'transparent',
        border: 'none',
        borderBottom: '1px solid var(--separator)',
        cursor: 'pointer',
      }}
    >
      <div style={{
        display: 'flex',
        alignItems: 'center',
        gap: 'var(--space-2)',
        minWidth: 0,
      }}>
        <FileIcon size={16} ext="md" />
        <div style={{
          flex: 1,
          minWidth: 0,
          fontSize: 'var(--text-subheadline)',
          fontWeight: 'var(--weight-semibold)',
          color: 'var(--text-primary)',
          overflow: 'hidden',
          textOverflow: 'ellipsis',
          whiteSpace: 'nowrap',
        }}>
          {file.title}
        </div>
      </div>
      <div style={{
        color: 'var(--text-secondary)',
        fontSize: 'var(--text-caption1)',
        lineHeight: 1.5,
        display: '-webkit-box',
        WebkitLineClamp: 2,
        WebkitBoxOrient: 'vertical',
        overflow: 'hidden',
      }}>
        {file.summary || '-'}
      </div>
      <div style={{
        display: 'flex',
        justifyContent: 'space-between',
        gap: 'var(--space-2)',
        color: 'var(--text-tertiary)',
        fontSize: 'var(--text-caption2)',
      }}>
        <span>heat {file.heat ?? 0}</span>
        <span style={{
          minWidth: 0,
          overflow: 'hidden',
          textOverflow: 'ellipsis',
          whiteSpace: 'nowrap',
        }}>
          {formatDate(file.updated_at)}
        </span>
      </div>
    </button>
  );
}

export default function MemoryPage() {
  const { t } = useTranslation();
  const [activeView, setActiveView] = useState<MemoryMarkdownView>('domain');
  const [sceneFiles, setSceneFiles] = useState<MemoryMarkdownFileInfo[]>([]);
  const [profileFiles, setProfileFiles] = useState<MemoryMarkdownFileInfo[]>([]);
  const [selectedFileId, setSelectedFileId] = useState<string | null>(null);
  const [detail, setDetail] = useState<MemoryMarkdownFileDetail | null>(null);
  const [loading, setLoading] = useState(false);
  const [detailLoading, setDetailLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [showSceneNavigation, setShowSceneNavigation] = useState(false);
  const [isEditingProfile, setIsEditingProfile] = useState(false);
  const [draftContent, setDraftContent] = useState('');
  const [saving, setSaving] = useState(false);
  const [saveMessage, setSaveMessage] = useState<string | null>(null);
  const [importing, setImporting] = useState(false);
  const [importResult, setImportResult] = useState<CreateImportRunResponse | null>(null);
  const [importError, setImportError] = useState<string | null>(null);

  const allFiles = useMemo(() => [...sceneFiles, ...profileFiles], [sceneFiles, profileFiles]);
  const hasUnsavedProfileChanges = isEditingProfile && detail?.view === 'profile' && draftContent !== (detail.content || '');

  const loadDetail = useCallback(async (fileId: string) => {
    setDetailLoading(true);
    setError(null);
    setSaveMessage(null);
    try {
      const nextDetail = await getMemoryMarkdownFile(fileId);
      setDetail(nextDetail);
      setDraftContent(nextDetail.content || '');
      setIsEditingProfile(false);
      setShowSceneNavigation(false);
    } catch (err) {
      setDetail(null);
      setDraftContent('');
      setIsEditingProfile(false);
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setDetailLoading(false);
    }
  }, []);

  const refreshMemory = useCallback(async (targetView: MemoryMarkdownView) => {
    setLoading(true);
    setError(null);
    setSaveMessage(null);
    try {
      const [domain, profile] = await Promise.all([
        listMemoryMarkdownFiles('domain'),
        listMemoryMarkdownFiles('profile'),
      ]);
      setSceneFiles(domain.files);
      setProfileFiles(profile.files);

      const files = targetView === 'domain' ? domain.files : profile.files;
      const nextSelected = files[0]?.file_id ?? null;
      setSelectedFileId(nextSelected);
      if (nextSelected) {
        await loadDetail(nextSelected);
      } else {
        setDetail(null);
      }
    } catch (err) {
      setDetail(null);
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, [loadDetail]);

  useEffect(() => {
    refreshMemory('domain');
  }, [refreshMemory]);

  const confirmDiscardProfileDraft = () => {
    if (!hasUnsavedProfileChanges) return true;
    return window.confirm(t('memory.discardChanges'));
  };

  const getImportErrorMessage = (msg: string): string => {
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

  const handleImport = async () => {
    setImporting(true);
    setImportResult(null);
    setImportError(null);
    try {
      const result = await createImportRun([{ source_type: 'qwen' }]);
      setImportResult(result);
      // Refresh memory after successful import
      await refreshMemory(activeView);
    } catch (e: any) {
      setImportError(getImportErrorMessage(e.message));
    } finally {
      setImporting(false);
    }
  };

  const switchView = (view: MemoryMarkdownView) => {
    if (view === activeView) return;
    if (!confirmDiscardProfileDraft()) return;

    setActiveView(view);
    const files = view === 'domain' ? sceneFiles : profileFiles;
    const nextSelected = files[0]?.file_id ?? null;
    setSelectedFileId(nextSelected);
    if (nextSelected) {
      loadDetail(nextSelected);
    } else {
      setDetail(null);
    }
  };

  const selectScene = (file: MemoryMarkdownFileInfo) => {
    setSelectedFileId(file.file_id);
    loadDetail(file.file_id);
  };

  const startProfileEdit = () => {
    if (!detail || detail.view !== 'profile') return;
    setDraftContent(detail.content || '');
    setIsEditingProfile(true);
    setSaveMessage(null);
    setError(null);
  };

  const cancelProfileEdit = () => {
    setDraftContent(detail?.content || '');
    setIsEditingProfile(false);
    setError(null);
  };

  const saveProfile = async () => {
    if (!detail || detail.file_id !== 'profile_persona') return;

    setSaving(true);
    setError(null);
    setSaveMessage(null);
    try {
      const updated = await updateMemoryMarkdownFile(detail.file_id, {
        expected_version: detail.version,
        content: draftContent,
      });
      setDetail(updated);
      setDraftContent(updated.content || '');
      setIsEditingProfile(false);
      setShowSceneNavigation(false);
      setProfileFiles((files) => files.map((file) => (
        file.file_id === updated.file_id
          ? {
            ...file,
            title: updated.title,
            updated_at: updated.updated_at,
            version: updated.version,
          }
          : file
      )));
      setSaveMessage(t('memory.saved'));
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleRefresh = () => {
    if (!confirmDiscardProfileDraft()) return;
    refreshMemory(activeView);
  };

  const renderDocument = () => {
    if (detailLoading) {
      return (
        <div style={{
          height: '100%',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
        }}>
          <Spin size="large" />
        </div>
      );
    }

    if (!detail) {
      return <EmptyState title={activeView === 'domain' ? t('memory.emptyScenes') : t('memory.emptyProfile')} />;
    }

    const canEditProfile = activeView === 'profile' && detail.file_id === 'profile_persona';
    const isEditingCurrentProfile = canEditProfile && isEditingProfile;

    return (
      <div style={{ height: '100%', display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
        <div style={{
          padding: 'var(--space-4)',
          borderBottom: '1px solid var(--separator)',
          background: 'var(--bg-card)',
        }}>
          <div style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 'var(--space-3)',
          }}>
            <h2 style={{
              margin: 0,
              fontSize: 'var(--text-title3)',
              fontWeight: 'var(--weight-semibold)',
              color: 'var(--text-primary)',
            }}>
              {detail.title}
            </h2>
            <div style={{
              display: 'flex',
              alignItems: 'center',
              gap: 'var(--space-2)',
              minWidth: 0,
            }}>
              {saveMessage && !isEditingCurrentProfile && (
                <span style={{
                  color: 'var(--system-green)',
                  fontSize: 'var(--text-caption1)',
                  whiteSpace: 'nowrap',
                }}>
                  {saveMessage}
                </span>
              )}
              {isEditingCurrentProfile ? (
                <>
                  <MemoryActionButton
                    icon={<Check size={14} />}
                    label={saving ? t('memory.saving') : t('memory.save')}
                    onClick={saveProfile}
                    disabled={saving || !hasUnsavedProfileChanges}
                    primary
                  />
                  <MemoryActionButton
                    icon={<X size={14} />}
                    label={t('memory.cancel')}
                    onClick={cancelProfileEdit}
                    disabled={saving}
                  />
                </>
              ) : canEditProfile ? (
                <>
                  <span style={{
                    color: 'var(--text-tertiary)',
                    fontSize: 'var(--text-caption1)',
                    whiteSpace: 'nowrap',
                  }}>
                    {t('memory.editable')}
                  </span>
                  <MemoryActionButton
                    icon={<Edit3 size={14} />}
                    label={t('memory.edit')}
                    onClick={startProfileEdit}
                  />
                </>
              ) : (
                <span style={{
                  color: 'var(--text-tertiary)',
                  fontSize: 'var(--text-caption1)',
                  whiteSpace: 'nowrap',
                }}>
                  {t('memory.readonly')}
                </span>
              )}
            </div>
          </div>
          <div style={{
            marginTop: 'var(--space-2)',
            display: 'flex',
            gap: 'var(--space-3)',
            flexWrap: 'wrap',
            color: 'var(--text-tertiary)',
            fontSize: 'var(--text-caption1)',
          }}>
            {detail.heat !== undefined && <span>heat {detail.heat}</span>}
            {detail.created_at && <span>{t('memory.createdAt')}: {formatDate(detail.created_at)}</span>}
            <span>{t('memory.updatedAt')}: {formatDate(detail.updated_at)}</span>
          </div>
          {detail.summary && (
            <div style={{
              marginTop: 'var(--space-2)',
              color: 'var(--text-secondary)',
              fontSize: 'var(--text-footnote)',
              lineHeight: 1.6,
            }}>
              {detail.summary}
            </div>
          )}
        </div>

        <div style={{ flex: 1, minHeight: 0, overflow: 'hidden', background: 'var(--bg-card)' }}>
          {isEditingCurrentProfile ? (
            <textarea
              value={draftContent}
              onChange={(event) => setDraftContent(event.target.value)}
              disabled={saving}
              aria-label={t('memory.editProfile')}
              spellCheck={false}
              style={{
                width: '100%',
                height: '100%',
                padding: 'var(--space-4)',
                border: 'none',
                outline: 'none',
                resize: 'none',
                background: 'var(--bg-card)',
                color: 'var(--text-primary)',
                fontFamily: 'SFMono-Regular, Consolas, "Liberation Mono", Menlo, monospace',
                fontSize: 'var(--text-footnote)',
                lineHeight: 1.7,
              }}
            />
          ) : (
            <MarkdownPreview content={detail.content || ''} />
          )}
        </div>

        {activeView === 'profile' && !isEditingCurrentProfile && detail.scene_navigation && (
          <div style={{
            borderTop: '1px solid var(--separator)',
            background: 'var(--bg-card)',
          }}>
            <button
              onClick={() => setShowSceneNavigation((open) => !open)}
              className="focus-ring"
              style={{
                width: '100%',
                padding: 'var(--space-3) var(--space-4)',
                background: 'transparent',
                border: 'none',
                cursor: 'pointer',
                display: 'flex',
                justifyContent: 'space-between',
                alignItems: 'center',
                color: 'var(--text-secondary)',
                fontSize: 'var(--text-subheadline)',
              }}
            >
              <span>{t('memory.sceneNavigation')}</span>
              <span>{showSceneNavigation ? t('memory.collapse') : t('memory.expand')}</span>
            </button>
            {showSceneNavigation && (
              <div style={{ height: 280, borderTop: '1px solid var(--separator)' }}>
                <MarkdownPreview content={detail.scene_navigation} />
              </div>
            )}
          </div>
        )}
      </div>
    );
  };

  return (
    <div style={{
      height: '100%',
      display: 'flex',
      flexDirection: 'column',
      background: 'var(--bg)',
    }}>
      <div style={{
        padding: 'var(--space-4)',
        borderBottom: '1px solid var(--separator)',
        background: 'var(--bg-card)',
        display: 'flex',
        justifyContent: 'space-between',
        alignItems: 'center',
        gap: 'var(--space-4)',
      }}>
        <div>
          <h1 style={{
            margin: 0,
            fontSize: 'var(--text-title3)',
            fontWeight: 'var(--weight-semibold)',
          }}>
            {t('memory.title')}
          </h1>
          <div style={{
            marginTop: 'var(--space-1)',
            color: 'var(--text-tertiary)',
            fontSize: 'var(--text-caption1)',
          }}>
            {t('memory.sceneCount', { count: sceneFiles.length })} · {profileFiles.length > 0 ? t('memory.profileReady') : t('memory.profileMissing')} · {t('memory.latestUpdated')}: {latestUpdated(allFiles)}
          </div>
        </div>
        {/* Import result / error */}
        {importResult && (
          <span style={{ fontSize: 'var(--text-caption1)', color: 'var(--system-green)', whiteSpace: 'nowrap' }}>
            {t('memoryImport.result.conversations')}: {importResult.conversation_count}
            {' | '}
            {t('memoryImport.result.messages')}: {importResult.message_count}
          </span>
        )}
        {importError && (
          <span style={{ fontSize: 'var(--text-caption1)', color: 'var(--system-red)', whiteSpace: 'nowrap' }}>
            {importError}
          </span>
        )}
        <button
          onClick={handleImport}
          disabled={importing}
          className="focus-ring"
          style={{
            height: 32,
            padding: '0 var(--space-3)',
            border: '1px solid var(--separator)',
            borderRadius: 'var(--radius-sm)',
            background: importing ? 'var(--bg-secondary)' : 'var(--bg-card)',
            cursor: importing ? 'not-allowed' : 'pointer',
            color: 'var(--text-secondary)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            gap: 'var(--space-2)',
            fontSize: 'var(--text-footnote)',
            opacity: importing ? 0.6 : 1,
            whiteSpace: 'nowrap',
          }}
        >
          <Download size={14} />
          {importing ? t('memoryImport.importing') : t('memoryImport.button')}
        </button>
        <button
          onClick={handleRefresh}
          disabled={loading}
          className="focus-ring"
          title={t('common.refresh')}
          style={{
            width: 32,
            height: 32,
            border: '1px solid var(--separator)',
            borderRadius: 'var(--radius-sm)',
            background: 'var(--bg-card)',
            color: 'var(--text-secondary)',
            cursor: loading ? 'not-allowed' : 'pointer',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            opacity: loading ? 0.6 : 1,
          }}
        >
          <RefreshCw size={14} />
        </button>
      </div>

      <div style={{
        padding: 'var(--space-3) var(--space-4)',
        borderBottom: '1px solid var(--separator)',
        background: 'var(--bg-card)',
        display: 'flex',
        gap: 'var(--space-2)',
      }}>
        {([
          ['domain', t('memory.l2Scenes'), <FileIcon size={14} ext="md" />],
          ['profile', t('memory.l3Profile'), <User size={14} />],
        ] as const).map(([view, label, icon]) => (
          <button
            key={view}
            onClick={() => switchView(view)}
            className="focus-ring"
            style={{
              minWidth: 128,
              height: 32,
              padding: '0 var(--space-3)',
              border: '1px solid var(--separator)',
              borderRadius: 'var(--radius-sm)',
              background: activeView === view ? 'var(--accent-fill)' : 'var(--bg-card)',
              color: activeView === view ? 'var(--accent)' : 'var(--text-secondary)',
              cursor: 'pointer',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              gap: 'var(--space-2)',
              fontSize: 'var(--text-footnote)',
              fontWeight: activeView === view ? 'var(--weight-semibold)' : 400,
            }}
          >
            {icon}
            {label}
          </button>
        ))}
      </div>

      {error && (
        <div style={{
          padding: 'var(--space-2) var(--space-4)',
          color: 'var(--system-red)',
          background: 'rgba(255, 59, 48, 0.08)',
          borderBottom: '1px solid rgba(255, 59, 48, 0.18)',
          fontSize: 'var(--text-footnote)',
        }}>
          {error}
        </div>
      )}

      <div style={{ flex: 1, minHeight: 0, display: 'flex', overflow: 'hidden' }}>
        {loading ? (
          <div style={{
            flex: 1,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
          }}>
            <Spin size="large" />
          </div>
        ) : activeView === 'domain' ? (
          <>
            <aside style={{
              width: 360,
              flexShrink: 0,
              overflow: 'auto',
              background: 'var(--bg-card)',
              borderRight: '1px solid var(--separator)',
            }}>
              {sceneFiles.length === 0 ? (
                <EmptyState title={t('memory.emptyScenes')} />
              ) : (
                sceneFiles.map((file) => (
                  <SceneListItem
                    key={file.file_id}
                    file={file}
                    active={selectedFileId === file.file_id}
                    onClick={() => selectScene(file)}
                  />
                ))
              )}
            </aside>
            <main style={{ flex: 1, minWidth: 0, overflow: 'hidden' }}>
              {renderDocument()}
            </main>
          </>
        ) : (
          <main style={{ flex: 1, minWidth: 0, overflow: 'hidden' }}>
            {renderDocument()}
          </main>
        )}
      </div>
    </div>
  );
}
