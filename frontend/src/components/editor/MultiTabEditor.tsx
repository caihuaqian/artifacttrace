//! Multi-Tab Editor Component
//!
//! Combined multi-tab file editor with TabBar, EditorArea, Preview, StatusBar

import { useState, useCallback, useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { Button, Spin, message } from 'antd';
import { EditOutlined, EyeOutlined, SaveOutlined } from '@ant-design/icons';
import { useEditorStore, FileType } from '../../store/editorStore';
import { TabBar, EditorArea, MarkdownPreview, EditorStatusBar, EmptyState } from './index';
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
}

export default function MultiTabEditor({
  taskId,
  onFileSaved,
  onSelectionChange,
  onExpand,
  isArtifact,
  onOpenTrace,
  onTabClose,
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
  } = useEditorStore();

  //! Preview mode for markdown files
  const [previewMode, setPreviewMode] = useState<'edit' | 'preview' | 'split'>('edit');

  //! Get active tab
  const activeTab = getActiveTab();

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
  const handleLoadContent = useCallback(async (fileId: string) => {
    const tab = tabs.find(t => t.fileId === fileId);
    if (!tab) return;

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
    const tab = tabs.find(t => t.fileId === fileId);
    const content = contents[fileId];
    if (!tab || !content) return;

    try {
      await fileWrite(taskId, tab.filePath, content);
      markSaved(fileId);
      message.success(t('editor.fileSaved'));
      onFileSaved?.();
    } catch (e) {
      console.error('Failed to save file:', e);
      message.error(t('editor.saveFileFailed'));
    }
  }, [taskId, tabs, contents, markSaved, onFileSaved, t]);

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

  //! Keyboard shortcut: Ctrl+S / Cmd+S to save
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key === 's') {
        e.preventDefault();
        if (activeTabId) {
          handleSaveFile(activeTabId);
        }
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [activeTabId, handleSaveFile]);

  //! Toggle preview mode for markdown files
  const togglePreviewMode = () => {
    if (previewMode === 'edit') {
      setPreviewMode('preview');
    } else if (previewMode === 'preview') {
      setPreviewMode('edit');
    } else {
      setPreviewMode('split');
    }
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

  //! Binary file handling
  if (activeTab && activeTab.fileType === FileType.Binary) {
    return (
      <div className="multi-tab-editor">
        <TabBar onReload={handleReload} onSave={handleSaveFile} onTabClose={handleTabClose} />
        <div className="binary-file-placeholder">
          <p>{t('editor.fileTypeNotSupported')}</p>
          <p style={{ fontSize: '12px', color: '#999' }}>{activeTab.fileName}</p>
        </div>
      </div>
    );
  }

  //! Content for display
  const content = activeTabId ? contents[activeTabId] || '' : '';

  return (
    <div className="multi-tab-editor">
      {/* Tab Bar */}
      <TabBar onReload={handleReload} onSave={handleSaveFile} onTabClose={handleTabClose} />

      {/* Toolbar */}
      {activeTab && (
        <div className="editor-toolbar">
          {/* Left: File info */}
          <div className="toolbar-left">
            <span className="toolbar-file-name">{activeTab.fileName}</span>
            {isArtifact && activeTabId === activeTab.fileId && onOpenTrace && (
              <Button
                size="small"
                type="link"
                onClick={() => onOpenTrace(activeTab.filePath)}
              >
                {t('editor.viewTrace')}
              </Button>
            )}
          </div>

          {/* Right: Actions */}
          <div className="toolbar-right">
            {/* Markdown preview toggle */}
            {activeTab.fileType === FileType.Markdown && (
              <Button
                size="small"
                icon={previewMode === 'preview' ? <EditOutlined /> : <EyeOutlined />}
                onClick={togglePreviewMode}
              >
                {previewMode === 'preview' ? t('editor.edit') : t('editor.preview')}
              </Button>
            )}

            {/* Save button */}
            <Button
              size="small"
              type="primary"
              icon={<SaveOutlined />}
              disabled={!activeTab.isUnsaved}
              onClick={() => handleSaveFile(activeTab.fileId)}
            >
              {t('editor.save')}
            </Button>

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
        {previewMode === 'preview' && activeTab?.fileType === FileType.Markdown ? (
          <MarkdownPreview content={content} />
        ) : previewMode === 'split' && activeTab?.fileType === FileType.Markdown ? (
          <div className="split-view">
            <div className="split-editor">
              <EditorArea onSave={handleSaveFile} onLoad={handleLoadContent} onSelectionChange={onSelectionChange} />
            </div>
            <div className="split-preview">
              <MarkdownPreview content={content} />
            </div>
          </div>
        ) : (
          <EditorArea onSave={handleSaveFile} onLoad={handleLoadContent} onSelectionChange={onSelectionChange} />
        )}
      </div>

      {/* Status Bar */}
      <EditorStatusBar onSave={handleSaveFile} />
    </div>
  );
}