//! Task browse tree component - VSCode-style tree file browser
//!
//! Features:
//! - Click folder to expand/collapse (in-place)
//! - Nested folder support
//! - Lazy loading of subfolders
//! - 使用 FolderStatusStore 管理展开状态，支持 hash 恢复

import { useState, useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { message } from 'antd';
import { tasksBrowse, fileDelete, fileWrite, artifactsMark, artifactsUnmark } from '../services/api';
import { useFolderStatusStore } from '../store/folderStatusStore';
import { useEditorStore } from '../store/editorStore';
import { FolderIcon, FileIcon, ChevronRight, Trash2, Star, Loader2, GitBranch } from './Icons';

/// Check if file extension is editable (not binary)
function isEditableFile(ext?: string): boolean {
  if (!ext) return true; // No extension, treat as text
  const binaryExts = new Set([
    'png', 'jpg', 'jpeg', 'gif', 'svg', 'webp', 'ico', 'bmp',
    'pdf', 'doc', 'docx', 'xls', 'xlsx', 'ppt', 'pptx',
    'zip', 'tar', 'gz', 'rar', '7z', 'bz2',
    'mp3', 'mp4', 'wav', 'avi', 'mov', 'mkv', 'flv',
    'exe', 'dll', 'so', 'dylib', 'app', 'dmg',
    'db', 'sqlite', 'sqlite3',
    'pyc', 'pyo', 'class', 'jar', 'war',
  ]);
  return !binaryExts.has(ext.toLowerCase());
}

/// Format file size
function formatSize(size?: number): string {
  if (!size) return '';
  if (size < 1024) return `${size} B`;
  if (size < 1024 * 1024) return `${(size / 1024).toFixed(1)} KB`;
  return `${(size / (1024 * 1024)).toFixed(1)} MB`;
}

/// Tree node data structure
interface TreeNode {
  name: string;
  path: string;
  type: 'folder' | 'file';
  ext?: string;
  size?: number;
  is_artifact?: boolean;
  /// For folders: children loaded?
  loaded: boolean;
  /// For folders: is expanded? (local cache, actual state in store)
  expanded: boolean;
  /// Children nodes
  children: TreeNode[];
  /// Loading state
  loading: boolean;
}

interface TaskBrowseTreeProps {
  taskId: string;
  selectedFilePath: string | null;
  onFileSelect: (path: string) => void;
  onArtifactChange?: () => void;
  /// 打开 Artifact Trace 抽屉
  onOpenTrace?: (path: string) => void;
  /// 刷新 key，变化时触发重新加载
  refreshKey?: number;
}

export function TaskBrowseTree({ taskId, selectedFilePath, onFileSelect, onArtifactChange, onOpenTrace, refreshKey }: TaskBrowseTreeProps) {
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

  // Reset root node when refreshKey changes (triggered by file_changed event)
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

  return (
    <div style={{
      height: '100%',
      overflow: 'auto',
      padding: 'var(--space-2) 0',
    }}>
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
            onOpenTrace={onOpenTrace}
            level={0}
            isLastChild={index === rootNode.children.length - 1}
            t={t}
          />
        ))
      )}
    </div>
  );
}

/// Load children for a node
async function loadNodeChildren(
  node: TreeNode,
  setNode: React.Dispatch<React.SetStateAction<TreeNode>>,
  taskId: string,
  isFolderExpanded: (path: string) => boolean
) {
  if (node.loaded || node.loading) return;

  setNode(prev => ({ ...prev, loading: true }));

  try {
    const result = await tasksBrowse(taskId, node.path || undefined);

    const children: TreeNode[] = [
      ...result.folders.map((f): TreeNode => ({
        name: f.name,
        path: f.path,
        type: 'folder' as const,
        ext: f.ext,
        loaded: false,
        expanded: isFolderExpanded(f.path),
        children: [],
        loading: false,
      })),
      ...result.files.map((f): TreeNode => ({
        name: f.name,
        path: f.path,
        type: 'file' as const,
        ext: f.ext,
        size: f.size,
        is_artifact: f.is_artifact,
        loaded: true,
        expanded: false,
        children: [],
        loading: false,
      })),
    ];

    // Sort: folders first, then files, alphabetically
    children.sort((a, b) => {
      if (a.type !== b.type) return a.type === 'folder' ? -1 : 1;
      return a.name.localeCompare(b.name);
    });

    setNode(prev => ({
      ...prev,
      children,
      loaded: true,
      loading: false,
    }));
  } catch (e) {
    console.error('Failed to load:', e);
    setNode(prev => ({ ...prev, loading: false }));
  }
}

/// Update a specific node in the tree
function updateNodeInTree(
  rootNode: TreeNode,
  targetPath: string,
  updater: (node: TreeNode) => TreeNode,
  setRootNode: React.Dispatch<React.SetStateAction<TreeNode>>
) {
  function updateRecursive(node: TreeNode): TreeNode {
    if (node.path === targetPath) {
      return updater(node);
    }
    return {
      ...node,
      children: node.children.map(updateRecursive),
    };
  }
  setRootNode(updateRecursive(rootNode));
}

/// Tree node view component
interface TreeNodeViewProps {
  node: TreeNode;
  taskId: string;
  selectedFilePath: string | null;
  onFileSelect: (path: string) => void;
  /// Update a node at the given path
  onUpdateNode: (targetPath: string, updater: (node: TreeNode) => TreeNode) => void;
  onArtifactChange?: () => void;
  onOpenTrace?: (path: string) => void;
  level: number;
  /// Is this the last child in its parent's children list? (for indent guide)
  isLastChild?: boolean;
  /// Translation function
  t: (key: string, options?: any) => string;
}

function TreeNodeView({ node, taskId, selectedFilePath, onFileSelect, onUpdateNode, onArtifactChange, onOpenTrace, level, isLastChild, t }: TreeNodeViewProps) {
  const [hovered, setHovered] = useState(false);
  const [showMenu, setShowMenu] = useState(false);
  const [menuPos, setMenuPos] = useState({ x: 0, y: 0 });

  const { setFolderExpanded, isFolderExpanded, isArtifact: checkIsArtifact } = useFolderStatusStore();
  const { openFile } = useEditorStore();

  const isFolder = node.type === 'folder';
  const isArtifact = node.is_artifact || checkIsArtifact(node.path);
  const isSelected = selectedFilePath === node.path;

  // Auto-load children when folder is expanded but not loaded (e.g., after refresh)
  useEffect(() => {
    if (isFolder && node.expanded && !node.loaded && !node.loading) {
      // Trigger load
      onUpdateNode(node.path, (n) => ({ ...n, loading: true }));
      tasksBrowse(taskId, node.path || undefined)
        .then((result) => {
          const children: TreeNode[] = [
            ...result.folders.map((f): TreeNode => ({
              name: f.name,
              path: f.path,
              type: 'folder' as const,
              loaded: false,
              expanded: isFolderExpanded(f.path),
              children: [],
              loading: false,
            })),
            ...result.files.map((f): TreeNode => ({
              name: f.name,
              path: f.path,
              type: 'file' as const,
              ext: f.ext,
              size: f.size,
              is_artifact: f.is_artifact,
              loaded: true,
              expanded: false,
              children: [],
              loading: false,
            })),
          ];
          children.sort((a, b) => {
            if (a.type !== b.type) return a.type === 'folder' ? -1 : 1;
            return a.name.localeCompare(b.name);
          });

          onUpdateNode(node.path, (n) => ({
            ...n,
            children,
            loaded: true,
            loading: false,
          }));
        })
        .catch((e) => {
          console.error('Failed to auto-load:', e);
          onUpdateNode(node.path, (n) => ({ ...n, loading: false }));
        });
    }
  }, [isFolder, node.expanded, node.loaded, node.loading, node.path, taskId, onUpdateNode, isFolderExpanded]);

  // Close menu when clicking outside or when another menu opens
  useEffect(() => {
    if (!showMenu) return;

    const handleClick = (e: MouseEvent) => {
      if (!(e.target as HTMLElement).closest('.context-menu')) {
        setShowMenu(false);
      }
    };

    // Listen for other menus opening
    const handleOtherMenuOpen = () => setShowMenu(false);
    window.addEventListener('context-menu-open', handleOtherMenuOpen);

    const timer = setTimeout(() => document.addEventListener('click', handleClick), 0);
    return () => {
      clearTimeout(timer);
      document.removeEventListener('click', handleClick);
      window.removeEventListener('context-menu-open', handleOtherMenuOpen);
    };
  }, [showMenu]);

  const handleClick = async () => {
    if (isFolder) {
      // Toggle expand/collapse
      if (!node.loaded) {
        // Load children first
        onUpdateNode(node.path, (n) => ({ ...n, loading: true }));
        try {
          const result = await tasksBrowse(taskId, node.path || undefined);
          const children: TreeNode[] = [
            ...result.folders.map((f): TreeNode => ({
              name: f.name,
              path: f.path,
              type: 'folder' as const,
              loaded: false,
              expanded: false,
              children: [],
              loading: false,
            })),
            ...result.files.map((f): TreeNode => ({
              name: f.name,
              path: f.path,
              type: 'file' as const,
              ext: f.ext,
              size: f.size,
              is_artifact: f.is_artifact,
              loaded: true,
              expanded: false,
              children: [],
              loading: false,
            })),
          ];
          children.sort((a, b) => {
            if (a.type !== b.type) return a.type === 'folder' ? -1 : 1;
            return a.name.localeCompare(b.name);
          });

          const newExpanded = true;
          setFolderExpanded(node.path, newExpanded);

          onUpdateNode(node.path, (n) => ({
            ...n,
            children,
            loaded: true,
            loading: false,
            expanded: newExpanded,
          }));
        } catch (e) {
          console.error('Failed to load:', e);
          onUpdateNode(node.path, (n) => ({ ...n, loading: false }));
        }
      } else {
        const newExpanded = !node.expanded;
        setFolderExpanded(node.path, newExpanded);
        onUpdateNode(node.path, (n) => ({ ...n, expanded: newExpanded }));
      }
    } else {
      // File click - check if editable first
      if (!isEditableFile(node.ext)) {
        message.warning(t('editor.binaryFileWarning', { name: node.name }));
        return;
      }
      onFileSelect(node.path);
    }
  };

  const handleContextMenu = (e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    // 关闭其他菜单
    window.dispatchEvent(new CustomEvent('context-menu-open'));
    setMenuPos({ x: e.clientX, y: e.clientY });
    setShowMenu(true);
  };

  const handleDelete = async () => {
    if (!taskId) return;
    const confirmed = window.confirm(t('editor.deleteConfirm', { name: node.name }));
    if (!confirmed) {
      setShowMenu(false);
      return;
    }
    try {
      await fileDelete(taskId, node.path);
      setShowMenu(false);
      // FileWatcher 会自动通过 file_changed 事件更新文件树，无需手动刷新
    } catch (e) {
      console.error('Failed to delete:', e);
      alert(t('editor.deleteFailed'));
    }
  };

  const handleMarkArtifact = async () => {
    if (!taskId) return;
    try {
      if (isArtifact) {
        await artifactsUnmark(taskId, node.path);
      } else {
        await artifactsMark(taskId, node.path);
      }
      setShowMenu(false);
      // Update local node state
      onUpdateNode(node.path, (n) => ({ ...n, is_artifact: !isArtifact }));
      // Notify parent to refresh artifact list
      onArtifactChange?.();
    } catch (e) {
      console.error('Failed to mark/unmark:', e);
      alert(isArtifact ? t('editor.unmarkArtifactFailed') : t('editor.markArtifactFailed'));
    }
  };

  // 获取操作的目标路径（文件夹直接操作，文件则在其父目录操作）
  const getTargetPath = () => {
    if (isFolder) {
      return node.path; // 文件夹路径
    } else {
      // 文件的父目录路径
      const parts = node.path.split('/');
      parts.pop();
      return parts.join('/');
    }
  };

  const handleNewFolder = async () => {
    if (!taskId) return;
    const folderName = prompt(t('editor.folderNamePrompt'));
    if (!folderName?.trim()) {
      setShowMenu(false);
      return;
    }
    const targetPath = getTargetPath();
    const newFolderPath = targetPath ? `${targetPath}/${folderName.trim()}` : folderName.trim();
    try {
      // 通过创建 .gitkeep 文件来创建文件夹
      await fileWrite(taskId, `${newFolderPath}/.gitkeep`, '');
      setShowMenu(false);
      message.success(t('editor.folderCreated'));
    } catch (e) {
      console.error('Failed to create folder:', e);
      alert(t('editor.createFolderFailed'));
    }
  };

  const handleNewFile = async () => {
    if (!taskId) return;
    const fileName = prompt(t('editor.fileNamePrompt'));
    if (!fileName?.trim()) {
      setShowMenu(false);
      return;
    }
    const targetPath = getTargetPath();
    const newFilePath = targetPath ? `${targetPath}/${fileName.trim()}` : fileName.trim();
    try {
      await fileWrite(taskId, newFilePath, '');
      setShowMenu(false);
      message.success(t('editor.fileCreated'));
      // 直接打开文件并设置初始内容为空字符串，避免自动加载
      openFile({
        name: fileName.trim(),
        path: newFilePath,
        isDirectory: false,
      }, ''); // 传递空字符串作为初始内容
      // 同时通知父组件更新 selectedFilePath
      onFileSelect(newFilePath);
    } catch (e) {
      console.error('Failed to create file:', e);
      alert(t('editor.createFileFailed'));
    }
  };

  const indent = level * 16;

  return (
    <div>
      {/* Node row */}
      <div
        onClick={handleClick}
        onMouseEnter={() => setHovered(true)}
        onMouseLeave={() => setHovered(false)}
        onContextMenu={handleContextMenu}
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: 'var(--space-1)',
          padding: '2px 4px',
          paddingLeft: 4 + indent,
          cursor: 'pointer',
          background: isSelected ? 'var(--system-blue-muted)' : hovered ? 'var(--fill-tertiary)' : 'transparent',
          borderRadius: 'var(--radius-sm)',
          transition: 'background 0.1s',
          whiteSpace: 'nowrap',
          userSelect: 'none',
          position: 'relative',
        }}
      >
        {/* Indent guides for parent levels */}
        {Array.from({ length: level }, (_, i) => (
          <div
            key={i}
            style={{
              position: 'absolute',
              left: 4 + i * 16 + 6, // center of the indent column
              top: 0,
              bottom: isLastChild && i === level - 1 ? '50%' : 0,
              width: 1,
              background: 'var(--separator)',
              pointerEvents: 'none',
            }}
          />
        ))}
        {/* Expand arrow for folders OR file icon (aligned with arrow) */}
        {isFolder ? (
          <span style={{
            display: 'inline-flex',
            transition: 'transform 0.15s',
            transform: node.expanded ? 'rotate(90deg)' : 'none',
            flexShrink: 0,
          }}>
            <ChevronRight size={14} style={{ color: 'var(--text-tertiary)' }} />
          </span>
        ) : (
          <FileIcon size={14} ext={node.ext} />
        )}

        {/* Icon (only for folders) */}
        {isFolder && (
          <FolderIcon size={14} />
        )}

        {/* Name */}
        <span style={{
          fontSize: 'var(--text-footnote)',
          color: 'var(--text-primary)',
          overflow: 'hidden',
          textOverflow: 'ellipsis',
          display: 'flex',
          alignItems: 'center',
          gap: 'var(--space-1)',
          minWidth: 0,
        }}>
          {!isFolder && isArtifact && (
            <Star size={10} filled style={{ color: 'var(--system-orange)', flexShrink: 0 }} />
          )}
          {node.name}
        </span>

        {/* Size for files (only show if > 0) */}
        {!isFolder && (node.size ?? 0) > 0 && (
          <span style={{
            fontSize: 'var(--text-caption2)',
            color: 'var(--text-tertiary)',
            flexShrink: 0,
            marginLeft: 'auto',
          }}>
            {formatSize(node.size)}
          </span>
        )}

        {/* Loading indicator */}
        {node.loading && (
          <Loader2 size={12} className="animate-spin" style={{ flexShrink: 0 }} />
        )}
      </div>

      {/* Children (rendered inline when expanded) */}
      {isFolder && node.expanded && (
        <div style={{ position: 'relative' }}>
          {/* Vertical line connecting folder to its children */}
          <div
            style={{
              position: 'absolute',
              left: 4 + level * 16 + 6, // center of the indent column
              top: 0,
              bottom: 0,
              width: 1,
              background: 'var(--separator)',
              pointerEvents: 'none',
            }}
          />
          {node.children.map((child, index) => (
            <TreeNodeView
              key={child.path}
              node={child}
              taskId={taskId}
              selectedFilePath={selectedFilePath}
              onFileSelect={onFileSelect}
              onUpdateNode={onUpdateNode}
              onArtifactChange={onArtifactChange}
              onOpenTrace={onOpenTrace}
              level={level + 1}
              isLastChild={index === node.children.length - 1}
              t={t}
            />
          ))}
        </div>
      )}

      {/* Context menu */}
      {showMenu && (
        <div
          className="context-menu"
          style={{
            position: 'fixed',
            left: menuPos.x,
            top: menuPos.y,
            zIndex: 1000,
            background: 'var(--bg)',
            border: '1px solid var(--separator)',
            borderRadius: 'var(--radius-sm)',
            boxShadow: '0 2px 8px rgba(0,0,0,0.15)',
            minWidth: 140,
            padding: 'var(--space-1)',
          }}
        >
          {!isFolder && (
            <button
              onClick={handleMarkArtifact}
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
                color: 'var(--system-orange)',
              }}
            >
              <Star size={14} filled={isArtifact} style={{ color: 'var(--system-orange)' }} />
              {isArtifact ? t('editor.unmarkArtifact') : t('editor.markAsArtifact')}
            </button>
          )}
          {/* 查看 Trace - 只在是 Artifact 文件时显示 */}
          {!isFolder && isArtifact && onOpenTrace && (
            <button
              onClick={() => {
                setShowMenu(false);
                onOpenTrace(node.path);
              }}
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
                color: 'var(--system-purple)',
              }}
            >
              <GitBranch size={14} style={{ color: 'var(--system-purple)' }} />
              {t('editor.viewTrace')}
            </button>
          )}
          {/* 新建文件夹 */}
          <button
            onClick={handleNewFolder}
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
          {/* 新建文件 */}
          <button
            onClick={handleNewFile}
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
          <button
            onClick={handleDelete}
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
              color: 'var(--system-red)',
            }}
          >
            <Trash2 size={14} />
            {t('editor.delete')}
          </button>
        </div>
      )}
    </div>
  );
}