//! Task browse tree component - VSCode-style tree file browser
//!
//! Features:
//! - Click folder to expand/collapse (in-place)
//! - Nested folder support
//! - Lazy loading of subfolders
//! - 使用 FolderStatusStore 理展开状态，支持 hash 恢复
//! - 右键菜单支持复制文件名/路径
//! - 空区域右键可在根目录创建文件/文件夹
//! - 拖拽移动文件（react-dnd）

import { useState, useEffect, useRef, useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { useDrop } from 'react-dnd';
import { message } from 'antd';
import { fileWrite, fileMove, filePasteFromClipboard } from '../../services/api';
import { useFolderStatusStore } from '../../store/folderStatusStore';
import { useEditorStore } from '../../store/editorStore';
import { FolderIcon, FileIcon, Loader2, Search, X, Copy, ChevronLeft, ArrowDownAZ, Clock } from '../Icons';
import { TreeNodeView } from './TreeNodeView';
import { loadNodeChildren, updateNodeInTree } from './nodeLoading';
import { filterTree, resortTree } from './utils';
import type { TreeNode, TaskBrowseTreeProps, DragItem, TreeSortMode } from './types';
import { DRAG_TYPE } from './types';

export function TaskBrowseTree({ taskId, selectedFilePath, onFileSelect, onArtifactChange, refreshKey, onCollapse }: TaskBrowseTreeProps & { onCollapse?: () => void }) {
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
  const [adjustedRootMenuTop, setAdjustedRootMenuTop] = useState(0);
  const rootMenuRef = useRef<HTMLDivElement>(null);

  // Smart positioning for root menu
  useEffect(() => {
    if (showRootMenu && rootMenuRef.current) {
      const menuHeight = rootMenuRef.current.offsetHeight;
      const viewportHeight = window.innerHeight;
      const bottomOverflow = rootMenuPos.y + menuHeight - viewportHeight;
      if (bottomOverflow > 0) {
        setAdjustedRootMenuTop(Math.max(10, rootMenuPos.y - bottomOverflow - 10));
      } else {
        setAdjustedRootMenuTop(rootMenuPos.y);
      }
    }
  }, [showRootMenu, rootMenuPos]);

  // Search state
  const [searchQuery, setSearchQuery] = useState('');
  // 文件树排序模式：'name'(自然排序) | 'time'(按修改时间倒序)，持久化到 localStorage
  const [sortMode, setSortMode] = useState<TreeSortMode>(() =>
    (typeof localStorage !== 'undefined' && localStorage.getItem('artifacttrace-filetree-sort')) === 'time' ? 'time' : 'name'
  );
  useEffect(() => {
    try { localStorage.setItem('artifacttrace-filetree-sort', sortMode); } catch { /* ignore */ }
  }, [sortMode]);
  // 排序模式变化时，对已加载的整棵树重新排序
  useEffect(() => {
    setRootNode(prev => resortTree(prev, sortMode));
  }, [sortMode]);
  const filteredRoot = useMemo(() => {
    if (!searchQuery.trim()) return rootNode;
    return filterTree(rootNode, searchQuery.trim());
  }, [rootNode, searchQuery]);

  // 从 store 获取展开状态
  const { isFolderExpanded } = useFolderStatusStore();

  //! Drop target for root directory
  const containerRef = useRef<HTMLDivElement>(null);
  const [{ isOverRoot }, dropRoot] = useDrop<DragItem, unknown, { isOverRoot: boolean }>(() => ({
    accept: DRAG_TYPE,
    drop: async (item, monitor) => {
      // If a nested drop target (folder node) already handled this, skip
      if (monitor.didDrop()) {
        return;
      }
      if (!taskId || item.node.path === '') return; // Cannot move root
      // Move to root (keep original name)
      const destPath = item.node.name;
      try {
        await fileMove(taskId, item.node.path, destPath);
        message.success(t('editor.moveSuccess'));
      } catch (e) {
        console.error('Failed to move:', e);
        message.error(t('editor.moveFailed'));
      }
    },
    collect: (monitor) => ({
      isOverRoot: monitor.isOver(),
    }),
  }), [taskId, t]);

  dropRoot(containerRef);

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
      loadNodeChildren(rootNode, setRootNode, taskId, isFolderExpanded, sortMode);
    }
  }, [taskId, rootNode.loaded, rootNode.loading, sortMode]);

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
    // 如果节点的菜单已显示，不显示 root menu
    // TreeNodeView 会 dispatch 'context-menu-open' 事件，我们监听它来关闭 root menu
    const target = e.target as HTMLElement;
    if (target.closest('[data-node]')) {
      return;
    }
    e.preventDefault();
    setRootMenuPos({ x: e.clientX, y: e.clientY });
    setShowRootMenu(true);
  };

  // 监听节点的 context menu 打开事件，关闭 root menu
  useEffect(() => {
    const handleNodeMenuOpen = () => setShowRootMenu(false);
    window.addEventListener('context-menu-open', handleNodeMenuOpen);
    return () => window.removeEventListener('context-menu-open', handleNodeMenuOpen);
  }, []);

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

  const handleRootPasteFile = async () => {
    if (!taskId) return;
    try {
      const result = await filePasteFromClipboard(taskId, '');
      if (result.kind === 'files') {
        const count = result.pasted?.length || 0;
        message.success(t('editor.pastedFiles', { count }));
      } else if (result.kind === 'image') {
        message.success(t('editor.pastedImage'));
      } else {
        message.info(t('editor.clipboardEmpty'));
      }
      setShowRootMenu(false);
    } catch (e) {
      console.error('Failed to paste from clipboard:', e);
      message.error(e instanceof Error ? e.message : 'Failed to paste');
      setShowRootMenu(false);
    }
  };

  return (
    <div
      style={{
        display: 'flex',
        flexDirection: 'column',
        height: '100%',
      }}
    >
      {/* Search bar row */}
      <div style={{
        display: 'flex',
        alignItems: 'center',
        gap: 'var(--space-2)',
        padding: 'var(--space-2)',
        flexShrink: 0,
      }}>
        {/* 排序切换：按名称(自然, A→Z) / 按时间，放在搜索框左侧 */}
        <button
          onClick={() => setSortMode(m => (m === 'name' ? 'time' : 'name'))}
          title={sortMode === 'name'
            ? (t('editor.sortName') || '按名称排序（当前）· 点击切换为时间')
            : (t('editor.sortTime') || '按时间排序（当前）· 点击切换为名称')}
          aria-label={t('editor.sortToggle') || '切换排序方式'}
          style={{
            width: '28px',
            height: '28px',
            padding: 0,
            border: '1px solid var(--separator)',
            background: 'var(--bg-secondary)',
            borderRadius: '6px',
            cursor: 'pointer',
            color: 'var(--text-secondary)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            flexShrink: 0,
          }}
        >
          {sortMode === 'name' ? <ArrowDownAZ size={14} /> : <Clock size={14} />}
        </button>
        {/* Search input */}
        <div style={{
          display: 'flex',
          alignItems: 'center',
          gap: 'var(--space-2)',
          padding: '6px 10px',
          background: 'var(--bg-secondary)',
          borderRadius: '6px',
          border: '1px solid var(--separator)',
          flex: 1,
          minWidth: 0,
        }}>
          <Search size={14} style={{ color: 'var(--text-secondary)', flexShrink: 0 }} />
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder={t('editor.searchFiles') || '搜索文件...'}
            style={{
              flex: 1,
              border: 'none',
              outline: 'none',
              background: 'transparent',
              fontSize: '13px',
              color: 'var(--text-primary)',
              padding: '0',
              minWidth: 0,
              lineHeight: '1.4',
            }}
          />
          {searchQuery && (
            <button
              onClick={() => setSearchQuery('')}
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                border: 'none',
                background: 'transparent',
                cursor: 'pointer',
                color: 'var(--text-secondary)',
                padding: 0,
                flexShrink: 0,
                opacity: 0.7,
                transition: 'opacity 0.2s',
              }}
              onMouseEnter={(e) => e.currentTarget.style.opacity = '1'}
              onMouseLeave={(e) => e.currentTarget.style.opacity = '0.7'}
            >
              <X size={12} />
            </button>
          )}
        </div>
        {/* Collapse button - outside search box */}
        {onCollapse && (
          <button
            onClick={onCollapse}
            title={t('taskDetail.collapseFileTree') || '收起'}
            style={{
              width: '20px',
              height: '20px',
              padding: 0,
              border: '1px solid var(--separator)',
              background: 'var(--fill-secondary)',
              cursor: 'pointer',
              color: 'var(--text-tertiary)',
              borderRadius: '3px',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              flexShrink: 0,
            }}
          >
            <ChevronLeft size={10} />
          </button>
        )}
      </div>

      {/* Tree content */}
      <div
        ref={containerRef}
        style={{
          flex: 1,
          overflow: 'auto',
          padding: 'var(--space-2) 0',
          background: isOverRoot ? 'rgba(0, 122, 255, 0.05)' : 'transparent',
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
        ) : filteredRoot.children.length > 0 ? (
          filteredRoot.children.map((child, index) => (
            <TreeNodeView
              key={child.path}
              node={child}
              taskId={taskId}
              selectedFilePath={selectedFilePath}
              onFileSelect={onFileSelect}
              onUpdateNode={(targetPath, updater) => updateNodeInTree(rootNode, targetPath, updater, setRootNode)}
              onArtifactChange={onArtifactChange}
              level={0}
              isLastChild={index === filteredRoot.children.length - 1}
              t={t}
              sortMode={sortMode}
            />
          ))
        ) : searchQuery ? (
          <div style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            padding: 'var(--space-4)',
            color: 'var(--text-tertiary)',
            fontSize: 'var(--text-footnote)',
          }}>
            {t('editor.noMatchingFiles') || '无匹配文件'}
          </div>
        ) : null}
      </div>

      {/* Root context menu */}
      {showRootMenu && (
        <div
          ref={rootMenuRef}
          className="context-menu"
          style={{
            position: 'fixed',
            left: rootMenuPos.x,
            top: adjustedRootMenuTop,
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
          {/* 粘贴文件 */}
          <button
            onClick={handleRootPasteFile}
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
            <Copy size={14} />
            {t('editor.pasteFile')}
          </button>
        </div>
      )}
    </div>
  );
}

// Re-export types
export type { TreeNode, TaskBrowseTreeProps, TreeNodeViewProps } from './types';
export { isEditableFile, formatSize } from './utils';