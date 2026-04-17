//! Editor Store
//!
//! Zustand store for multi-tab file editor state management
//! Each task has its own isolated state stored in localStorage
//! Integrates with TabAttentionStore for Layer 6 file selection

import { create } from 'zustand';
import { message } from 'antd';
import { useTabAttentionStore } from './tabAttentionStore';

//! Re-export types from editor module
export {
  FileType,
  type Tab,
  type DiffInfo,
  type VersionInfo,
  type VersionHistoryInfo,
  type SavedTab,
  type FileInfo,
} from './editor/types';

//! Re-export localStorage helpers
export {
  loadTabsFromStorage,
  saveTabsToStorage,
  updateScrollCacheEntry,
  getScrollCacheEntry,
  detectFileType,
} from './editor/localStorage';

//! Import for internal use
import { FileType } from './editor/types';
import type { Tab, SavedTab, FileInfo, FileType as FileTypeType } from './editor/types';
import { loadTabsFromStorage, saveTabsToStorage, detectFileType } from './editor/localStorage';

//! Clear tabs from localStorage for a specific task
function clearTabsFromStorage(taskId: string): void {
  try {
    const key = 'artifacttrace_editor_tabs_' + taskId;
    localStorage.removeItem(key);
  } catch (e) {
    console.error('Failed to clear tabs from localStorage:', e);
  }
}

//! Monaco language mapping
export function getMonacoLanguage(fileType: FileTypeType, fileName: string): string {
  const ext = fileName.split('.').pop()?.toLowerCase() || '';

  switch (fileType) {
    case FileType.Markdown:
      return 'markdown';
    case FileType.Yaml:
      return 'yaml';
    case FileType.Json:
      return 'json';
    case FileType.Code:
      const langMap: Record<string, string> = {
        'rs': 'rust',
        'ts': 'typescript',
        'tsx': 'typescript',
        'js': 'javascript',
        'jsx': 'javascript',
        'py': 'python',
        'go': 'go',
        'java': 'java',
        'c': 'c',
        'cpp': 'cpp',
        'h': 'c',
        'hpp': 'cpp',
      };
      return langMap[ext] || 'plaintext';
    default:
      return 'plaintext';
  }
}

//! Editor store state interface (combined state + actions)
interface EditorStoreState {
  currentTaskId: string | null;
  tabs: Tab[];
  activeTabId: string | null;
  contents: Record<string, string>;
  originals: Record<string, string>;
  isLoading: boolean;
}

//! Editor store actions interface
interface EditorStoreActions {
  //! Initialize/switch to a task
  initTask: (taskId: string) => void;
  //! Clear current task state
  clearTask: () => void;
  //! Open a file as new tab
  openFile: (file: FileInfo, initialContent?: string) => void;
  //! Open a historical version as new tab
  openVersion: (filePath: string, runId: string, versionMessage: string, timestampStr: string, content: string) => void;
  //! Open a diff comparison tab
  openDiffTab: (filePath: string, fileName: string, fileType: FileType, originalRunId: string, modifiedRunId: string, originalLabel: string, modifiedLabel: string, originalContent: string, modifiedContent: string) => void;
  //! Open a version history tab
  openVersionHistoryTab: (filePath: string, fileName: string, fileType: FileType) => void;
  //! Close a tab
  closeTab: (fileId: string) => void;
  //! Close all tabs for a file path except the specified one
  closeTabsByFilePath: (filePath: string, exceptFileId: string) => void;
  //! Convert a version tab to normal file tab
  convertVersionTabToNormal: (versionFileId: string) => void;
  //! Convert version history tab to normal file tab
  convertVersionHistoryTabToNormal: (fileId: string) => void;
  //! Swap diff tab
  swapDiffTab: (diffFileId: string) => void;
  //! Update version history tab content
  updateVersionHistoryTab: (fileId: string, originalRunId: string, modifiedRunId: string | null, originalContent: string, modifiedContent?: string) => void;
  //! Set active tab
  setActiveTab: (fileId: string) => void;
  //! Update content for a tab
  updateContent: (fileId: string, content: string) => void;
  //! Update scroll position for a tab
  updateScrollPosition: (fileId: string, firstVisibleLine: number) => void;
  //! Get scroll position for a tab
  getScrollPosition: (fileId: string) => number | undefined;
  //! Set loading state
  setLoading: (loading: boolean) => void;
  //! Load content from external source
  loadContent: (fileId: string, content: string) => void;
  //! Mark tab as saved
  markSaved: (fileId: string) => void;
  //! Mark tab as externally modified
  markExternallyModified: (fileId: string) => void;
  //! Clear external modification flag
  clearExternalModification: (fileId: string) => void;
  //! Reload tab content
  reloadTab: (fileId: string, content: string) => void;
  //! Close all tabs
  closeAllTabs: () => void;
  //! Close other tabs
  closeOtherTabs: (fileId: string) => void;
  //! Get active tab
  getActiveTab: () => Tab | null;
  //! Check if has unsaved tabs
  hasUnsavedTabs: () => boolean;
  //! Get unsaved tabs
  getUnsavedTabs: () => Tab[];
}

//! Editor store full interface
type EditorState = EditorStoreState & EditorStoreActions;

//! Create editor store
export const useEditorStore = create<EditorState>((set, get) => ({
  currentTaskId: null,
  tabs: [],
  activeTabId: null,
  contents: {},
  originals: {},
  isLoading: false,

  //! Initialize/switch to a task (load tabs from localStorage)
  initTask: (taskId: string) => {
    const { currentTaskId } = get();

    // If same task, do nothing
    if (currentTaskId === taskId) {
      return;
    }

    // Save current tabs before switching (if any)
    const { tabs } = get();
    if (currentTaskId && tabs.length > 0) {
      const savedTabs: SavedTab[] = tabs.map(t => ({
        fileId: t.fileId,
        fileName: t.fileName,
        filePath: t.filePath,
        fileType: t.fileType,
        scrollPosition: t.scrollPosition,
      }));
      saveTabsToStorage(currentTaskId, savedTabs);
    }

    // Load tabs for new task
    const savedTabs = loadTabsFromStorage(taskId);
    const newTabs: Tab[] = savedTabs.map((st, index) => ({
      ...st,
      isUnsaved: false,
      isActive: index === savedTabs.length - 1, // Last tab active
      isExternallyModified: false,
      loadedAt: 0, // Will be loaded on demand
    }));

    set({
      currentTaskId: taskId,
      tabs: newTabs,
      activeTabId: newTabs.length > 0 ? newTabs[newTabs.length - 1].fileId : null,
      contents: {},
      originals: {},
    });

    // Clear tab attention when switching tasks
    useTabAttentionStore.getState().clearAll();

    // Re-add saved tabs to tab attention (restore from localStorage)
    // Open tabs in reverse order so the last one (active) is added last
    for (let i = newTabs.length - 1; i >= 0; i--) {
      useTabAttentionStore.getState().openTab(newTabs[i].filePath);
    }
    // Activate the last tab (which should be the active one)
    if (newTabs.length > 0) {
      useTabAttentionStore.getState().activateTab(newTabs[newTabs.length - 1].filePath);
    }
  },

  //! Clear current task state
  clearTask: () => {
    const { currentTaskId, tabs } = get();

    // Save tabs before clearing
    if (currentTaskId && tabs.length > 0) {
      const savedTabs: SavedTab[] = tabs.map(t => ({
        fileId: t.fileId,
        fileName: t.fileName,
        filePath: t.filePath,
        fileType: t.fileType,
        scrollPosition: t.scrollPosition,
      }));
      saveTabsToStorage(currentTaskId, savedTabs);
    }

    set({
      currentTaskId: null,
      tabs: [],
      activeTabId: null,
      contents: {},
      originals: {},
    });
  },

  //! Helper: save current tabs to localStorage
  _saveTabs: () => {
    const { currentTaskId, tabs, activeTabId } = get();
    if (!currentTaskId) return;

    // Save only tab metadata, with active tab at the end
    const sortedTabs = [...tabs].sort((a, b) => {
      if (a.fileId === activeTabId) return 1;
      if (b.fileId === activeTabId) return -1;
      return 0;
    });

    const savedTabs: SavedTab[] = sortedTabs.map(t => ({
      fileId: t.fileId,
      fileName: t.fileName,
      filePath: t.filePath,
      fileType: t.fileType,
    }));
    saveTabsToStorage(currentTaskId, savedTabs);
  },

  //! Open a file as new tab
  openFile: (file: FileInfo, initialContent?: string) => {
    const { tabs, contents, currentTaskId } = get();

    // Skip directories
    if (file.isDirectory) {
      return;
    }

    const fileId = file.path;
    const fileType = detectFileType(file.name);

    // Check if tab already exists
    const existingTab = tabs.find(t => t.fileId === fileId);

    if (existingTab) {
      // Just activate existing tab
      set({
        activeTabId: fileId,
        tabs: tabs.map(t => ({
          ...t,
          isActive: t.fileId === fileId,
        })),
      });
      // Update tab attention (activate existing tab)
      useTabAttentionStore.getState().activateTab(file.path);
      // Save to localStorage
      if (currentTaskId) {
        const savedTabs: SavedTab[] = tabs.map(t => ({
          fileId: t.fileId,
          fileName: t.fileName,
          filePath: t.filePath,
          fileType: t.fileType,
        }));
        // Move active tab to end
        const activeIdx = savedTabs.findIndex(t => t.fileId === fileId);
        if (activeIdx >= 0) {
          const [active] = savedTabs.splice(activeIdx, 1);
          savedTabs.push(active);
        }
        saveTabsToStorage(currentTaskId, savedTabs);
      }
      return;
    }

    // Create new tab
    // If initialContent is provided, set loadedAt to now (skip loading)
    // Otherwise, set loadedAt to 0 (trigger loading in EditorArea)
    const hasInitialContent = initialContent !== undefined;
    const newTab: Tab = {
      fileId,
      fileName: file.name,
      filePath: file.path,
      fileType,
      isUnsaved: false,
      isActive: true,
      isExternallyModified: false,
      loadedAt: hasInitialContent ? Date.now() : 0,
    };

    const newTabs = [...tabs.map(t => ({ ...t, isActive: false })), newTab];
    // Update tab attention (open new tab)
    useTabAttentionStore.getState().openTab(file.path);

    // Set content if initialContent provided
    if (hasInitialContent) {
      set({
        tabs: newTabs,
        activeTabId: fileId,
        contents: { ...contents, [fileId]: initialContent },
        originals: { ...get().originals, [fileId]: initialContent },
      });
    } else {
      set({
        tabs: newTabs,
        activeTabId: fileId,
      });
    }

    // Save to localStorage
    if (currentTaskId) {
      const savedTabs: SavedTab[] = newTabs.map(t => ({
        fileId: t.fileId,
        fileName: t.fileName,
        filePath: t.filePath,
        fileType: t.fileType,
        scrollPosition: t.scrollPosition,
      }));
      saveTabsToStorage(currentTaskId, savedTabs);
    }
  },

  //! Open a historical version as new tab
  openVersion: (filePath: string, runId: string, versionMessage: string, timestampStr: string, content: string) => {
    const { tabs, contents, originals } = get();

    // Create unique fileId for version tab (different from regular file)
    const versionFileId = `${filePath}@${runId}`;
    const fileName = filePath.split('/').pop() || filePath;

    // Build display name: "filename (手动保存 2026-04-16 00:26:43)"
    const displayName = `${fileName} (${versionMessage} ${timestampStr})`;

    // Detect file type
    const fileType = detectFileType(fileName);

    // Check if version tab already exists
    const existingTab = tabs.find(t => t.fileId === versionFileId);
    if (existingTab) {
      // Just activate existing tab
      set({
        activeTabId: versionFileId,
        tabs: tabs.map(t => ({
          ...t,
          isActive: t.fileId === versionFileId,
        })),
        contents: { ...contents, [versionFileId]: content },
      });
      return;
    }

    // Create new version tab
    const newTab: Tab = {
      fileId: versionFileId,
      fileName: displayName,
      filePath: filePath,  // Keep original path for saving
      fileType,
      isUnsaved: false,
      isActive: true,
      isExternallyModified: false,
      loadedAt: Date.now(),
      versionRunId: runId,
      versionMessage,
      isVersionView: true,
    };

    const newTabs = [...tabs.map(t => ({ ...t, isActive: false })), newTab];

    set({
      tabs: newTabs,
      activeTabId: versionFileId,
      contents: { ...contents, [versionFileId]: content },
      originals: { ...originals, [versionFileId]: content },
    });
  },

  //! Open a diff comparison tab
  openDiffTab: (filePath: string, fileName: string, fileType: FileType, originalRunId: string, modifiedRunId: string, originalLabel: string, modifiedLabel: string, originalContent: string, modifiedContent: string) => {
    const { tabs, contents, originals } = get();

    // Create unique fileId for diff tab
    const diffFileId = `diff:${filePath}:${originalRunId}:${modifiedRunId}`;

    // Build display name: "filename (对比)"
    const displayName = `${fileName} (对比)`;

    // Check if diff tab already exists (same comparison)
    const existingTab = tabs.find(t => t.fileId === diffFileId);
    if (existingTab) {
      // Just activate existing tab
      set({
        activeTabId: diffFileId,
        tabs: tabs.map(t => ({
          ...t,
          isActive: t.fileId === diffFileId,
        })),
      });
      return;
    }

    // Create new diff tab
    const newTab: Tab = {
      fileId: diffFileId,
      fileName: displayName,
      filePath: filePath,
      fileType,
      isUnsaved: false,
      isActive: true,
      isExternallyModified: false,
      loadedAt: Date.now(),
      isDiffTab: true,
      diffInfo: {
        originalRunId,
        modifiedRunId,
        originalLabel,
        modifiedLabel,
      },
    };

    const newTabs = [...tabs.map(t => ({ ...t, isActive: false })), newTab];

    // Store both contents with special keys
    const newContents = {
      ...contents,
      [diffFileId + ':original']: originalContent,
      [diffFileId + ':modified']: modifiedContent,
    };

    set({
      tabs: newTabs,
      activeTabId: diffFileId,
      contents: newContents,
      originals: { ...originals, [diffFileId]: '' }, // Diff tabs don't need originals
    });
  },

  //! Open a version history tab (with version/diff select)
  openVersionHistoryTab: (filePath: string, fileName: string, fileType: FileType) => {
    const { tabs, contents, originals } = get();

    // Create unique fileId for version history tab
    const versionHistoryFileId = `version-history:${filePath}`;

    // Build display name: "filename (版本历史)"
    const displayName = `${fileName} (版本历史)`;

    // Check if version history tab already exists
    const existingTab = tabs.find(t => t.fileId === versionHistoryFileId);
    if (existingTab) {
      // Just activate existing tab
      set({
        activeTabId: versionHistoryFileId,
        tabs: tabs.map(t => ({
          ...t,
          isActive: t.fileId === versionHistoryFileId,
        })),
      });
      return;
    }

    // Create new version history tab (will load content later)
    const newTab: Tab = {
      fileId: versionHistoryFileId,
      fileName: displayName,
      filePath: filePath,
      fileType,
      isUnsaved: false,
      isActive: true,
      isExternallyModified: false,
      loadedAt: Date.now(),
      isVersionHistoryTab: true,
    };

    const newTabs = [...tabs.map(t => ({ ...t, isActive: false })), newTab];

    set({
      tabs: newTabs,
      activeTabId: versionHistoryFileId,
      contents: { ...contents },
      originals: { ...originals },
    });
  },

  //! Update version history tab content
  updateVersionHistoryTab: (fileId: string, originalRunId: string, modifiedRunId: string | null, originalContent: string, modifiedContent?: string) => {
    const { tabs, contents } = get();

    const newContents = { ...contents };
    newContents[fileId + ':original'] = originalContent;

    if (modifiedRunId && modifiedContent) {
      newContents[fileId + ':modified'] = modifiedContent;
    } else {
      // If no modified, clear modified content
      delete newContents[fileId + ':modified'];
    }

    // Update tab with version info
    const newTabs = tabs.map(t => {
      if (t.fileId === fileId && t.isVersionHistoryTab) {
        return {
          ...t,
          diffInfo: modifiedRunId ? {
            originalRunId,
            modifiedRunId,
            originalLabel: '',
            modifiedLabel: '',
          } : undefined,
        };
      }
      return t;
    });

    set({
      tabs: newTabs,
      contents: newContents,
    });
  },

  //! Close a tab
  closeTab: (fileId: string) => {
    const { tabs, activeTabId, contents, originals, currentTaskId } = get();
    const tabToClose = tabs.find(t => t.fileId === fileId);

    if (!tabToClose) {
      return;
    }

    // Check if tab is unsaved
    if (tabToClose.isUnsaved) {
      // Note: The UI component should handle the confirmation dialog
      // This is just the store action
      message.warning('文件有未保存的修改');
    }

    // Remove tab
    const newTabs = tabs.filter(t => t.fileId !== fileId);

    // Determine new active tab
    let newActiveTabId: string | null = null;
    if (activeTabId === fileId) {
      // If closing active tab, activate the previous tab or first tab
      const closedIndex = tabs.findIndex(t => t.fileId === fileId);
      if (newTabs.length > 0) {
        // Try to activate previous tab, or first if no previous
        newActiveTabId = newTabs[Math.max(0, closedIndex - 1)]?.fileId || null;
      }
    } else {
      newActiveTabId = activeTabId;
    }

    // Clean up content
    const newContents = { ...contents };
    delete newContents[fileId];
    const newOriginals = { ...originals };
    delete newOriginals[fileId];

    set({
      tabs: newTabs.map(t => ({
        ...t,
        isActive: t.fileId === newActiveTabId,
      })),
      activeTabId: newActiveTabId,
      contents: newContents,
      originals: newOriginals,
    });

    // Save to localStorage
    if (currentTaskId) {
      const savedTabs: SavedTab[] = newTabs.map(t => ({
        fileId: t.fileId,
        fileName: t.fileName,
        filePath: t.filePath,
        fileType: t.fileType,
        scrollPosition: t.scrollPosition,
      }));
      // Move active tab to end
      if (newActiveTabId) {
        const activeIdx = savedTabs.findIndex(t => t.fileId === newActiveTabId);
        if (activeIdx >= 0) {
          const [active] = savedTabs.splice(activeIdx, 1);
          savedTabs.push(active);
        }
      }
      saveTabsToStorage(currentTaskId, savedTabs);
    }

    // Update tab attention (close tab)
    useTabAttentionStore.getState().closeTab(tabToClose.filePath);
  },

  //! Close all tabs for a file path except the specified one
  closeTabsByFilePath: (filePath: string, exceptFileId: string) => {
    const { tabs, contents, originals, currentTaskId } = get();

    // Find all tabs with the same filePath except the specified one
    const tabsToClose = tabs.filter(t => t.filePath === filePath && t.fileId !== exceptFileId);

    if (tabsToClose.length === 0) return;

    // Remove those tabs
    const newTabs = tabs.filter(t => t.filePath !== filePath || t.fileId === exceptFileId);

    // Clean up contents
    const newContents = { ...contents };
    const newOriginals = { ...originals };
    tabsToClose.forEach(t => {
      delete newContents[t.fileId];
      delete newOriginals[t.fileId];
    });

    // Active tab should stay the same (the exceptFileId)
    set({
      tabs: newTabs.map(t => ({
        ...t,
        isActive: t.fileId === exceptFileId,
      })),
      activeTabId: exceptFileId,
      contents: newContents,
      originals: newOriginals,
    });

    // Save to localStorage
    if (currentTaskId) {
      const savedTabs: SavedTab[] = newTabs.map(t => ({
        fileId: t.fileId,
        fileName: t.fileName,
        filePath: t.filePath,
        fileType: t.fileType,
        scrollPosition: t.scrollPosition,
      }));
      saveTabsToStorage(currentTaskId, savedTabs);
    }
  },

  //! Convert a version tab to normal file tab (after saving)
  convertVersionTabToNormal: (versionFileId: string) => {
    const { tabs, contents, originals, currentTaskId } = get();

    const versionTab = tabs.find(t => t.fileId === versionFileId);
    if (!versionTab || !versionTab.isVersionView) return;

    const filePath = versionTab.filePath;
    const content = contents[versionFileId] || '';

    // Get normal file name (without version suffix)
    const fileName = filePath.split('/').pop() || filePath;
    const fileType = versionTab.fileType;

    // Create new normal tab
    const newTab: Tab = {
      fileId: filePath,  // Use normal fileId (filePath)
      fileName,
      filePath,
      fileType,
      isUnsaved: false,
      isActive: true,
      isExternallyModified: false,
      loadedAt: Date.now(),
      isVersionView: false,
    };

    // Remove version tab and add normal tab
    const newTabs = tabs
      .filter(t => t.fileId !== versionFileId && t.filePath !== filePath)  // Remove version tab and other tabs for same file
      .map(t => ({ ...t, isActive: false }));
    newTabs.push(newTab);

    // Clean up old contents and add new
    const newContents = { ...contents };
    delete newContents[versionFileId];
    newContents[filePath] = content;

    const newOriginals = { ...originals };
    delete newOriginals[versionFileId];
    newOriginals[filePath] = content;

    set({
      tabs: newTabs,
      activeTabId: filePath,
      contents: newContents,
      originals: newOriginals,
    });

    // Save to localStorage
    if (currentTaskId) {
      const savedTabs: SavedTab[] = newTabs.map(t => ({
        fileId: t.fileId,
        fileName: t.fileName,
        filePath: t.filePath,
        fileType: t.fileType,
        scrollPosition: t.scrollPosition,
      }));
      saveTabsToStorage(currentTaskId, savedTabs);
    }
  },

  //! Convert version history tab to normal file tab (after saving)
  convertVersionHistoryTabToNormal: (fileId: string) => {
    const { tabs, contents, originals, currentTaskId } = get();

    const versionHistoryTab = tabs.find(t => t.fileId === fileId);
    if (!versionHistoryTab || !versionHistoryTab.isVersionHistoryTab) return;

    const filePath = versionHistoryTab.filePath;
    // Get content from ':original' key (left select content)
    const content = contents[fileId + ':original'] || '';

    // Get normal file name
    const fileName = filePath.split('/').pop() || filePath;
    const fileType = versionHistoryTab.fileType;

    // Create new normal tab
    const newTab: Tab = {
      fileId: filePath,
      fileName,
      filePath,
      fileType,
      isUnsaved: false,
      isActive: true,
      isExternallyModified: false,
      loadedAt: Date.now(),
    };

    // Remove version history tab and other tabs for same file
    const newTabs = tabs
      .filter(t => t.fileId !== fileId && t.filePath !== filePath)
      .map(t => ({ ...t, isActive: false }));
    newTabs.push(newTab);

    // Clean up old contents and add new
    const newContents = { ...contents };
    delete newContents[fileId];
    delete newContents[fileId + ':original'];
    delete newContents[fileId + ':modified'];
    newContents[filePath] = content;

    const newOriginals = { ...originals };
    delete newOriginals[fileId];
    newOriginals[filePath] = content;

    set({
      tabs: newTabs,
      activeTabId: filePath,
      contents: newContents,
      originals: newOriginals,
    });

    // Save to localStorage
    if (currentTaskId) {
      const savedTabs: SavedTab[] = newTabs.map(t => ({
        fileId: t.fileId,
        fileName: t.fileName,
        filePath: t.filePath,
        fileType: t.fileType,
        scrollPosition: t.scrollPosition,
      }));
      saveTabsToStorage(currentTaskId, savedTabs);
    }
  },

  //! Swap diff tab (swap original and modified)
  swapDiffTab: (diffFileId: string) => {
    const { tabs, contents } = get();

    const diffTab = tabs.find(t => t.fileId === diffFileId);
    if (!diffTab || !diffTab.isDiffTab || !diffTab.diffInfo) return;

    // Swap diffInfo
    const newDiffInfo = {
      originalRunId: diffTab.diffInfo.modifiedRunId,
      modifiedRunId: diffTab.diffInfo.originalRunId,
      originalLabel: diffTab.diffInfo.modifiedLabel,
      modifiedLabel: diffTab.diffInfo.originalLabel,
    };

    // Update tab
    const newTabs = tabs.map(t =>
      t.fileId === diffFileId
        ? { ...t, diffInfo: newDiffInfo }
        : t
    );

    // Swap contents
    const originalKey = diffFileId + ':original';
    const modifiedKey = diffFileId + ':modified';
    const originalContent = contents[originalKey] || '';
    const modifiedContent = contents[modifiedKey] || '';

    const newContents = {
      ...contents,
      [originalKey]: modifiedContent,
      [modifiedKey]: originalContent,
    };

    set({
      tabs: newTabs,
      contents: newContents,
    });
  },

  //! Set active tab
  setActiveTab: (fileId: string) => {
    const { tabs, currentTaskId } = get();

    if (!tabs.find(t => t.fileId === fileId)) {
      return;
    }

    // Find the tab to get its filePath for tab attention
    const activeTab = tabs.find(t => t.fileId === fileId);

    set({
      activeTabId: fileId,
      tabs: tabs.map(t => ({
        ...t,
        isActive: t.fileId === fileId,
      })),
    });

    // Update tab attention (activate tab)
    if (activeTab) {
      useTabAttentionStore.getState().activateTab(activeTab.filePath);
    }

    // Save to localStorage (move active tab to end)
    if (currentTaskId) {
      const savedTabs: SavedTab[] = tabs.map(t => ({
        fileId: t.fileId,
        fileName: t.fileName,
        filePath: t.filePath,
        fileType: t.fileType,
        scrollPosition: t.scrollPosition,
      }));
      const activeIdx = savedTabs.findIndex(t => t.fileId === fileId);
      if (activeIdx >= 0) {
        const [active] = savedTabs.splice(activeIdx, 1);
        savedTabs.push(active);
      }
      saveTabsToStorage(currentTaskId, savedTabs);
    }
  },

  //! Update content for a tab
  updateContent: (fileId: string, content: string) => {
    const { tabs, contents, originals } = get();
    const original = originals[fileId] || '';
    const isUnsaved = content !== original;

    // Find the tab to get its filePath for tab attention
    const tab = tabs.find(t => t.fileId === fileId);

    set({
      contents: { ...contents, [fileId]: content },
      tabs: tabs.map(t =>
        t.fileId === fileId ? { ...t, isUnsaved } : t
      ),
    });

    // Mark as edited in tab attention (if content changed)
    if (tab && isUnsaved) {
      useTabAttentionStore.getState().markEdited(tab.filePath);
    }
  },

  //! Update scroll position for a tab
  updateScrollPosition: (fileId: string, firstVisibleLine: number) => {
    const { tabs } = get();
    set({
      tabs: tabs.map(t =>
        t.fileId === fileId ? { ...t, scrollPosition: firstVisibleLine } : t
      ),
    });
  },

  //! Get scroll position for a tab
  getScrollPosition: (fileId: string) => {
    const { tabs } = get();
    const tab = tabs.find(t => t.fileId === fileId);
    return tab?.scrollPosition;
  },

  //! Set loading state
  setLoading: (loading: boolean) => {
    set({ isLoading: loading });
  },

  //! Load content from external source
  loadContent: (fileId: string, content: string) => {
    const { contents, originals, tabs } = get();

    set({
      contents: { ...contents, [fileId]: content },
      originals: { ...originals, [fileId]: content },
      tabs: tabs.map(t =>
        t.fileId === fileId
          ? { ...t, loadedAt: Date.now(), isUnsaved: false }
          : t
      ),
    });
  },

  //! Mark tab as saved
  markSaved: (fileId: string) => {
    const { tabs, contents, originals } = get();

    set({
      originals: { ...originals, [fileId]: contents[fileId] || '' },
      tabs: tabs.map(t =>
        t.fileId === fileId ? { ...t, isUnsaved: false } : t
      ),
    });
  },

  //! Mark tab as externally modified
  markExternallyModified: (fileId: string) => {
    const { tabs } = get();

    set({
      tabs: tabs.map(t =>
        t.fileId === fileId ? { ...t, isExternallyModified: true } : t
      ),
    });
  },

  //! Clear external modification flag
  clearExternalModification: (fileId: string) => {
    const { tabs } = get();

    set({
      tabs: tabs.map(t =>
        t.fileId === fileId ? { ...t, isExternallyModified: false } : t
      ),
    });
  },

  //! Reload tab content (discard local changes)
  reloadTab: (fileId: string, content: string) => {
    const { tabs, contents, originals } = get();

    set({
      contents: { ...contents, [fileId]: content },
      originals: { ...originals, [fileId]: content },
      tabs: tabs.map(t =>
        t.fileId === fileId
          ? { ...t, isUnsaved: false, isExternallyModified: false, loadedAt: Date.now() }
          : t
      ),
    });
  },

  //! Close all tabs
  closeAllTabs: () => {
    const { tabs, currentTaskId } = get();
    const hasUnsaved = tabs.some(t => t.isUnsaved);

    if (hasUnsaved) {
      message.warning('有未保存的文件');
    }

    set({
      tabs: [],
      activeTabId: null,
      contents: {},
      originals: {},
    });

    // Clear from localStorage
    if (currentTaskId) {
      clearTabsFromStorage(currentTaskId);
    }
  },

  //! Close other tabs
  closeOtherTabs: (fileId: string) => {
    const { tabs, contents, originals, currentTaskId } = get();
    const tabsToClose = tabs.filter(t => t.fileId !== fileId);
    const hasUnsaved = tabsToClose.some(t => t.isUnsaved);

    if (hasUnsaved) {
      message.warning('有未保存的文件');
    }

    // Clean up contents
    const newContents = { ...contents };
    const newOriginals = { ...originals };
    tabsToClose.forEach(t => {
      delete newContents[t.fileId];
      delete newOriginals[t.fileId];
    });

    set({
      tabs: tabs.filter(t => t.fileId === fileId).map(t => ({ ...t, isActive: true })),
      activeTabId: fileId,
      contents: newContents,
      originals: newOriginals,
    });

    // Save to localStorage
    if (currentTaskId) {
      saveTabsToStorage(currentTaskId, [{
        fileId,
        fileName: tabs.find(t => t.fileId === fileId)?.fileName || '',
        filePath: tabs.find(t => t.fileId === fileId)?.filePath || '',
        fileType: tabs.find(t => t.fileId === fileId)?.fileType || FileType.Text,
      }]);
    }
  },

  //! Get active tab
  getActiveTab: () => {
    const { tabs, activeTabId } = get();
    return tabs.find(t => t.fileId === activeTabId) || null;
  },

  //! Check if has unsaved tabs
  hasUnsavedTabs: () => {
    const { tabs } = get();
    return tabs.some(t => t.isUnsaved);
  },

  //! Get unsaved tabs
  getUnsavedTabs: () => {
    const { tabs } = get();
    return tabs.filter(t => t.isUnsaved);
  },
}));