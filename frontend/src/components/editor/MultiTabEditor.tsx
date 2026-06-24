//! Multi-Tab Editor Component
//!
//! Combined multi-tab file editor with TabBar, EditorArea, Preview, StatusBar
//! Version history: unified panel for viewing and comparing versions

import { useCallback } from 'react';
import { useTranslation } from 'react-i18next';
import { Button, Spin, message, Modal } from 'antd';
import { EditOutlined, EyeOutlined, SaveOutlined, ExclamationCircleOutlined, HistoryOutlined, BranchesOutlined, ExportOutlined } from '@ant-design/icons';
import { useEditorStore, FileType } from '../../store/editor';
import { TabBar, EditorArea, MarkdownPreview, HtmlPreview, EditorStatusBar, EmptyState } from './index';
import { TerminalTab } from '../TerminalTab';
import { fileRead, fileWrite } from '../../services/api';
import './MultiTabEditor.css';

interface Props {
  //! Task ID for API calls
  taskId: string;
  //! Callback when file is saved
  onFileSaved?: () => void;
  //! Callback when selection changes in editor
  onSelectionChange?: (selection: { text: string; startLine: number; endLine: number; byteOffset: number; byteCount: number } | null) => void;
  //! Callback to expand editor
  onExpand?: () => void;
  //! Whether current file is an artifact
  isArtifact?: boolean;
  //! Callback to open trace drawer
  onOpenTrace?: (path: string) => void;
  //! Callback when tab is closed (notify parent to sync selectedFilePath)
  onTabClose?: (closedFilePath: string, newActiveFilePath: string | null) => void;
  //! Callback when editor is collapsed
  onCollapse?: () => void;
}

export default function MultiTabEditor({
  taskId,
  onFileSaved,
  onSelectionChange,
  onExpand,
  isArtifact,
  onOpenTrace,
  onTabClose,
  onCollapse,
}: Props) {
  const { t } = useTranslation();
  const {
    tabs,
    activeTabId,
    contents,
    isLoading,
    loadContent,
    markSaved,
    getActiveTab,
    convertVersionTabToNormal,
    openVersionHistoryTab,
    setPreviewMode,
  } = useEditorStore();

  //! Get active tab
  const activeTab = getActiveTab();

  //! Preview mode is now per-tab, get from active tab
  const previewMode = activeTab?.previewMode || 'edit';

  //! Handle tab close - notify parent to sync selectedFilePath
  const handleTabClose = useCallback((closedFileId: string) => {
    const closedTab = tabs.find(t => t.fileId === closedFileId);
    if (!closedTab) return;

    // Find what will be the new active tab after close
    const remainingTabs = tabs.filter(t => t.fileId !== closedFileId);
    const closedIndex = tabs.findIndex(t => t.fileId === closedFileId);
    const newActiveTab = remainingTabs.length > 0
      ? remainingTabs[Math.max(0, closedIndex - 1)]
      : null;

    // Notify parent
    onTabClose?.(closedTab.filePath, newActiveTab?.filePath || null);
  }, [tabs, onTabClose]);

  //! Handle file content load
  //! Only load for regular file tabs (not terminal/backgroundTool/diff/versionHistory)
  const handleLoadContent = useCallback(async (fileId: string) => {
    const tab = tabs.find(t => t.fileId === fileId);
    if (!tab) return;

    // Skip loading for special tab types or tabs without valid filePath
    if (tab.isTerminalTab ||
        tab.isBackgroundToolTab ||
        tab.isDiffTab ||
        tab.isVersionHistoryTab ||
        tab.fileType === 'binary' ||
        !tab.filePath) {  // Skip if filePath is empty (e.g. virtual tabs)
      return;
    }

    try {
      const content = await fileRead(taskId, tab.filePath);
      loadContent(fileId, content);
    } catch (e) {
      console.error('Failed to load file:', e);
      message.error(t('editor.loadFileFailed'));
    }
  }, [taskId, tabs, loadContent, t]);

  //! Handle file save
  const handleSaveFile = useCallback(async (fileId: string) => {
    console.log('[MultiTabEditor] handleSaveFile called for:', fileId);
    const tab = tabs.find(t => t.fileId === fileId);
    const content = contents[fileId];
    console.log('[MultiTabEditor] tab found:', tab?.fileName, 'content length:', content?.length);
    if (!tab || content === undefined) {
      console.log('[MultiTabEditor] Early return: tab or content missing');
      return;
    }

    // If it's a version view, show confirmation
    if (tab.isVersionView) {
      Modal.confirm({
        title: '保存历史版本',
        icon: <ExclamationCircleOutlined />,
        content: `保存将覆盖当前磁盘版本 "${tab.filePath}"，确定继续？`,
        okText: '确定保存',
        cancelText: '取消',
        onOk: async () => {
          try {
            await fileWrite(taskId, tab.filePath, content);
            // Convert version tab to normal file tab
            convertVersionTabToNormal(fileId);
            message.success(t('editor.fileSaved'));
            onFileSaved?.();
          } catch (e) {
            console.error('Failed to save file:', e);
            message.error(t('editor.saveFileFailed'));
          }
        },
      });
    } else {
      // Normal save
      try {
        console.log('[MultiTabEditor] Calling fileWrite:', taskId, tab.filePath, 'content length:', content.length);
        const result = await fileWrite(taskId, tab.filePath, content);
        console.log('[MultiTabEditor] fileWrite result:', result);
        markSaved(fileId);
        message.success(t('editor.fileSaved'));
        onFileSaved?.();
      } catch (e) {
        console.error('Failed to save file:', e);
        message.error(t('editor.saveFileFailed'));
      }
    }
  }, [taskId, tabs, contents, markSaved, onFileSaved, t, convertVersionTabToNormal]);

  //! Handle reload
  const handleReload = useCallback(async (fileId: string) => {
    const tab = tabs.find(t => t.fileId === fileId);
    if (!tab) return;

    try {
      const content = await fileRead(taskId, tab.filePath);
      loadContent(fileId, content);
      message.success(t('editor.fileReloaded'));
    } catch (e) {
      console.error('Failed to reload file:', e);
      message.error(t('editor.reloadFailed'));
    }
  }, [taskId, tabs, loadContent, t]);

  //! Note: Ctrl+S / Cmd+S save shortcut is handled by Monaco editor's addCommand in EditorArea.tsx

  //! Toggle preview mode for markdown/html files
  const togglePreviewMode = () => {
    if (!activeTabId || !activeTab) return;

    const newMode = previewMode === 'edit' ? 'preview' : previewMode === 'preview' ? 'edit' : 'split';
    setPreviewMode(activeTabId, newMode);
  };

  //! Empty state
  if (tabs.length === 0) {
    return <EmptyState />;
  }

  //! Loading state for initial load
  if (isLoading && activeTabId && !contents[activeTabId]) {
    return (
      <div className="multi-tab-editor">
        <div className="editor-loading">
          <Spin size="large" />
        </div>
      </div>
    );
  }

  //! Binary file handling (image/document/spreadsheet handled by EditorArea)
  if (activeTab && activeTab.fileType === FileType.Binary) {
    return (
      <div className="multi-tab-editor">
        <TabBar onReload={handleReload} onSave={handleSaveFile} onTabClose={handleTabClose} onCollapse={onCollapse} />
        <div className="binary-file-placeholder">
          <p>{t('editor.fileTypeNotSupported')}</p>
          <p style={{ fontSize: '12px', color: '#999' }}>{activeTab.fileName}</p>
        </div>
      </div>
    );
  }

  //! Content for display
  const displayContent = activeTabId ? contents[activeTabId] || '' : '';

  return (
    <div className="multi-tab-editor">
      {/* Tab Bar */}
      <TabBar onReload={handleReload} onSave={handleSaveFile} onTabClose={handleTabClose} onCollapse={onCollapse} />

      {/* Toolbar */}
      {activeTab && !activeTab.isBackgroundToolTab && !activeTab.isTerminalTab && (
        <div className="editor-toolbar">
          {/* Left: File info */}
          <div className="toolbar-left">
            <span className="toolbar-file-name">
              {activeTab.fileName}
            </span>
          </div>

          {/* Right: Actions */}
          <div className="toolbar-right">
            {/* View Trace button */}
            {isArtifact && !activeTab.isVersionView && onOpenTrace && (
              <Button
                size="small"
                icon={<BranchesOutlined />}
                onClick={() => onOpenTrace(activeTab.filePath)}
              >
                {t('editor.viewTrace')}
              </Button>
            )}

            {/* Markdown/HTML preview toggle - hidden for version history tab */}
            {(activeTab.fileType === FileType.Markdown || activeTab.fileType === FileType.Html) && !activeTab.isVersionHistoryTab && (
              <Button
                size="small"
                icon={previewMode === 'preview' ? <EditOutlined /> : <EyeOutlined />}
                onClick={togglePreviewMode}
              >
                {previewMode === 'preview' ? t('editor.edit') : t('editor.preview')}
              </Button>
            )}

            {/* Document/PDF open in new tab - only for PDF, not DOCX */}
            {activeTab.fileType === FileType.Document &&
             !activeTab.fileName.toLowerCase().endsWith('.docx') && (
              <Button
                size="small"
                icon={<ExportOutlined />}
                onClick={() => window.open(`/api/files/${taskId}/${activeTab.filePath}`, '_blank')}
              >
                {t('preview.openInNewTab') || '新标签页中打开'}
              </Button>
            )}

            {/* Image open in new tab */}
            {activeTab.fileType === FileType.Image && (
              <Button
                size="small"
                icon={<ExportOutlined />}
                onClick={() => window.open(`/api/files/${taskId}/${activeTab.filePath}`, '_blank')}
              >
                {t('preview.openInNewTab') || '新标签页中打开'}
              </Button>
            )}

            {/* Spreadsheet open in new tab */}
            {activeTab.fileType === FileType.Spreadsheet && (
              <Button
                size="small"
                icon={<ExportOutlined />}
                onClick={() => window.open(`/api/files/${taskId}/${activeTab.filePath}`, '_blank')}
              >
                {t('preview.downloadFile') || '下载文件'}
              </Button>
            )}

            {/* Version history button - opens version history tab */}
            {/* Hide for DOCX files */}
            {!activeTab.isVersionView &&
             !activeTab.isDiffTab &&
             !activeTab.isVersionHistoryTab &&
             !activeTab.fileName.toLowerCase().endsWith('.docx') && (
              <Button
                size="small"
                icon={<HistoryOutlined />}
                onClick={() => openVersionHistoryTab(activeTab.filePath, activeTab.fileName, activeTab.fileType)}
              >
                版本历史
              </Button>
            )}

            {/* Save button - hidden for version history tab and preview-only types */}
            {!activeTab.isVersionHistoryTab &&
             activeTab.fileType !== FileType.Document &&
             activeTab.fileType !== FileType.Image &&
             activeTab.fileType !== FileType.Spreadsheet && (
              <Button
                size="small"
                type="primary"
                icon={<SaveOutlined />}
                disabled={!activeTab.isUnsaved}
                onClick={() => handleSaveFile(activeTab.fileId)}
              >
                {t('editor.save')}
              </Button>
            )}

            {/* Expand button */}
            {onExpand && (
              <Button size="small" onClick={onExpand}>
                {t('editor.expand')}
              </Button>
            )}
          </div>
        </div>
      )}

      {/* Editor Area */}
      <div className="editor-content">
        {/* Terminal Tabs - render all, show only active (keep WebSocket alive) */}
        {tabs.filter(t => t.isTerminalTab).map(t => (
          <div
            key={t.terminalInfo?.toolContextId}
            style={{ display: t.isActive ? 'block' : 'none', height: '100%' }}
          >
            <TerminalTab tab={t} />
          </div>
        ))}

        {/* Non-terminal tabs */}
        {!activeTab?.isTerminalTab && (
          previewMode === 'preview' && activeTab?.fileType === FileType.Markdown ? (
            <MarkdownPreview content={displayContent} />
          ) : previewMode === 'preview' && activeTab?.fileType === FileType.Html ? (
            <HtmlPreview content={displayContent} />
          ) : previewMode === 'split' && activeTab?.fileType === FileType.Markdown ? (
            <div className="split-view">
              <div className="split-editor">
                <EditorArea onSave={handleSaveFile} onLoad={handleLoadContent} onSelectionChange={onSelectionChange} taskId={taskId} />
              </div>
              <div className="split-preview">
                <MarkdownPreview content={displayContent} />
              </div>
            </div>
          ) : (
            <EditorArea onSave={handleSaveFile} onLoad={handleLoadContent} onSelectionChange={onSelectionChange} taskId={taskId} />
          )
        )}
      </div>

      {/* Status Bar - hidden for BackgroundTool tab and Terminal tab */}
      {!activeTab?.isBackgroundToolTab && !activeTab?.isTerminalTab && (
        <EditorStatusBar onSave={handleSaveFile} />
      )}
    </div>
  );
}