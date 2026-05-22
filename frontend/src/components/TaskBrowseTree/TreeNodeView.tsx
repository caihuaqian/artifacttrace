//! Tree node view component

import { useState, useEffect, useRef } from 'react';
import { useDrag, useDrop } from 'react-dnd';
import { message } from 'antd';
import { tasksBrowse, fileMove } from '../../services/api';
import { useFolderStatusStore } from '../../store/folderStatusStore';
import { FolderIcon, FileIcon, ChevronRight, Star, Loader2 } from '../Icons';
import type { TreeNodeViewProps, DragItem } from './types';
import { DRAG_TYPE } from './types';
import { isViewableFile, formatSize } from './utils';
import { buildChildrenFromResult } from './nodeLoading';
import { TreeNodeContextMenu } from './ContextMenu';

export function TreeNodeView({
  node,
  taskId,
  selectedFilePath,
  onFileSelect,
  onUpdateNode,
  onArtifactChange,
  level,
  isLastChild,
  t,
}: TreeNodeViewProps) {
  const [hovered, setHovered] = useState(false);
  const [showMenu, setShowMenu] = useState(false);
  const [menuPos, setMenuPos] = useState({ x: 0, y: 0 });
  const ref = useRef<HTMLDivElement>(null);

  const { setFolderExpanded, isFolderExpanded, isArtifact: checkIsArtifact } = useFolderStatusStore();

  const isFolder = node.type === 'folder';
  const isArtifact = node.is_artifact || checkIsArtifact(node.path);
  const isSelected = selectedFilePath === node.path;

  //! Drag source - all nodes can be dragged
  const [{ isDragging }, drag] = useDrag<DragItem, unknown, { isDragging: boolean }>(() => ({
    type: DRAG_TYPE,
    item: { type: DRAG_TYPE, node, taskId },
    collect: (monitor) => ({
      isDragging: monitor.isDragging(),
    }),
  }), [node, taskId]);

  //! Drop target - only folders can receive drops
  const [{ isOver, canDrop }, drop] = useDrop<DragItem, unknown, { isOver: boolean; canDrop: boolean }>(() => ({
    accept: DRAG_TYPE,
    canDrop: (item) => {
      // Cannot drop on itself
      if (item.node.path === node.path) return false;
      // Cannot drop a folder into its own subtree
      if (item.node.type === 'folder' && node.path.startsWith(item.node.path + '/')) return false;
      // Only folders can receive drops
      return isFolder;
    },
    drop: async (item) => {
      if (!taskId) return;
      // Calculate destination path
      const destPath = node.path ? `${node.path}/${item.node.name}` : item.node.name;
      try {
        await fileMove(taskId, item.node.path, destPath);
        message.success(t('editor.moveSuccess'));
      } catch (e) {
        console.error('Failed to move:', e);
        message.error(t('editor.moveFailed'));
      }
    },
    collect: (monitor) => ({
      isOver: monitor.isOver(),
      canDrop: monitor.canDrop(),
    }),
  }), [node, isFolder, taskId, t]);

  //! Connect drag and drop refs
  if (isFolder) {
    drop(drag(ref));
  } else {
    drag(ref);
  }

  // Auto-load children when folder is expanded but not loaded
  useEffect(() => {
    if (isFolder && node.expanded && !node.loaded && !node.loading) {
      onUpdateNode(node.path, (n) => ({ ...n, loading: true }));
      tasksBrowse(taskId, node.path || undefined)
        .then((result) => {
          const children = buildChildrenFromResult(result, isFolderExpanded);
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

  // Close menu when clicking outside
  useEffect(() => {
    if (!showMenu) return;

    const handleClick = (e: MouseEvent) => {
      if (!(e.target as HTMLElement).closest('.context-menu')) {
        setShowMenu(false);
      }
    };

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
      if (!node.loaded) {
        onUpdateNode(node.path, (n) => ({ ...n, loading: true }));
        try {
          const result = await tasksBrowse(taskId, node.path || undefined);
          const children = buildChildrenFromResult(result, () => false);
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
      if (!isViewableFile(node.ext)) {
        message.warning(t('editor.binaryFileWarning', { name: node.name }));
        return;
      }
      console.log('[TreeNodeView] File clicked:', node.name, 'ext:', node.ext, 'calling onFileSelect');
      onFileSelect(node.path);
    }
  };

  const handleContextMenu = (e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    window.dispatchEvent(new CustomEvent('context-menu-open'));
    setMenuPos({ x: e.clientX, y: e.clientY });
    setShowMenu(true);
  };

  const indent = level * 16;

  return (
    <div>
      {/* Node row */}
      <div
        ref={ref}
        data-node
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
          background: isOver && canDrop
            ? 'rgba(0, 122, 255, 0.15)'
            : isSelected
              ? 'var(--system-blue-muted)'
              : hovered
                ? 'var(--fill-tertiary)'
                : 'transparent',
          borderRadius: 'var(--radius-sm)',
          transition: 'background 0.1s',
          whiteSpace: 'nowrap',
          userSelect: 'none',
          position: 'relative',
          opacity: isDragging ? 0.5 : 1,
          border: isOver && canDrop ? '2px dashed var(--system-blue)' : 'none',
        }}
      >
        {/* Indent guides */}
        {Array.from({ length: level }, (_, i) => (
          <div
            key={i}
            style={{
              position: 'absolute',
              left: 4 + i * 16 + 6,
              top: 0,
              bottom: isLastChild && i === level - 1 ? '50%' : 0,
              width: 1,
              background: 'var(--separator)',
              pointerEvents: 'none',
            }}
          />
        ))}
        {/* Expand arrow / File icon */}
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

        {/* Folder icon */}
        {isFolder && <FolderIcon size={14} />}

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

        {/* Size */}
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
        {node.loading && <Loader2 size={12} className="animate-spin" style={{ flexShrink: 0 }} />}
      </div>

      {/* Children */}
      {isFolder && node.expanded && (
        <div style={{ position: 'relative' }}>
          <div
            style={{
              position: 'absolute',
              left: 4 + level * 16 + 6,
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
              level={level + 1}
              isLastChild={index === node.children.length - 1}
              t={t}
            />
          ))}
        </div>
      )}

      {/* Context menu */}
      {showMenu && (
        <TreeNodeContextMenu
          node={node}
          taskId={taskId}
          menuPos={menuPos}
          onClose={() => setShowMenu(false)}
          onUpdateNode={onUpdateNode}
          onArtifactChange={onArtifactChange}
          isArtifact={isArtifact}
          t={t}
        />
      )}
    </div>
  );
}