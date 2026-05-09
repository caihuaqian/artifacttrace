//! Context menu component for tree nodes

import { useEditorStore } from '../../store/editorStore';
import { useInjectionPlanStore } from '../../store/injectionPlanStore';
import { fileDelete, fileWrite, artifactsMark, artifactsUnmark } from '../../services/api';
import { FolderIcon, FileIcon, Trash2, Star, Copy, Plus } from '../Icons';
import type { TreeNode } from './types';
import { message } from 'antd';

interface ContextMenuProps {
  node: TreeNode;
  taskId: string;
  menuPos: { x: number; y: number };
  onClose: () => void;
  onUpdateNode: (targetPath: string, updater: (node: TreeNode) => TreeNode) => void;
  onArtifactChange?: () => void;
  isArtifact: boolean;
  t: (key: string, options?: any) => string;
}

export function TreeNodeContextMenu({
  node,
  taskId,
  menuPos,
  onClose,
  onUpdateNode,
  onArtifactChange,
  isArtifact,
  t,
}: ContextMenuProps) {
  const { openFile } = useEditorStore();
  const injectionPlan = useInjectionPlanStore((state) => state.plan);
  const addManualFile = useInjectionPlanStore((state) => state.addManualFile);
  const isFolder = node.type === 'folder';

  const handleDelete = async () => {
    if (!taskId) return;
    const confirmed = window.confirm(t('editor.deleteConfirm', { name: node.name }));
    if (!confirmed) {
      onClose();
      return;
    }
    try {
      await fileDelete(taskId, node.path);
      onClose();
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
      onClose();
      onUpdateNode(node.path, (n) => ({ ...n, is_artifact: !isArtifact }));
      onArtifactChange?.();
    } catch (e) {
      console.error('Failed to mark/unmark:', e);
      alert(isArtifact ? t('editor.unmarkArtifactFailed') : t('editor.markArtifactFailed'));
    }
  };

  // 获取操作的目标路径
  const getTargetPath = () => {
    if (isFolder) {
      return node.path;
    } else {
      const parts = node.path.split('/');
      parts.pop();
      return parts.join('/');
    }
  };

  const handleNewFolder = async () => {
    if (!taskId) return;
    const folderName = prompt(t('editor.folderNamePrompt'));
    if (!folderName?.trim()) {
      onClose();
      return;
    }
    const targetPath = getTargetPath();
    const newFolderPath = targetPath ? `${targetPath}/${folderName.trim()}` : folderName.trim();
    try {
      await fileWrite(taskId, `${newFolderPath}/.gitkeep`, '');
      onClose();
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
      onClose();
      return;
    }
    const targetPath = getTargetPath();
    const newFilePath = targetPath ? `${targetPath}/${fileName.trim()}` : fileName.trim();
    try {
      await fileWrite(taskId, newFilePath, '');
      onClose();
      message.success(t('editor.fileCreated'));
      openFile({
        name: fileName.trim(),
        path: newFilePath,
        isDirectory: false,
      }, '');
    } catch (e) {
      console.error('Failed to create file:', e);
      alert(t('editor.createFileFailed'));
    }
  };

  const handleCopyFileName = () => {
    navigator.clipboard.writeText(node.name);
    onClose();
    message.success(t('editor.copied'));
  };

  const handleCopyFilePath = () => {
    navigator.clipboard.writeText(node.path);
    onClose();
    message.success(t('editor.copied'));
  };

  return (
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
      {/* 复制文件名 */}
      <button
        onClick={handleCopyFileName}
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
        {t('editor.copyFileName')}
      </button>
      {/* 复制文件路径 */}
      <button
        onClick={handleCopyFilePath}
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
        {t('editor.copyFilePath')}
      </button>
      {/* 分隔线 */}
      <div style={{
        height: 1,
        background: 'var(--separator)',
        margin: 'var(--space-1) 0',
      }} />
      {/* 标记/取消 Artifact */}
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
      {/* 添加到注入上下文 - 仅文件且存在 injectionPlan */}
      {!isFolder && injectionPlan && (
        <button
          onClick={() => {
            // Add file to injection plan with estimated tokens
            // Use rough estimate: 1 token per 4 chars, default to 100 if unknown
            addManualFile(node.path, node.size ? Math.ceil(node.size / 4) : 100);
            message.success(t('editor.addedToInjectionContext', { name: node.name }));
            onClose();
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
            color: 'var(--system-blue)',
          }}
        >
          <Plus size={14} />
          {t('editor.addToInjectionContext')}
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
      {/* 分隔线 */}
      <div style={{
        height: 1,
        background: 'var(--separator)',
        margin: 'var(--space-1) 0',
      }} />
      {/* 删除 */}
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
  );
}