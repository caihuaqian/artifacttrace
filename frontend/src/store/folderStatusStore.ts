//! 文件浏览器状态管理
//!
//! 维护当前打开的任务、展开的文件夹、选中的文件等状态
//! 与 URL hash 同步，支持刷新后恢复

import { create } from 'zustand';

interface FileBrowserState {
  /// 当前选中的 Task ID
  selectedTaskId: string | null;
  /// 当前选中的文件路径
  selectedFilePath: string | null;
  /// 展开的文件夹路径集合
  expandedFolders: Set<string>;
  /// Artifact 文件路径集合
  artifactPaths: Set<string>;

  // Actions
  setSelectedTaskId: (taskId: string | null) => void;
  setSelectedFilePath: (filePath: string | null) => void;
  toggleFolder: (folderPath: string) => void;
  setFolderExpanded: (folderPath: string, expanded: boolean) => void;
  setArtifactPaths: (paths: string[]) => void;
  isArtifact: (path: string) => boolean;
  isFolderExpanded: (folderPath: string) => boolean;

  /// 从 URL hash 恢复状态
  restoreFromHash: () => { taskId: string | null; file: string | null };
  /// 更新 URL hash
  updateHash: () => void;
  /// 重置状态
  reset: () => void;
}

export const useFolderStatusStore = create<FileBrowserState>((set, get) => ({
  selectedTaskId: null,
  selectedFilePath: null,
  expandedFolders: new Set<string>(),
  artifactPaths: new Set<string>(),

  setSelectedTaskId: (taskId) => set({ selectedTaskId: taskId }),
  setSelectedFilePath: (filePath) => set({ selectedFilePath: filePath }),

  toggleFolder: (folderPath) => {
    const { expandedFolders } = get();
    const newSet = new Set(expandedFolders);
    if (newSet.has(folderPath)) {
      newSet.delete(folderPath);
    } else {
      newSet.add(folderPath);
    }
    set({ expandedFolders: newSet });
  },

  setFolderExpanded: (folderPath, expanded) => {
    const { expandedFolders } = get();
    const newSet = new Set(expandedFolders);
    if (expanded) {
      newSet.add(folderPath);
    } else {
      newSet.delete(folderPath);
    }
    set({ expandedFolders: newSet });
  },

  setArtifactPaths: (paths) => set({ artifactPaths: new Set(paths) }),

  isArtifact: (path) => get().artifactPaths.has(path),

  isFolderExpanded: (folderPath) => get().expandedFolders.has(folderPath),

  restoreFromHash: () => {
    const hash = window.location.hash.slice(1); // Remove #
    if (!hash) return { taskId: null, file: null };

    const [taskIdPart, queryPart] = hash.split('?');
    const taskId = taskIdPart || null;

    let file: string | null = null;
    if (queryPart) {
      const params = new URLSearchParams(queryPart);
      file = params.get('file');
    }

    // 恢复状态
    if (taskId) {
      set({ selectedTaskId: taskId });
    }
    if (file) {
      set({ selectedFilePath: file });
      // 展开文件所在的文件夹
      const dirPath = file.substring(0, file.lastIndexOf('/'));
      if (dirPath) {
        const { expandedFolders } = get();
        const newSet = new Set(expandedFolders);
        // 展开所有父目录
        const parts = dirPath.split('/');
        let currentPath = '';
        for (const part of parts) {
          currentPath = currentPath ? `${currentPath}/${part}` : part;
          newSet.add(currentPath);
        }
        set({ expandedFolders: newSet });
      }
    }

    return { taskId, file };
  },

  updateHash: () => {
    const { selectedTaskId, selectedFilePath } = get();
    const parts: string[] = [];
    if (selectedTaskId) {
      parts.push(selectedTaskId);
      if (selectedFilePath) {
        parts.push('?file=' + encodeURIComponent(selectedFilePath));
      }
    }
    const newHash = parts.join('');
    // 只有当 hash 变化时才更新，避免循环
    if (window.location.hash !== '#' + newHash) {
      window.location.hash = newHash;
    }
  },

  reset: () => set({
    selectedTaskId: null,
    selectedFilePath: null,
    expandedFolders: new Set<string>(),
    artifactPaths: new Set<string>(),
  }),
}));