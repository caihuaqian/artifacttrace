//! Editor Area Component
//!
//! Monaco Editor wrapper with content management
//! Supports: regular file editing, version view, diff tab, version history tab
//! Scroll position caching: saves to scrollCache when switching tabs, restores when opening files

import { useEffect, useRef, useCallback, useMemo, useState } from 'react';
import Editor, { DiffEditor } from '@monaco-editor/react';
import type { OnMount } from '@monaco-editor/react';
import { Spin, Button, Select, message, Modal, Dropdown } from 'antd';
import { SwapOutlined, DeleteOutlined, SaveOutlined, ExclamationCircleOutlined, HistoryOutlined } from '@ant-design/icons';
import { useEditorStore, getMonacoLanguage, updateScrollCacheEntry, getScrollCacheEntry } from '../../store/editorStore';
import { fileVersionsList, fileVersionGet, fileVersionDelete, fileWrite } from '../../services/api';
import type { FileVersion } from '../../services/api';
import './DiffEditor.css';

//! Global map to store editor instances by fileId (for scroll position saving across tab switches)
const editorInstances = new Map<string, any>();

//! Save scroll position for a specific fileId before external operations (like reloadTab)
//! Returns the saved scroll position (first visible line number)
export function saveEditorScrollPosition(taskId: string, fileId: string, filePath: string): number | undefined {
  const editor = editorInstances.get(fileId);
  if (!editor) return undefined;

  const visibleRanges = editor.getVisibleRanges();
  if (visibleRanges && visibleRanges.length > 0) {
    const firstVisibleLine = visibleRanges[0].startLineNumber;
    updateScrollCacheEntry(taskId, filePath, firstVisibleLine);
    return firstVisibleLine;
  }
  return undefined;
}

//! Special value for "no version selected" (show single version)
const NO_VERSION_VALUE = '<无>';

interface Props {
  onSave?: (fileId: string) => Promise<void>;
  onLoad?: (fileId: string) => Promise<void>;
  onSelectionChange?: (selection: { text: string; startLine: number; endLine: number; byteOffset: number; byteCount: number } | null) => void;
}

export default function EditorArea({ onSave, onLoad, onSelectionChange }: Props) {
  const { tabs, activeTabId, contents, isLoading, updateContent, currentTaskId } = useEditorStore();
  const monacoRef = useRef<any>(null);
  const prevActiveTabIdRef = useRef<string | null>(null);
  //! Ref to keep latest onSave callback (avoid stale closure in addCommand)
  const onSaveRef = useRef(onSave);
  //! DiffEditor refs (for cleanup)
  const diffEditorRef = useRef<any>(null);
  const diffTabEditorRef = useRef<any>(null);

  //! Keep onSaveRef updated
  useEffect(() => {
    onSaveRef.current = onSave;
  }, [onSave]);

  //! Get active tab
  const activeTab = tabs.find(t => t.fileId === activeTabId);

  //! Check if this is a diff tab or version history tab (at top level for hooks)
  const isDiffTab = activeTab?.isDiffTab ?? false;
  const isVersionHistoryTab = activeTab?.isVersionHistoryTab ?? false;
  const diffInfo = activeTab?.diffInfo;

  //! Get Monaco language (must be before early returns for hooks rules)
  const language = useMemo(() => {
    if (!activeTab) return 'plaintext';
    return getMonacoLanguage(activeTab.fileType, activeTab.fileName);
  }, [activeTab?.fileType, activeTab?.fileName]);

  //! ========== Version History Tab State (always declared) ==========
  const [versions, setVersions] = useState<FileVersion[]>([]);
  const [isLoadingVersions, setIsLoadingVersions] = useState(false);
  const [isLoadingContent, setIsLoadingContent] = useState(false);
  //! Left select: selected version (default latest)
  const [leftBlobId, setLeftBlobId] = useState<string>('');
  //! Right select: selected version or <无> (default <无>)
  const [rightBlobId, setRightBlobId] = useState<string>(NO_VERSION_VALUE);

  //! ========== Diff Tab State (always declared, only used when isDiffTab) ==========
  const [diffVersions, setDiffVersions] = useState<FileVersion[]>([]);
  const [isLoadingDiffVersions, setIsLoadingDiffVersions] = useState(false);
  const [isLoadingDiffContent, setIsLoadingDiffContent] = useState(false);
  const [originalRunId, setOriginalRunId] = useState(diffInfo?.originalRunId || '');
  const [modifiedRunId, setModifiedRunId] = useState(diffInfo?.modifiedRunId || '');

  //! Compute blob_ids from run_ids (at top level for hooks)
  const originalBlobId = diffVersions.find(v => v.run_id === originalRunId)?.blob_id || '';
  const modifiedBlobId = diffVersions.find(v => v.run_id === modifiedRunId)?.blob_id || '';

  //! Cleanup version history diff editor models
  useEffect(() => {
    return () => {
      if (diffEditorRef.current) {
        try {
          const editor = diffEditorRef.current;
          const originalModel = editor.getOriginalEditor()?.getModel();
          const modifiedModel = editor.getModifiedEditor()?.getModel();
          if (originalModel) originalModel.dispose();
          if (modifiedModel) modifiedModel.dispose();
        } catch (e) {
          // Ignore cleanup errors
        }
        diffEditorRef.current = null;
      }
    };
  }, [leftBlobId, rightBlobId]);

  //! Cleanup diff tab editor models
  useEffect(() => {
    return () => {
      if (diffTabEditorRef.current) {
        try {
          const editor = diffTabEditorRef.current;
          const originalModel = editor.getOriginalEditor()?.getModel();
          const modifiedModel = editor.getModifiedEditor()?.getModel();
          if (originalModel) originalModel.dispose();
          if (modifiedModel) modifiedModel.dispose();
        } catch (e) {
          // Ignore cleanup errors
        }
        diffTabEditorRef.current = null;
      }
    };
  }, [originalBlobId, modifiedBlobId]);

  //! ========== Version History Tab: Load version list on tab open ==========
  useEffect(() => {
    console.log('[VersionHistory] useEffect triggered:', { isVersionHistoryTab, filePath: activeTab?.filePath, fileId: activeTab?.fileId });
    if (!isVersionHistoryTab || !activeTab?.filePath) {
      console.log('[VersionHistory] Skipping load - conditions not met');
      return;
    }

    const loadVersions = async () => {
      const taskId = useEditorStore.getState().currentTaskId;
      console.log('[VersionHistory] Loading versions for:', { taskId, filePath: activeTab.filePath });
      if (!taskId) return;

      setIsLoadingVersions(true);
      try {
        console.log('[VersionHistory] Calling fileVersionsList API...');
        const list = await fileVersionsList(taskId, activeTab.filePath);
        console.log('[VersionHistory] Got versions:', list.length, list);
        setVersions(list);

        //! Load latest version content for left select (default)
        if (list.length > 0) {
          const latest = list[0];
          setLeftBlobId(latest.blob_id);
          const result = await fileVersionGet(taskId, activeTab.filePath, latest.blob_id);
          //! Update store with content
          useEditorStore.getState().updateVersionHistoryTab(
            activeTab.fileId,
            latest.blob_id,
            null,
            result.content
          );
        }
      } catch (e) {
        console.error('Failed to load versions:', e);
        message.error('加载版本历史失败');
      } finally {
        setIsLoadingVersions(false);
      }
    };
    loadVersions();
  }, [isVersionHistoryTab, activeTab?.filePath, activeTab?.fileId]);

  //! ========== Version History Tab: Handle version change ==========
  const handleVersionHistoryChange = useCallback(async (side: 'left' | 'right', blobId: string) => {
    if (!activeTab?.filePath || !activeTab?.fileId) return;
    const taskId = useEditorStore.getState().currentTaskId;
    if (!taskId) return;

    //! Update local state
    if (side === 'left') {
      setLeftBlobId(blobId);
    } else {
      setRightBlobId(blobId);
    }

    //! If right is <无>, just load single version content
    if (side === 'right' && blobId === NO_VERSION_VALUE) {
      //! Load left version content
      setIsLoadingContent(true);
      try {
        const result = await fileVersionGet(taskId, activeTab.filePath, leftBlobId);
        useEditorStore.getState().updateVersionHistoryTab(
          activeTab.fileId,
          leftBlobId,
          null,
          result.content
        );
      } catch (e) {
        console.error('Failed to load version:', e);
        message.error('加载版本失败');
      } finally {
        setIsLoadingContent(false);
      }
      return;
    }

    //! Load both versions for diff or single view
    setIsLoadingContent(true);
    try {
      const currentLeft = side === 'left' ? blobId : leftBlobId;
      const currentRight = side === 'right' ? blobId : rightBlobId;

      const leftResult = await fileVersionGet(taskId, activeTab.filePath, currentLeft);

      if (currentRight === NO_VERSION_VALUE) {
        //! Single view mode
        useEditorStore.getState().updateVersionHistoryTab(
          activeTab.fileId,
          currentLeft,
          null,
          leftResult.content
        );
      } else {
        //! Diff mode - load both
        const rightResult = await fileVersionGet(taskId, activeTab.filePath, currentRight);
        useEditorStore.getState().updateVersionHistoryTab(
          activeTab.fileId,
          currentLeft,
          currentRight,
          leftResult.content,
          rightResult.content
        );
      }
    } catch (e) {
      console.error('Failed to load version:', e);
      message.error('加载版本失败');
    } finally {
      setIsLoadingContent(false);
    }
  }, [activeTab?.fileId, activeTab?.filePath, leftBlobId, rightBlobId]);

  //! ========== Version History Tab: Swap versions ==========
  const handleVersionHistorySwap = useCallback(() => {
    if (!activeTab?.fileId) return;
    if (rightBlobId === NO_VERSION_VALUE) return; //! Can't swap when no right selected

    //! Swap local state
    const newLeft = rightBlobId;
    const newRight = leftBlobId;
    setLeftBlobId(newLeft);
    setRightBlobId(newRight);

    //! Swap in store
    const originalContent = contents[activeTab.fileId + ':original'] || '';
    const modifiedContent = contents[activeTab.fileId + ':modified'] || '';
    useEditorStore.getState().updateVersionHistoryTab(
      activeTab.fileId,
      newLeft,
      newRight,
      modifiedContent,
      originalContent
    );
  }, [activeTab?.fileId, rightBlobId, leftBlobId, contents]);

  //! ========== Version History Tab: Delete version ==========
  const handleDeleteVersion = useCallback((blobId: string) => {
    const version = versions.find(v => v.blob_id === blobId);
    if (!version) return;

    Modal.confirm({
      title: '删除历史版本',
      icon: <ExclamationCircleOutlined />,
      content: `确定删除版本 "${version.commit_message || '手动保存'}" (${version.timestamp_str})？删除后无法恢复。`,
      okText: '删除',
      cancelText: '取消',
      okButtonProps: { danger: true },
      onOk: async () => {
        const taskId = useEditorStore.getState().currentTaskId;
        if (!taskId || !activeTab?.filePath) return;

        try {
          //! Delete by blob_id
          await fileVersionDelete(taskId, activeTab.filePath, blobId);
          message.success('版本已删除');

          //! Refresh version list
          const list = await fileVersionsList(taskId, activeTab.filePath);
          setVersions(list);

          //! If deleted current left version, switch to next
          if (blobId === leftBlobId && list.length > 0) {
            const newLeft = list[0].blob_id;
            setLeftBlobId(newLeft);
            const result = await fileVersionGet(taskId, activeTab.filePath, newLeft);
            useEditorStore.getState().updateVersionHistoryTab(
              activeTab.fileId,
              newLeft,
              rightBlobId === blobId ? NO_VERSION_VALUE : rightBlobId,
              result.content
            );
            if (rightBlobId === blobId) {
              setRightBlobId(NO_VERSION_VALUE);
            }
          } else if (blobId === rightBlobId) {
            //! If deleted current right version, reset to <无>
            setRightBlobId(NO_VERSION_VALUE);
            const leftContent = contents[activeTab.fileId + ':original'] || '';
            useEditorStore.getState().updateVersionHistoryTab(
              activeTab.fileId,
              leftBlobId,
              null,
              leftContent
            );
          }
        } catch (e) {
          console.error('Failed to delete version:', e);
          message.error('删除失败');
        }
      },
    });
  }, [versions, activeTab?.fileId, activeTab?.filePath, leftBlobId, rightBlobId, contents]);

  //! ========== Version History Tab: Save content to disk ==========
  const handleSaveVersionHistory = useCallback(async () => {
    if (!activeTab?.fileId || !activeTab?.filePath) return;
    const taskId = useEditorStore.getState().currentTaskId;
    if (!taskId) return;

    const content = contents[activeTab.fileId + ':original'] || '';

    Modal.confirm({
      title: '保存版本内容',
      icon: <ExclamationCircleOutlined />,
      content: `保存将覆盖磁盘当前版本 "${activeTab.filePath}"，确定继续？`,
      okText: '确定保存',
      cancelText: '取消',
      onOk: async () => {
        try {
          await fileWrite(taskId, activeTab.filePath, content);
          message.success('保存成功');
          //! Convert to normal file tab
          useEditorStore.getState().convertVersionHistoryTabToNormal(activeTab.fileId);
        } catch (e) {
          console.error('Failed to save:', e);
          message.error('保存失败');
        }
      },
    });
  }, [activeTab?.fileId, activeTab?.filePath, contents]);

  //! ========== Version History Tab: Handle content change (single mode) ==========
  const handleVersionHistoryContentChange = useCallback((value: string | undefined) => {
    if (!activeTab?.fileId || value === undefined) return;
    //! Update content in store (for :original key)
    const newContents = { ...useEditorStore.getState().contents };
    newContents[activeTab.fileId + ':original'] = value;
    useEditorStore.setState({ contents: newContents });
  }, [activeTab?.fileId]);

  //! ========== Diff Tab: Sync local state with diffInfo when tab changes ==========
  useEffect(() => {
    if (isDiffTab && diffInfo) {
      setOriginalRunId(diffInfo.originalRunId);
      setModifiedRunId(diffInfo.modifiedRunId);
    }
  }, [isDiffTab, diffInfo?.originalRunId, diffInfo?.modifiedRunId]);

  //! ========== Diff Tab: Load version list when diff tab opens ==========
  useEffect(() => {
    if (!isDiffTab || !activeTab?.filePath) return;

    const loadVersions = async () => {
      const taskId = useEditorStore.getState().currentTaskId;
      if (!taskId) return;

      setIsLoadingDiffVersions(true);
      try {
        const list = await fileVersionsList(taskId, activeTab.filePath);
        setDiffVersions(list);
      } catch (e) {
        console.error('Failed to load versions:', e);
      } finally {
        setIsLoadingDiffVersions(false);
      }
    };
    loadVersions();
  }, [isDiffTab, activeTab?.filePath]);

  //! ========== Regular Editor Hooks ==========

  //! Handle editor mount
  const handleEditorMount: OnMount = (editor, monaco) => {
    monacoRef.current = monaco;

    //! Store editor instance by fileId for scroll position saving
    if (activeTabId) {
      editorInstances.set(activeTabId, editor);
    }

    //! Register save shortcut (use ref to avoid stale closure)
    editor.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyS, () => {
      if (activeTabId && onSaveRef.current) {
        onSaveRef.current(activeTabId);
      }
    });

    //! Listen for selection changes
    editor.onDidChangeCursorSelection(() => {
      if (!onSelectionChange) return;

      const selection = editor.getSelection();
      const model = editor.getModel();

      if (selection && model) {
        const text = model.getValueInRange(selection);

        if (text) {
          const startPosition = selection.getStartPosition();
          const startOffset = model.getOffsetAt(startPosition);
          const byteCount = new TextEncoder().encode(text).length;

          onSelectionChange({
            text,
            startLine: selection.startLineNumber,
            endLine: selection.endLineNumber,
            byteOffset: startOffset,
            byteCount: byteCount,
          });
        } else {
          onSelectionChange(null);
        }
      } else {
        onSelectionChange(null);
      }
    });

    //! Restore scroll position from scrollCache
    if (currentTaskId && activeTab) {
      const cachedPosition = getScrollCacheEntry(currentTaskId, activeTab.filePath);
      if (cachedPosition) {
        setTimeout(() => {
          editor.revealLine(cachedPosition, 0);
        }, 50);
      }
    }

    //! Set initial prevActiveTabId
    prevActiveTabIdRef.current = activeTabId;
  };

  //! Handle content change
  const handleContentChange = useCallback((value: string | undefined) => {
    if (activeTabId && value !== undefined) {
      updateContent(activeTabId, value);
    }
  }, [activeTabId, updateContent]);

  //! Save scroll position when switching tabs
  useEffect(() => {
    if (prevActiveTabIdRef.current && prevActiveTabIdRef.current !== activeTabId && currentTaskId) {
      const prevTab = tabs.find(t => t.fileId === prevActiveTabIdRef.current);
      if (prevTab) {
        const prevEditor = editorInstances.get(prevActiveTabIdRef.current);
        if (prevEditor) {
          const visibleRanges = prevEditor.getVisibleRanges();
          if (visibleRanges && visibleRanges.length > 0) {
            const firstVisibleLine = visibleRanges[0].startLineNumber;
            updateScrollCacheEntry(currentTaskId, prevTab.filePath, firstVisibleLine);
          }
        }
      }
    }
    prevActiveTabIdRef.current = activeTabId;
  }, [activeTabId, tabs, currentTaskId]);

  //! Load content when tab opened but content not loaded
  useEffect(() => {
    if (activeTab && activeTab.loadedAt === 0 && onLoad) {
      onLoad(activeTab.fileId);
    }
  }, [activeTab, onLoad]);

  //! ========== Diff Tab Handlers ==========

//! Handle version change - load content and update store
const handleVersionChange = useCallback(async (side: 'original' | 'modified', blobId: string) => {
  if (!activeTab?.filePath) return;
  const taskId = useEditorStore.getState().currentTaskId;
  if (!taskId) return;

  setIsLoadingDiffContent(true);
  try {
    const result = await fileVersionGet(taskId, activeTab.filePath, blobId);
    const version = diffVersions.find(v => v.blob_id === blobId);
    const label = version ? `${version.timestamp_str} - ${version.commit_message || '手动保存'}` : blobId;
    const runId = version?.run_id || '';

    //! Update store
    const storeContents = useEditorStore.getState().contents;
    const key = activeTab.fileId + ':' + side;
    const newContents = { ...storeContents, [key]: result.content };

    //! Update diffInfo (keep run_id for compatibility)
    const storeTabs = useEditorStore.getState().tabs;
    const newTabs = storeTabs.map(t => {
      if (t.fileId === activeTab.fileId && t.diffInfo) {
        return {
          ...t,
          diffInfo: {
            ...t.diffInfo,
            [side === 'original' ? 'originalRunId' : 'modifiedRunId']: runId,
            [side === 'original' ? 'originalLabel' : 'modifiedLabel']: label,
            //! Add blob_id tracking
            [side === 'original' ? 'originalBlobId' : 'modifiedBlobId']: blobId,
          },
        };
      }
      return t;
    });

    useEditorStore.setState({
      contents: newContents,
      tabs: newTabs,
    });

    //! Update local state (keep run_id for backward compatibility)
    if (side === 'original') {
      setOriginalRunId(runId);
    } else {
      setModifiedRunId(runId);
    }
  } catch (e) {
    console.error('Failed to load version content:', e);
    message.error('加载版本内容失败');
  } finally {
    setIsLoadingDiffContent(false);
  }
}, [activeTab?.fileId, activeTab?.filePath, diffVersions]);

  //! Swap diff tab function
  const handleSwap = useCallback(() => {
    if (!activeTab?.fileId) return;
    useEditorStore.getState().swapDiffTab(activeTab.fileId);
    //! Update local state
    const newInfo = useEditorStore.getState().tabs.find(t => t.fileId === activeTab.fileId)?.diffInfo;
    if (newInfo) {
      setOriginalRunId(newInfo.modifiedRunId);
      setModifiedRunId(newInfo.originalRunId);
    }
  }, [activeTab?.fileId]);

  //! ========== Render ==========

  //! Loading state
  if (isLoading) {
    return (
      <div style={{ display: 'flex', justifyContent: 'center', alignItems: 'center', height: '100%' }}>
        <Spin size="large" />
      </div>
    );
  }

  //! Empty state
  if (!activeTab) {
    return null;
  }

  //! Binary file handling
  if (activeTab.fileType === 'binary') {
    return (
      <div style={{ display: 'flex', justifyContent: 'center', alignItems: 'center', height: '100%', color: '#999' }}>
        <p>此文件类型不支持编辑</p>
      </div>
    );
  }

  //! Key for forcing remount
  const editorKey = `${activeTabId}_${activeTab.loadedAt || 0}`;

  //! ========== Version History Tab Render ==========
  if (isVersionHistoryTab) {
    //! Get content for display
    const leftContent = contents[activeTab.fileId + ':original'] || '';
    const rightContent = contents[activeTab.fileId + ':modified'] || '';

    //! Determine mode: single view (right = <无>) or diff mode
    const isDiffMode = rightBlobId !== NO_VERSION_VALUE;

    //! Get current version label
    const currentVersion = versions.find(v => v.blob_id === leftBlobId);
    const leftLabel = currentVersion
      ? `${currentVersion.timestamp_str} - ${currentVersion.commit_message || '手动保存'}`
      : '选择版本';

    //! Build select options
    const versionOptions = versions.map(v => ({
      value: v.blob_id,
      label: `${v.timestamp_str} - ${v.commit_message || '手动保存'}`,
    }));

    //! Right select has additional <无> option at the start
    const rightOptions = [
      { value: NO_VERSION_VALUE, label: NO_VERSION_VALUE },
      ...versionOptions,
    ];

    //! Custom dropdown content for left version select (with delete button)
    const leftDropdownContent = (
      <div
        style={{
          minWidth: 280,
          maxHeight: 400,
          overflowY: 'auto',
          backgroundColor: '#fff',
          borderRadius: 8,
          boxShadow: '0 2px 8px rgba(0,0,0,0.15)',
        }}
      >
        {isLoadingVersions ? (
          <div style={{ padding: 24, textAlign: 'center' }}>
            <Spin size="small" />
          </div>
        ) : versions.length === 0 ? (
          <div style={{ padding: 16, color: '#999' }}>暂无历史版本</div>
        ) : (
          versions.map((v) => (
            <div
              key={v.blob_id}
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                padding: '8px 12px',
                cursor: 'pointer',
                backgroundColor: v.blob_id === leftBlobId ? '#e6f7ff' : 'transparent',
                transition: 'background 0.2s',
              }}
              onMouseEnter={(e) => {
                if (v.blob_id !== leftBlobId) {
                  e.currentTarget.style.backgroundColor = '#f5f5f5';
                }
              }}
              onMouseLeave={(e) => {
                if (v.blob_id !== leftBlobId) {
                  e.currentTarget.style.backgroundColor = 'transparent';
                }
              }}
              onClick={() => handleVersionHistoryChange('left', v.blob_id)}
            >
              <div style={{ flex: 1, overflow: 'hidden' }}>
                <div
                  style={{
                    fontWeight: v.blob_id === leftBlobId ? 500 : 400,
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                  }}
                >
                  {v.commit_message || '手动保存'}
                </div>
                <div style={{ color: '#999', fontSize: '12px' }}>{v.timestamp_str}</div>
              </div>
              <Button
                type="text"
                size="small"
                icon={<DeleteOutlined />}
                danger
                onClick={(e) => {
                  e.stopPropagation();
                  handleDeleteVersion(v.blob_id);
                }}
              />
            </div>
          ))
        )}
      </div>
    );

    //! Handle diff editor mount - store reference for cleanup
    const handleDiffEditorMount = (editor: any, monaco: any) => {
      diffEditorRef.current = editor;
      monacoRef.current = monaco;
    };

    return (
      <div style={{ height: '100%', width: '100%' }}>
        {/* Version history header with Dropdown and Select */}
        <div className="diff-editor-header">
          {/* Left: Dropdown for version select with delete */}
          <Dropdown
            popupRender={() => leftDropdownContent}
            trigger={['click']}
            disabled={isLoadingContent}
          >
            <Button size="small" icon={<HistoryOutlined />} loading={isLoadingVersions}>
              {leftLabel.length > 30 ? leftLabel.slice(0, 30) + '...' : leftLabel}
            </Button>
          </Dropdown>

          {/* Swap button - only show when in diff mode */}
          {isDiffMode && (
            <Button
              size="small"
              icon={<SwapOutlined />}
              onClick={handleVersionHistorySwap}
              disabled={isLoadingContent}
            >
              交换
            </Button>
          )}

          {/* Right select: <无> + version list */}
          <Select
            className="diff-select-right"
            value={rightBlobId}
            options={rightOptions}
            onChange={(val) => handleVersionHistoryChange('right', val)}
            loading={isLoadingVersions}
            disabled={isLoadingContent}
            placeholder="对比版本"
            popupMatchSelectWidth={false}
            style={{ minWidth: 120 }}
          />

          {/* Save button - only show in single mode */}
          {!isDiffMode && (
            <Button
              size="small"
              type="primary"
              icon={<SaveOutlined />}
              onClick={handleSaveVersionHistory}
              disabled={isLoadingContent}
            >
              保存
            </Button>
          )}
        </div>

        {/* Loading overlay */}
        {isLoadingContent && (
          <div className="diff-loading-overlay">
            <Spin />
          </div>
        )}

        {/* Render Editor or DiffEditor based on mode */}
        //! Use unique key to force remount when switching mode or versions
        {isDiffMode ? (
          <DiffEditor
            key={`vh-diff-${leftBlobId}-${rightBlobId}`}
            height="calc(100% - 40px)"
            language={language}
            original={leftContent}
            modified={rightContent}
            onMount={handleDiffEditorMount}
            options={{
              readOnly: true,
              renderSideBySide: true,
              minimap: { enabled: false },
              scrollBeyondLastLine: false,
              fontSize: 14,
              lineNumbers: 'on',
              wordWrap: 'on',
              automaticLayout: true,
            }}
            theme="vs-light"
            loading={<Spin />}
          />
        ) : (
          <Editor
            key={`vh-single-${leftBlobId}`}
            height="calc(100% - 40px)"
            language={language}
            value={leftContent}
            onChange={handleVersionHistoryContentChange}
            theme="vs-light"
            options={{
              readOnly: false,
              fontSize: 14,
              lineNumbers: 'on',
              minimap: { enabled: false },
              wordWrap: 'on',
              automaticLayout: true,
              scrollBeyondLastLine: false,
              tabSize: 2,
            }}
            loading={<Spin />}
          />
        )}
      </div>
    );
  }

  //! ========== Diff Tab Render ==========
  if (isDiffTab) {
    //! Build select options (use blob_id for diff tab too)
    const versionOptions = diffVersions.map(v => ({
      value: v.blob_id,
      label: `${v.timestamp_str} - ${v.commit_message || '手动保存'}`,
    }));

    //! Get diff contents
    const originalContent = contents[activeTab.fileId + ':original'] || '';
    const modifiedContent = contents[activeTab.fileId + ':modified'] || '';

    //! Handle diff editor mount
    const handleDiffTabMount = (editor: any, monaco: any) => {
      diffTabEditorRef.current = editor;
      monacoRef.current = monaco;
    };

    return (
      <div style={{ height: '100%', width: '100%' }}>
        {/* Diff header with Select dropdowns and swap button */}
        <div className="diff-editor-header">
          <Select
            className="diff-select-left"
            value={originalBlobId}
            options={versionOptions}
            onChange={(val) => {
              //! Update blob_id and corresponding run_id
              const version = diffVersions.find(v => v.blob_id === val);
              if (version) {
                setOriginalRunId(version.run_id);
                handleVersionChange('original', val);
              }
            }}
            loading={isLoadingDiffVersions}
            disabled={isLoadingDiffContent}
            placeholder="选择原始版本"
            popupMatchSelectWidth={false}
          />
          <Button
            size="small"
            icon={<SwapOutlined />}
            onClick={handleSwap}
            disabled={isLoadingDiffContent}
          >
            交换
          </Button>
          <Select
            className="diff-select-right"
            value={modifiedBlobId}
            options={versionOptions}
            onChange={(val) => {
              //! Update blob_id and corresponding run_id
              const version = diffVersions.find(v => v.blob_id === val);
              if (version) {
                setModifiedRunId(version.run_id);
                handleVersionChange('modified', val);
              }
            }}
            loading={isLoadingDiffVersions}
            disabled={isLoadingDiffContent}
            placeholder="选择修改版本"
            popupMatchSelectWidth={false}
          />
        </div>
        {/* Loading overlay */}
        {isLoadingDiffContent && (
          <div className="diff-loading-overlay">
            <Spin />
          </div>
        )}
        <DiffEditor
          key={`diff-tab-${originalBlobId}-${modifiedBlobId}`}
          height="calc(100% - 40px)"
          language={language}
          original={originalContent}
          modified={modifiedContent}
          onMount={handleDiffTabMount}
          options={{
            readOnly: true,
            renderSideBySide: true,
            minimap: { enabled: false },
            scrollBeyondLastLine: false,
            fontSize: 14,
            lineNumbers: 'on',
            wordWrap: 'on',
            automaticLayout: true,
          }}
          theme="vs-light"
          loading={<Spin />}
        />
      </div>
    );
  }

  //! ========== Regular Editor Render ==========
  //! Get content for defaultValue
  const content = contents[activeTab.fileId] || '';

  //! Render regular Editor
  return (
    <div style={{ height: '100%', width: '100%' }}>
      <Editor
        height="100%"
        language={language}
        defaultValue={content}
        onChange={handleContentChange}
        onMount={handleEditorMount}
        theme="vs-light"
        key={editorKey}
        options={{
          fontSize: 14,
          lineNumbers: 'on',
          minimap: { enabled: false },
          wordWrap: 'on',
          automaticLayout: true,
          scrollBeyondLastLine: false,
          readOnly: activeTab.isVersionView,
          tabSize: 2,
          renderWhitespace: 'selection',
          folding: true,
          bracketPairColorization: { enabled: true },
          hover: { enabled: false },
        }}
        loading={<Spin />}
      />
    </div>
  );
}