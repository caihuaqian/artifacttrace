//! Tree node view component

import { useState, useEffect, useRef, useCallback } from 'react';
import { useDrag, useDrop } from 'react-dnd';
import { message, Modal, Input, Checkbox } from 'antd';
import { tasksBrowse, fileMove, addPersistentService } from '../../services/api';
import type { PersistentServiceConfig } from '../../services/api';
import { useFolderStatusStore } from '../../store/folderStatusStore';
import { FolderIcon, FileIcon, ChevronRight, Star, Loader2 } from '../Icons';
import type { TreeNodeViewProps, DragItem, TreeNode } from './types';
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
  sortMode,
}: TreeNodeViewProps) {
  const [hovered, setHovered] = useState(false);
  const [showMenu, setShowMenu] = useState(false);
  const [menuPos, setMenuPos] = useState({ x: 0, y: 0 });
  const ref = useRef<HTMLDivElement>(null);

  // 添加常驻服务 Modal 状态
  const [showAddServiceModal, setShowAddServiceModal] = useState(false);
  const [serviceNode, setServiceNode] = useState<TreeNode | null>(null);
  const [serviceName, setServiceName] = useState('');
  const [serviceArgs, setServiceArgs] = useState('');
  const [serviceWorkdir, setServiceWorkdir] = useState('');
  const [serviceAutoStart, setServiceAutoStart] = useState(false);

  const { setFolderExpanded, isFolderExpanded, isArtifact: checkIsArtifact } = useFolderStatusStore();

  const isFolder = node.type === 'folder';
  const isArtifact = node.is_artifact || checkIsArtifact(node.path);
  const isSelected = selectedFilePath === node.path;

  //! Drag source - all nodes can be dragged (with 500ms hold delay to prevent accidental drags)
  const [{ isDragging }, drag] = useDrag<DragItem, unknown, { isDragging: boolean }>(() => ({
    type: DRAG_TYPE,
    item: { type: DRAG_TYPE, node, taskId },
    collect: (monitor) => ({
      isDragging: monitor.isDragging(),
    }),
  }), [node, taskId]);

  // Delayed drag: only connect drag connector after holding mousedown for 500ms
  const dragHoldTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const [isDragReady, setIsDragReady] = useState(false);
  const dragContainerRef = useRef<HTMLDivElement | null>(null);

  const handleDragMouseDown = useCallback((e: React.MouseEvent) => {
    // Only react to primary button
    if (e.button !== 0) return;
    setIsDragReady(false);
    dragHoldTimer.current = setTimeout(() => {
      setIsDragReady(true);
      // Connect drag to the container ref
      if (dragContainerRef.current) {
        drag(dragContainerRef.current);
      }
    }, 500);
  }, [drag]);

  const handleDragMouseUp = useCallback(() => {
    if (dragHoldTimer.current) {
      clearTimeout(dragHoldTimer.current);
      dragHoldTimer.current = null;
    }
  }, []);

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
  // Drop target uses the main ref (always connected)
  // Drag uses dragContainerRef (connected after 500ms hold via handleDragMouseDown)
  if (isFolder) {
    drop(ref);
  }

  // Auto-load children when folder is expanded but not loaded
  useEffect(() => {
    if (isFolder && node.expanded && !node.loaded && !node.loading) {
      onUpdateNode(node.path, (n) => ({ ...n, loading: true }));
      tasksBrowse(taskId, node.path || undefined)
        .then((result) => {
          const children = buildChildrenFromResult(result, isFolderExpanded, sortMode);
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
          const children = buildChildrenFromResult(result, () => false, sortMode);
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

  // 处理添加到常驻服务的回调
  const handleAddToPersistentService = (clickedNode: TreeNode) => {
    // 初始化表单默认值
    const defaultName = clickedNode.name.replace(/\.(sh|bat)$/, '');
    setServiceName(defaultName);
    setServiceArgs('');
    // 默认工作目录为脚本所在目录（相对于 task 目录）
    const pathParts = clickedNode.path.split('/');
    pathParts.pop();
    // 显示给用户的是相对于 task 目录的路径（UI 层）
    setServiceWorkdir(pathParts.join('/') || '.');

    setServiceNode(clickedNode);
    setShowAddServiceModal(true);
  };

  // 提交添加常驻服务
  const handleAddServiceSubmit = async () => {
    if (!serviceName.trim()) {
      message.error('请输入服务名称');
      return;
    }

    if (!serviceNode) return;

    // 新设计：
    // - type: 'daemon' (统一使用 daemon 类型)
    // - taskId: 关联的任务 ID
    // - workdir: 相对于 workspace 的路径 (tasks/{taskId}/xxx)
    // - path: 相对于 workdir 的路径 (脚本名)

    const taskRelativePath = serviceNode.path; // 相对于 task 目录 (如 dea.sh)
    const userWorkdir = serviceWorkdir.trim() || '.'; // 相对于 task 目录

    // workdir: 相对于 workspace (tasks/{taskId}/{userWorkdir})
    const workspaceRelativeWorkdir = `tasks/${taskId}/${userWorkdir}`;

    const serviceConfig: PersistentServiceConfig = {
      name: serviceName.trim(),
      type: 'daemon', // 统一使用 daemon 类型
      taskId: taskId, // 关联的任务 ID
      workdir: workspaceRelativeWorkdir, // 相对于 workspace
      path: taskRelativePath, // 相对于 workdir (脚本名)
      command: taskRelativePath, // daemon 类型用 command 字段
      args: serviceArgs.trim() ? serviceArgs.trim().split(/\s+/) : [],
      autoStart: serviceAutoStart,
      description: `Daemon service for ${serviceNode.name}`,
    };

    console.log('Adding persistent service:', serviceConfig);

    try {
      const result = await addPersistentService(serviceConfig);
      if (result.success) {
        message.success(`已添加常驻服务: ${result.name}`);
        setShowAddServiceModal(false);
        setServiceNode(null);
      } else {
        message.error(result.error || '添加失败');
      }
    } catch (e) {
      console.error('Failed to add persistent service:', e);
      message.error('添加常驻服务失败');
    }
  };

  const indent = level * 16;

  return (
    <div>
      {/* Node row */}
      <div
        ref={(el) => {
          ref.current = el;
          dragContainerRef.current = el;
        }}
        data-node
        onClick={handleClick}
        onMouseDown={handleDragMouseDown}
        onMouseUp={handleDragMouseUp}
        onMouseEnter={() => setHovered(true)}
        onMouseLeave={() => { setHovered(false); handleDragMouseUp(); }}
        onContextMenu={handleContextMenu}
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: 'var(--space-1)',
          padding: '2px 4px',
          paddingLeft: 4 + indent,
          cursor: isDragReady ? 'grab' : 'pointer',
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
              sortMode={sortMode}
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
          onAddToPersistentService={handleAddToPersistentService}
        />
      )}

      {/* 添加常驻服务对话框 */}
      <Modal
        title="添加常驻服务"
        open={showAddServiceModal}
        onOk={handleAddServiceSubmit}
        onCancel={() => {
          setShowAddServiceModal(false);
          setServiceNode(null);
        }}
        okText="添加"
        cancelText="取消"
      >
        <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
          <div>
            <label style={{ display: 'block', marginBottom: 4, fontWeight: 500 }}>服务名称</label>
            <Input
              value={serviceName}
              onChange={(e) => setServiceName(e.target.value)}
              placeholder="例如: sync_data"
            />
          </div>
          <div>
            <label style={{ display: 'block', marginBottom: 4, fontWeight: 500 }}>启动参数</label>
            <Input
              value={serviceArgs}
              onChange={(e) => setServiceArgs(e.target.value)}
              placeholder="例如: --interval 60"
            />
          </div>
          <div>
            <label style={{ display: 'block', marginBottom: 4, fontWeight: 500 }}>工作目录</label>
            <Input
              value={serviceWorkdir}
              onChange={(e) => setServiceWorkdir(e.target.value)}
              placeholder="相对于任务目录，例如: . 或 scripts"
            />
            <div style={{ color: 'var(--text-secondary)', fontSize: 'var(--text-footnote)', marginTop: 4 }}>
              最终路径: tasks/{taskId}/{serviceWorkdir || '.'}
            </div>
          </div>
          {serviceNode && (
            <div style={{ color: 'var(--text-secondary)', fontSize: 'var(--text-footnote)' }}>
              脚本路径: {serviceNode.path}
            </div>
          )}
          <Checkbox
            checked={serviceAutoStart}
            onChange={(e) => setServiceAutoStart(e.target.checked)}
          >
            随系统启动（autoStart）
          </Checkbox>
        </div>
      </Modal>
    </div>
  );
}