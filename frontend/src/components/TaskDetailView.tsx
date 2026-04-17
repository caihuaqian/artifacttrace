//! Task detail view component - 右侧详情面板
//!
//! 显示内容：
//! - 多 Tab 文件编辑器：MultiTabEditor 组件
//!
//! 注意：RunProcessViewer 已移到右侧面板的抽屉中

import { useEffect } from 'react';
import { useEditorStore } from '../store/editorStore';

interface TaskDetailViewProps {
  /// Selected task ID
  taskId: string;
  /// Selected file path (from file tree) - now triggers tab open
  selectedFilePath: string | null;
  /// Callback when expand button is clicked
  onExpand?: () => void;
  /// Refresh key to trigger file re-read
  fileRefreshKey?: number;
  /// Callback when file is saved
  onFileSaved?: () => void;
  /// Callback when selection changes in editor
  onSelectionChange?: (selection: { text: string; startLine: number; endLine: number; byteOffset: number; byteCount: number } | null) => void;
  /// 是否是 Artifact 文件
  isArtifact?: boolean;
  /// 打开 Artifact Trace 抽屉（仅用于工具栏按钮）
  onOpenTrace?: (path: string) => void;
  /// Callback when tab is closed (sync selectedFilePath)
  onTabClose?: (closedFilePath: string, newActiveFilePath: string | null) => void;
}

export function TaskDetailView({ taskId, selectedFilePath, onExpand, fileRefreshKey, onFileSaved, onSelectionChange, isArtifact, onOpenTrace, onTabClose }: TaskDetailViewProps) {
  // Editor store
  const { openFile, getActiveTab } = useEditorStore();

  //! Open file in editor when selectedFilePath changes
  useEffect(() => {
    if (selectedFilePath) {
      // Extract file name from path
      const fileName = selectedFilePath.split('/').pop() || selectedFilePath;

      // Open file in editor store
      openFile({
        name: fileName,
        path: selectedFilePath,
        isDirectory: false,
      });
    }
  }, [selectedFilePath, openFile]);

  //! Handle file refresh (triggered by external changes)
  useEffect(() => {
    if (fileRefreshKey && fileRefreshKey > 0) {
      // Reload content for active tab
      getActiveTab();
    }
  }, [fileRefreshKey, getActiveTab]);

  //! Handle tab close - sync selectedFilePath with parent
  const handleTabClose = (closedFilePath: string, newActiveFilePath: string | null) => {
    onTabClose?.(closedFilePath, newActiveFilePath);
  };

  // Always show multi-tab editor
  return (
    <MultiTabEditor
      taskId={taskId}
      onFileSaved={onFileSaved}
      onSelectionChange={onSelectionChange}
      onExpand={onExpand}
      isArtifact={isArtifact}
      onOpenTrace={onOpenTrace}
      onTabClose={handleTabClose}
    />
  );
}

//! Multi-Tab Editor Component (imported from editor module)
import { MultiTabEditor } from './editor';