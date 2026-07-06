//! Context menu component for tree nodes

import { useEffect, useRef, useState } from 'react';
import { useEditorStore } from '../../store/editorStore';
import { useInjectionPlanStore } from '../../store/injectionPlanStore';
import { fileDelete, fileWrite, artifactsMark, artifactsUnmark, fileRead, fileMove, fileCopyToClipboard, filePasteFromClipboard, fileOpenInFileManager } from '../../services/api';
import { FolderIcon, FileIcon, Trash2, Star, Copy, Plus, ArrowRightLeft, Edit3, Terminal, ExternalLink } from '../Icons';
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
  onAddToPersistentService?: (node: TreeNode) => void;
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
  onAddToPersistentService,
}: ContextMenuProps) {
  const { openFile, openFileDiffTab, getActiveTab, contents } = useEditorStore();
  const injectionPlan = useInjectionPlanStore((state) => state.plan);
  const addManualFile = useInjectionPlanStore((state) => state.addManualFile);
  const isFolder = node.type === 'folder';

  // 检测是否为 shell 脚本
  const isShellScript = !isFolder && (node.name.endsWith('.sh') || node.name.endsWith('.bat'));

  //! Get current active tab (file A)
  const activeTab = getActiveTab();
  const canCompareWithCurrent = !isFolder && activeTab && activeTab.filePath && activeTab.filePath !== node.path;

  // Menu ref for smart positioning
  const menuRef = useRef<HTMLDivElement>(null);
  const [adjustedTop, setAdjustedTop] = useState(menuPos.y);

  // Smart positioning: adjust if menu would overflow bottom
  useEffect(() => {
    if (menuRef.current) {
      const menuHeight = menuRef.current.offsetHeight;
      const viewportHeight = window.innerHeight;
      const bottomOverflow = menuPos.y + menuHeight - viewportHeight;
      if (bottomOverflow > 0) {
        // Move menu up to fit within viewport (with 10px margin)
        setAdjustedTop(Math.max(10, menuPos.y - bottomOverflow - 10));
      } else {
        setAdjustedTop(menuPos.y);
      }
    }
  }, [menuPos]);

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

  // 重命名（同目录下的移动）
  const handleRename = async () => {
    const newName = prompt(t('editor.newNamePrompt'), node.name);
    if (!newName?.trim() || newName.trim() === node.name) {
      onClose();
      return;
    }
    const parts = node.path.split('/');
    parts.pop();
    const newPath = parts.length > 0 ? `${parts.join('/')}/${newName.trim()}` : newName.trim();
    try {
      await fileMove(taskId, node.path, newPath);
      message.success(t('editor.renameSuccess'));
      onClose();
    } catch (e) {
      console.error('Failed to rename:', e);
      alert(t('editor.renameFailed'));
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

  // 复制文件本体（文件引用）到系统剪贴板，可在 Finder/微信等本地应用粘贴出文件
  const handleCopyFile = async () => {
    if (!taskId || isFolder) {
      onClose();
      return;
    }
    try {
      const result = await fileCopyToClipboard(taskId, node.path);
      if (result.fallback === 'text_path') {
        message.info(t('editor.copied'));
      } else {
        message.success(t('editor.copied'));
      }
    } catch (e) {
      console.error('Failed to copy file to clipboard:', e);
      message.error(e instanceof Error ? e.message : 'Failed to copy file');
    }
    onClose();
  };

  // 从系统剪贴板粘贴文件/图片到当前目录（仅目录显示）
  const handlePasteFile = async () => {
    if (!taskId || !isFolder) {
      onClose();
      return;
    }
    try {
      const result = await filePasteFromClipboard(taskId, node.path);
      if (result.kind === 'files') {
        const count = result.pasted?.length || 0;
        message.success(t('editor.pastedFiles', { count }));
      } else if (result.kind === 'image') {
        message.success(t('editor.pastedImage'));
      } else {
        message.info(t('editor.clipboardEmpty'));
      }
      // 文件落地后由 file_watcher 推送刷新，无需手动刷新树
    } catch (e) {
      console.error('Failed to paste from clipboard:', e);
      message.error(e instanceof Error ? e.message : 'Failed to paste');
    }
    onClose();
  };

  // 在系统文件管理器中打开（Reveal in Finder / Explorer / xdg-open）
  const handleOpenInFolder = async () => {
    if (!taskId) {
      onClose();
      return;
    }
    try {
      await fileOpenInFileManager(taskId, node.path);
      // 后端会拉起系统文件管理器，前端无需后续动作
    } catch (e) {
      console.error('Failed to open in file manager:', e);
      message.error(e instanceof Error ? e.message : 'Failed to open in file manager');
    }
    onClose();
  };

  //! Handle compare with current file
  const handleCompareWithCurrent = async () => {
    if (!taskId || !activeTab || !activeTab.filePath) return;

    try {
      //! Get content of current file (file A)
      const currentContent = contents[activeTab.fileId] || await fileRead(taskId, activeTab.filePath);

      //! Get content of clicked file (file B)
      const clickedContent = await fileRead(taskId, node.path);

      //! Open diff tab
      openFileDiffTab(
        activeTab.filePath,
        activeTab.fileName,
        node.path,
        node.name,
        activeTab.fileType,
        currentContent,
        clickedContent
      );

      onClose();
    } catch (e) {
      console.error('Failed to compare files:', e);
      message.error('读取文件失败');
    }
  };

  //! Handle add script to persistent services
  const handleAddToPersistentService = () => {
    // 关闭 ContextMenu
    onClose();
    // 调用父组件的回调来打开 Modal
    if (onAddToPersistentService) {
      onAddToPersistentService(node);
    }
  };

  return (
    <div
      ref={menuRef}
      className="context-menu"
      style={{
        position: 'fixed',
        left: menuPos.x,
        top: adjustedTop,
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
      {/* 复制文件本体（文件引用，可粘贴进 Finder/微信）- 仅文件 */}
      {!isFolder && (
        <button
          onClick={handleCopyFile}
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
          {t('editor.copyFile')}
        </button>
      )}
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
      {/* 与当前文件对比 */}
      {canCompareWithCurrent && (
        <button
          onClick={handleCompareWithCurrent}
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
          <ArrowRightLeft size={14} />
          {t('editor.compareWithCurrent') || '与当前文件对比'}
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
      {/* 设置为常驻服务 - 仅 shell 脚本 */}
      {isShellScript && (
        <button
          onClick={handleAddToPersistentService}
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
          <Terminal size={14} />
          {t('editor.setAsPersistentService') || '设置为常驻服务'}
        </button>
      )}
      {/* 粘贴文件 - 仅目录 */}
      {isFolder && (
        <button
          onClick={handlePasteFile}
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
      )}
      {/* 在系统文件管理器中打开（文件和目录都可用） */}
      <button
        onClick={handleOpenInFolder}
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
        <ExternalLink size={14} />
        {t('editor.openInFolder')}
      </button>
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
      {/* 重命名 */}
      <button
        onClick={handleRename}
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
        <Edit3 size={14} />
        {t('editor.rename')}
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