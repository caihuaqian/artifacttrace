//! Tab Actions
//!
//! Tab management actions for editor store

import { message } from 'antd';
import { useTabAttentionStore } from '../../tabAttentionStore';
import { FileType } from '../types';
import type { Tab, SavedTab, FileInfo } from '../types';
import { detectFileType, saveTabsToStorage, loadTabsFromStorage } from '../localStorage';
import { clearTabsFromStorage } from '../utils';

//! Tab actions slice
export function createTabActions(set: any, get: any) {
  return {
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
        const savedTabs: SavedTab[] = tabs.map((t: Tab) => ({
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
      for (let i = newTabs.length - 1; i >= 0; i--) {
        useTabAttentionStore.getState().openTab(newTabs[i].filePath);
      }
      if (newTabs.length > 0) {
        useTabAttentionStore.getState().activateTab(newTabs[newTabs.length - 1].filePath);
      }
    },

    //! Clear current task state
    clearTask: () => {
      const { currentTaskId, tabs } = get();

      // Save tabs before clearing
      if (currentTaskId && tabs.length > 0) {
        const savedTabs: SavedTab[] = tabs.map((t: Tab) => ({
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
      const existingTab = tabs.find((t: Tab) => t.fileId === fileId);

      if (existingTab) {
        // Just activate existing tab
        set({
          activeTabId: fileId,
          tabs: tabs.map((t: Tab) => ({
            ...t,
            isActive: t.fileId === fileId,
          })),
        });
        useTabAttentionStore.getState().activateTab(file.path);
        if (currentTaskId) {
          const savedTabs: SavedTab[] = tabs.map((t: Tab) => ({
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
        return;
      }

      // Create new tab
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

      const newTabs = [...tabs.map((t: Tab) => ({ ...t, isActive: false })), newTab];
      useTabAttentionStore.getState().openTab(file.path);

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

      if (currentTaskId) {
        const savedTabs: SavedTab[] = newTabs.map((t: Tab) => ({
          fileId: t.fileId,
          fileName: t.fileName,
          filePath: t.filePath,
          fileType: t.fileType,
          scrollPosition: t.scrollPosition,
        }));
        saveTabsToStorage(currentTaskId, savedTabs);
      }
    },

    //! Close a tab
    closeTab: (fileId: string) => {
      const { tabs, activeTabId, contents, originals, currentTaskId } = get();
      const tabToClose = tabs.find((t: Tab) => t.fileId === fileId);

      if (!tabToClose) {
        return;
      }

      if (tabToClose.isUnsaved) {
        message.warning('文件有未保存的修改');
      }

      const newTabs = tabs.filter((t: Tab) => t.fileId !== fileId);

      let newActiveTabId: string | null = null;
      if (activeTabId === fileId) {
        const closedIndex = tabs.findIndex((t: Tab) => t.fileId === fileId);
        if (newTabs.length > 0) {
          newActiveTabId = newTabs[Math.max(0, closedIndex - 1)]?.fileId || null;
        }
      } else {
        newActiveTabId = activeTabId;
      }

      const newContents = { ...contents };
      delete newContents[fileId];
      const newOriginals = { ...originals };
      delete newOriginals[fileId];

      set({
        tabs: newTabs.map((t: Tab) => ({
          ...t,
          isActive: t.fileId === newActiveTabId,
        })),
        activeTabId: newActiveTabId,
        contents: newContents,
        originals: newOriginals,
      });

      if (currentTaskId) {
        const savedTabs: SavedTab[] = newTabs.map((t: Tab) => ({
          fileId: t.fileId,
          fileName: t.fileName,
          filePath: t.filePath,
          fileType: t.fileType,
          scrollPosition: t.scrollPosition,
        }));
        if (newActiveTabId) {
          const activeIdx = savedTabs.findIndex(t => t.fileId === newActiveTabId);
          if (activeIdx >= 0) {
            const [active] = savedTabs.splice(activeIdx, 1);
            savedTabs.push(active);
          }
        }
        saveTabsToStorage(currentTaskId, savedTabs);
      }

      useTabAttentionStore.getState().closeTab(tabToClose.filePath);
    },

    //! Close all tabs for a file path except the specified one
    closeTabsByFilePath: (filePath: string, exceptFileId: string) => {
      const { tabs, contents, originals, currentTaskId } = get();

      const tabsToClose = tabs.filter((t: Tab) => t.filePath === filePath && t.fileId !== exceptFileId);

      if (tabsToClose.length === 0) return;

      const newTabs = tabs.filter((t: Tab) => t.filePath !== filePath || t.fileId === exceptFileId);

      const newContents = { ...contents };
      const newOriginals = { ...originals };
      tabsToClose.forEach((t: Tab) => {
        delete newContents[t.fileId];
        delete newOriginals[t.fileId];
      });

      set({
        tabs: newTabs.map((t: Tab) => ({
          ...t,
          isActive: t.fileId === exceptFileId,
        })),
        activeTabId: exceptFileId,
        contents: newContents,
        originals: newOriginals,
      });

      if (currentTaskId) {
        const savedTabs: SavedTab[] = newTabs.map((t: Tab) => ({
          fileId: t.fileId,
          fileName: t.fileName,
          filePath: t.filePath,
          fileType: t.fileType,
          scrollPosition: t.scrollPosition,
        }));
        saveTabsToStorage(currentTaskId, savedTabs);
      }
    },

    //! Set active tab
    setActiveTab: (fileId: string) => {
      const { tabs, currentTaskId } = get();

      if (!tabs.find((t: Tab) => t.fileId === fileId)) {
        return;
      }

      const activeTab = tabs.find((t: Tab) => t.fileId === fileId);

      set({
        activeTabId: fileId,
        tabs: tabs.map((t: Tab) => ({
          ...t,
          isActive: t.fileId === fileId,
        })),
      });

      if (activeTab) {
        useTabAttentionStore.getState().activateTab(activeTab.filePath);
      }

      if (currentTaskId) {
        const savedTabs: SavedTab[] = tabs.map((t: Tab) => ({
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

    //! Close all tabs
    closeAllTabs: () => {
      const { tabs, currentTaskId } = get();
      const hasUnsaved = tabs.some((t: Tab) => t.isUnsaved);

      if (hasUnsaved) {
        message.warning('有未保存的文件');
      }

      set({
        tabs: [],
        activeTabId: null,
        contents: {},
        originals: {},
      });

      if (currentTaskId) {
        clearTabsFromStorage(currentTaskId);
      }
    },

    //! Close other tabs
    closeOtherTabs: (fileId: string) => {
      const { tabs, contents, originals, currentTaskId } = get();
      const tabsToClose = tabs.filter((t: Tab) => t.fileId !== fileId);
      const hasUnsaved = tabsToClose.some((t: Tab) => t.isUnsaved);

      if (hasUnsaved) {
        message.warning('有未保存的文件');
      }

      const newContents = { ...contents };
      const newOriginals = { ...originals };
      tabsToClose.forEach((t: Tab) => {
        delete newContents[t.fileId];
        delete newOriginals[t.fileId];
      });

      set({
        tabs: tabs.filter((t: Tab) => t.fileId === fileId).map((t: Tab) => ({ ...t, isActive: true })),
        activeTabId: fileId,
        contents: newContents,
        originals: newOriginals,
      });

      if (currentTaskId) {
        saveTabsToStorage(currentTaskId, [{
          fileId,
          fileName: tabs.find((t: Tab) => t.fileId === fileId)?.fileName || '',
          filePath: tabs.find((t: Tab) => t.fileId === fileId)?.filePath || '',
          fileType: tabs.find((t: Tab) => t.fileId === fileId)?.fileType || FileType.Text,
        }]);
      }
    },

    //! Get active tab
    getActiveTab: () => {
      const { tabs, activeTabId } = get();
      return tabs.find((t: Tab) => t.fileId === activeTabId) || null;
    },

    //! Check if has unsaved tabs
    hasUnsavedTabs: () => {
      const { tabs } = get();
      return tabs.some((t: Tab) => t.isUnsaved);
    },

    //! Get unsaved tabs
    getUnsavedTabs: () => {
      const { tabs } = get();
      return tabs.filter((t: Tab) => t.isUnsaved);
    },
  };
}