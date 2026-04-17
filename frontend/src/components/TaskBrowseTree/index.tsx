//! Task browse tree component - VSCode-style tree file browser
//!
//! Features:
//! - Click folder to expand/collapse (in-place)
//! - Nested folder support
//! - Lazy loading of subfolders
//! - 使用 FolderStatusStore 管理展开状态，支持 hash 恢复
//! - 右键菜单支持复制文件名/路径
//! - 空区域右键可在根目录创建文件/文件夹

import { useState, useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { message } from 'antd';
import { fileWrite } from '../../services/api';
import { useFolderStatusStore } from '../../store/folderStatusStore';
import { useEditorStore } from '../../store/editorStore';
import { FolderIcon, FileIcon, Loader2 } from '../Icons';
import { TreeNodeView } from './TreeNodeView';
import { loadNodeChildren, updateNodeInTree } from './nodeLoading';
import type { TreeNode, TaskBrowseTreeProps } from './types';

export function TaskBrowseTree({ taskId, selectedFilePath, onFileSelect, onArtifactChange, refreshKey }: TaskBrowseTreeProps) {
  const { t } = useTranslation();
  const [rootNode, setRootNode] = useState<TreeNode>({
    name: '',
    path: '',
    type: 'folder',
    loaded: false,
    expanded: true,
    children: [],
    loading: false,
  });

  // Root context menu state
  const [showRootMenu, setShowRootMenu] = useState(false);
  const [rootMenuPos, setRootMenuPos] = useState({ x: 0, y: 0 });

  // 从 store 获取展开状态
  const { isFolderExpanded } = useFolderStatusStore();

  // Reset root node when taskId changes
  useEffect(() => {
    setRootNode({
      name: '',
      path: '',
      type: 'folder',
      loaded: false,
      expanded: true,
      children: [],
      loading: false,
    });
  }, [taskId]);

  // Reset root node when refreshKey changes
  useEffect(() => {
    if (refreshKey !== undefined && refreshKey > 0) {
      setRootNode({
        name: '',
        path: '',
        type: 'folder',
        loaded: false,
        expanded: true,
        children: [],
        loading: false,
      });
    }
  }, [refreshKey]);

  // Load root when not loaded
  useEffect(() => {
    if (!rootNode.loaded && !rootNode.loading) {
      loadNodeChildren(rootNode, setRootNode, taskId, isFolderExpanded);
    }
  }, [taskId, rootNode.loaded, rootNode.loading]);

  // Close root menu when clicking outside
  useEffect(() => {
    if (!showRootMenu) return;

    const handleClick = (e: MouseEvent) => {
      if (!(e.target as HTMLElement).closest('.context-menu')) {
        setShowRootMenu(false);
      }
    };

    const timer = setTimeout(() => document.addEventListener('click', handleClick), 0);
    return () => {
      clearTimeout(timer);
      document.removeEventListener('click', handleClick);
    };
  }, [showRootMenu]);

  // Root context menu handlers
  const handleRootContextMenu = (e: React.MouseEvent) => {
    const target = e.target as HTMLElement;
    if (target.closest('[data-node]')) {
      return;
    }
    e.preventDefault();
    setRootMenuPos({ x: e.clientX, y: e.clientY });
    setShowRootMenu(true);
  };

  const handleRootNewFolder = async () => {
    if (!taskId) return;
    const folderName = prompt(t('editor.folderNamePrompt'));
    if (!folderName?.trim()) {
      setShowRootMenu(false);
      return;
    }
    try {
      await fileWrite(taskId, `${folderName.trim()}/.gitkeep`, '');
      setShowRootMenu(false);
      message.success(t('editor.folderCreated'));
    } catch (e) {
      console.error('Failed to create folder:', e);
      alert(t('editor.createFolderFailed'));
    }
  };

  const handleRootNewFile = async () => {
    if (!taskId) return;
    const fileName = prompt(t('editor.fileNamePrompt'));
    if (!fileName?.trim()) {
      setShowRootMenu(false);
      return;
    }
    try {
      await fileWrite(taskId, fileName.trim(), '');
      setShowRootMenu(false);
      message.success(t('editor.fileCreated'));
      const { openFile } = useEditorStore.getState();
      openFile({
        name: fileName.trim(),
        path: fileName.trim(),
        isDirectory: false,
      }, '');
      onFileSelect(fileName.trim());
    } catch (e) {
      console.error('Failed to create file:', e);
      alert(t('editor.createFileFailed'));
    }
  };

  return (
    <div style={{
      height: '100%',
      overflow: 'auto',
      padding: 'var(--space-2) 0',
    }}
      onContextMenu={handleRootContextMenu}
    >
      {rootNode.loading ? (
        <div style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          padding: 'var(--space-4)',
          color: 'var(--text-tertiary)',
          gap: 'var(--space-2)',
        }}>
          <Loader2 size={16} className="animate-spin" />
          <span>{t('common.loading')}</span>
        </div>
      ) : (
        rootNode.children.map((child, index) => (
          <TreeNodeView
            key={child.path}
            node={child}
            taskId={taskId}
            selectedFilePath={selectedFilePath}
            onFileSelect={onFileSelect}
            onUpdateNode={(targetPath, updater) => updateNodeInTree(rootNode, targetPath, updater, setRootNode)}
            onArtifactChange={onArtifactChange}
            level={0}
            isLastChild={index === rootNode.children.length - 1}
            t={t}
          />
        ))
      )}

      {/* Root context menu */}
      {showRootMenu && (
        <div
          className="context-menu"
          style={{
            position: 'fixed',
            left: rootMenuPos.x,
            top: rootMenuPos.y,
            zIndex: 1000,
            background: 'var(--bg)',
            border: '1px solid var(--separator)',
            borderRadius: 'var(--radius-sm)',
            boxShadow: '0 2px 8px rgba(0,0,0,0.15)',
            minWidth: 140,
            padding: 'var(--space-1)',
          }}
        >
          <button
            onClick={handleRootNewFolder}
            style={{
              width: '100%',
              display: 'flex',
              alignItems: 'center',
              gap: 'var(--space-2)',
              padding: 'var(--space-2) var(--space-3)',
              border: 'none',
              background: 'transparent',
              cursor: 'pointer',
              borderRadius: 'var(--radius-sm)',
              fontSize: 'var(--text-footnote)',
              color: 'var(--text-primary)',
            }}
          >
            <FolderIcon size={14} />
            {t('editor.newFolder')}
          </button>
          <button
            onClick={handleRootNewFile}
            style={{
              width: '100%',
              display: 'flex',
              alignItems: 'center',
              gap: 'var(--space-2)',
              padding: 'var(--space-2) var(--space-3)',
              border: 'none',
              background: 'transparent',
              cursor: 'pointer',
              borderRadius: 'var(--radius-sm)',
              fontSize: 'var(--text-footnote)',
              color: 'var(--text-primary)',
            }}
          >
            <FileIcon size={14} />
            {t('editor.newFile')}
          </button>
        </div>
      )}
    </div>
  );
}

// Re-export types
export type { TreeNode, TaskBrowseTreeProps, TreeNodeViewProps } from './types';
export { isEditableFile, formatSize } from './utils';