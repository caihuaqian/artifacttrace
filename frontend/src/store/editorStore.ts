//! Editor Store
//!
//! Zustand store for multi-tab file editor state management
//! Each task has its own isolated state stored in localStorage

import { create } from 'zustand';
import { message } from 'antd';

//! File type classification
export const FileType = {
  Markdown: 'markdown',
  Yaml: 'yaml',
  Json: 'json',
  Code: 'code',
  Text: 'text',
  Binary: 'binary',
} as const;

export type FileType = typeof FileType[keyof typeof FileType];

//! LocalStorage key prefix for task-specific editor state
const STORAGE_KEY_PREFIX = 'artifacttrace_editor_tabs_';

//! Get localStorage key for a task
function getStorageKey(taskId: string): string {
  return STORAGE_KEY_PREFIX + taskId;
}

//! Saved tab data for localStorage
interface SavedTab {
  fileId: string;
  fileName: string;
  filePath: string;
  fileType: FileType;
}

//! Load tabs from localStorage for a specific task
function loadTabsFromStorage(taskId: string): SavedTab[] {
  try {
    const key = getStorageKey(taskId);
    const data = localStorage.getItem(key);
    if (data) {
      return JSON.parse(data);
    }
  } catch (e) {
    console.error('Failed to load tabs from localStorage:', e);
  }
  return [];
}

//! Save tabs to localStorage for a specific task
function saveTabsToStorage(taskId: string, tabs: SavedTab[]): void {
  try {
    const key = getStorageKey(taskId);
    localStorage.setItem(key, JSON.stringify(tabs));
  } catch (e) {
    console.error('Failed to save tabs to localStorage:', e);
  }
}

//! Clear tabs from localStorage for a specific task
function clearTabsFromStorage(taskId: string): void {
  try {
    const key = getStorageKey(taskId);
    localStorage.removeItem(key);
  } catch (e) {
    console.error('Failed to clear tabs from localStorage:', e);
  }
}

//! File type detection from extension
export function detectFileType(fileName: string): FileType {
  const ext = fileName.split('.').pop()?.toLowerCase() || '';

  switch (ext) {
    case 'md':
      return FileType.Markdown;
    case 'yaml':
    case 'yml':
      return FileType.Yaml;
    case 'json':
      return FileType.Json;
    case 'rs':
    case 'ts':
    case 'tsx':
    case 'js':
    case 'jsx':
    case 'py':
    case 'go':
    case 'java':
    case 'c':
    case 'cpp':
    case 'h':
    case 'hpp':
      return FileType.Code;
    case 'txt':
    case '':
      return FileType.Text;
    case 'png':
    case 'jpg':
    case 'jpeg':
    case 'gif':
    case 'svg':
    case 'pdf':
    case 'zip':
    case 'tar':
    case 'gz':
      return FileType.Binary;
    default:
      return FileType.Text;
  }
}

//! Monaco language mapping
export function getMonacoLanguage(fileType: FileType, fileName: string): string {
  const ext = fileName.split('.').pop()?.toLowerCase() || '';

  switch (fileType) {
    case FileType.Markdown:
      return 'markdown';
    case FileType.Yaml:
      return 'yaml';
    case FileType.Json:
      return 'json';
    case FileType.Code:
      // Specific language mapping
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

//! Tab interface
export interface Tab {
  //! File unique identifier (relative path)
  fileId: string;
  //! Display name (e.g., "TODO.md")
  fileName: string;
  //! Full path relative to task directory
  filePath: string;
  //! File type classification
  fileType: FileType;
  //! Unsaved changes indicator
  isUnsaved: boolean;
  //! Active tab indicator
  isActive: boolean;
  //! Externally modified indicator
  isExternallyModified: boolean;
  //! Last loaded content timestamp
  loadedAt: number;
}

//! File info from file tree
export interface FileInfo {
  name: string;
  path: string;
  isDirectory: boolean;
}

//! Editor store state
interface EditorState {
  //! Current task ID (for isolation)
  currentTaskId: string | null;
  //! All opened tabs
  tabs: Tab[];
  //! Currently active tab ID
  activeTabId: string | null;
  //! File contents cache (fileId -> content)
  contents: Record<string, string>;
  //! Original contents for comparison (fileId -> original)
  originals: Record<string, string>;
  //! Loading state
  isLoading: boolean;

  //! Initialize/switch to a task (load tabs from localStorage)
  initTask: (taskId: string) => void;

  //! Clear current task state
  clearTask: () => void;

  //! Open a file as new tab
  openFile: (file: FileInfo, initialContent?: string) => void;

  //! Close a tab
  closeTab: (fileId: string) => void;

  //! Set active tab
  setActiveTab: (fileId: string) => void;

  //! Update content for a tab
  updateContent: (fileId: string, content: string) => void;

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
      }));
      saveTabsToStorage(currentTaskId, savedTabs);
    }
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
  },

  //! Set active tab
  setActiveTab: (fileId: string) => {
    const { tabs, currentTaskId } = get();

    if (!tabs.find(t => t.fileId === fileId)) {
      return;
    }

    set({
      activeTabId: fileId,
      tabs: tabs.map(t => ({
        ...t,
        isActive: t.fileId === fileId,
      })),
    });

    // Save to localStorage (move active tab to end)
    if (currentTaskId) {
      const savedTabs: SavedTab[] = tabs.map(t => ({
        fileId: t.fileId,
        fileName: t.fileName,
        filePath: t.filePath,
        fileType: t.fileType,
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

    set({
      contents: { ...contents, [fileId]: content },
      tabs: tabs.map(t =>
        t.fileId === fileId ? { ...t, isUnsaved } : t
      ),
    });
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