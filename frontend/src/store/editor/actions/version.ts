//! Version Actions
//!
//! Version and diff related actions for editor store

import type { Tab } from '../types';
import { detectFileType, saveTabsToStorage, filterPersistableTabs } from '../localStorage';
import { FileType } from '../types';

//! Version actions slice
export function createVersionActions(set: any, get: any) {
  return {
    //! Open a historical version as new tab
    openVersion: (filePath: string, runId: string, versionMessage: string, timestampStr: string, content: string) => {
      const { tabs, contents, originals } = get();

      const versionFileId = `${filePath}@${runId}`;
      const fileName = filePath.split('/').pop() || filePath;
      const displayName = `${fileName} (${versionMessage} ${timestampStr})`;
      const fileType = detectFileType(fileName);

      const existingTab = tabs.find((t: Tab) => t.fileId === versionFileId);
      if (existingTab) {
        set({
          activeTabId: versionFileId,
          tabs: tabs.map((t: Tab) => ({
            ...t,
            isActive: t.fileId === versionFileId,
          })),
          contents: { ...contents, [versionFileId]: content },
        });
        return;
      }

      const newTab: Tab = {
        fileId: versionFileId,
        fileName: displayName,
        filePath: filePath,
        fileType,
        isUnsaved: false,
        isActive: true,
        isExternallyModified: false,
        loadedAt: Date.now(),
        versionRunId: runId,
        versionMessage,
        isVersionView: true,
      };

      const newTabs = [...tabs.map((t: Tab) => ({ ...t, isActive: false })), newTab];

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

      const diffFileId = `diff:${filePath}:${originalRunId}:${modifiedRunId}`;
      const displayName = `${fileName} (对比)`;

      const existingTab = tabs.find((t: Tab) => t.fileId === diffFileId);
      if (existingTab) {
        set({
          activeTabId: diffFileId,
          tabs: tabs.map((t: Tab) => ({
            ...t,
            isActive: t.fileId === diffFileId,
          })),
        });
        return;
      }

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

      const newTabs = [...tabs.map((t: Tab) => ({ ...t, isActive: false })), newTab];

      const newContents = {
        ...contents,
        [diffFileId + ':original']: originalContent,
        [diffFileId + ':modified']: modifiedContent,
      };

      set({
        tabs: newTabs,
        activeTabId: diffFileId,
        contents: newContents,
        originals: { ...originals, [diffFileId]: '' },
      });
    },

    //! Open a file diff tab (compare two different files)
    openFileDiffTab: (originalPath: string, originalName: string, modifiedPath: string, modifiedName: string, fileType: FileType, originalContent: string, modifiedContent: string) => {
      const { tabs, contents, originals } = get();

      const diffFileId = `file-diff:${originalPath}:${modifiedPath}`;
      const displayName = `${originalName} ↔ ${modifiedName}`;

      const existingTab = tabs.find((t: Tab) => t.fileId === diffFileId);
      if (existingTab) {
        set({
          activeTabId: diffFileId,
          tabs: tabs.map((t: Tab) => ({
            ...t,
            isActive: t.fileId === diffFileId,
          })),
        });
        return;
      }

      const newTab: Tab = {
        fileId: diffFileId,
        fileName: displayName,
        filePath: modifiedPath, // Use modified file as primary path
        fileType,
        isUnsaved: false,
        isActive: true,
        isExternallyModified: false,
        loadedAt: Date.now(),
        isDiffTab: true,
        diffInfo: {
          originalRunId: originalPath, // Use path as runId for file diff
          modifiedRunId: modifiedPath,
          originalLabel: originalName,
          modifiedLabel: modifiedName,
          originalBlobId: originalPath,
          modifiedBlobId: modifiedPath,
        },
      };

      const newTabs = [...tabs.map((t: Tab) => ({ ...t, isActive: false })), newTab];

      const newContents = {
        ...contents,
        [diffFileId + ':original']: originalContent,
        [diffFileId + ':modified']: modifiedContent,
      };

      set({
        tabs: newTabs,
        activeTabId: diffFileId,
        contents: newContents,
        originals: { ...originals, [diffFileId]: '' },
      });
    },

    //! Open a version history tab
    openVersionHistoryTab: (filePath: string, fileName: string, fileType: FileType) => {
      const { tabs, contents, originals } = get();

      const versionHistoryFileId = `version-history:${filePath}`;
      const displayName = `${fileName} (版本历史)`;

      const existingTab = tabs.find((t: Tab) => t.fileId === versionHistoryFileId);
      if (existingTab) {
        set({
          activeTabId: versionHistoryFileId,
          tabs: tabs.map((t: Tab) => ({
            ...t,
            isActive: t.fileId === versionHistoryFileId,
          })),
        });
        return;
      }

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

      const newTabs = [...tabs.map((t: Tab) => ({ ...t, isActive: false })), newTab];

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
        delete newContents[fileId + ':modified'];
      }

      const newTabs = tabs.map((t: Tab) => {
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

    //! Swap diff tab (swap original and modified)
    swapDiffTab: (diffFileId: string) => {
      const { tabs, contents } = get();

      const diffTab = tabs.find((t: Tab) => t.fileId === diffFileId);
      if (!diffTab || !diffTab.isDiffTab || !diffTab.diffInfo) return;

      const newDiffInfo = {
        originalRunId: diffTab.diffInfo.modifiedRunId,
        modifiedRunId: diffTab.diffInfo.originalRunId,
        originalLabel: diffTab.diffInfo.modifiedLabel,
        modifiedLabel: diffTab.diffInfo.originalLabel,
      };

      const newTabs = tabs.map((t: Tab) =>
        t.fileId === diffFileId
          ? { ...t, diffInfo: newDiffInfo }
          : t
      );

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

    //! Convert a version tab to normal file tab (after saving)
    convertVersionTabToNormal: (versionFileId: string) => {
      const { tabs, contents, originals, currentTaskId } = get();

      const versionTab = tabs.find((t: Tab) => t.fileId === versionFileId);
      if (!versionTab || !versionTab.isVersionView) return;

      const filePath = versionTab.filePath;
      const content = contents[versionFileId] || '';
      const fileName = filePath.split('/').pop() || filePath;
      const fileType = versionTab.fileType;

      const newTab: Tab = {
        fileId: filePath,
        fileName,
        filePath,
        fileType,
        isUnsaved: false,
        isActive: true,
        isExternallyModified: false,
        loadedAt: Date.now(),
        isVersionView: false,
      };

      const newTabs = tabs
        .filter((t: Tab) => t.fileId !== versionFileId && t.filePath !== filePath)
        .map((t: Tab) => ({ ...t, isActive: false }));
      newTabs.push(newTab);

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

      if (currentTaskId) {
        const savedTabs = filterPersistableTabs(newTabs);
        saveTabsToStorage(currentTaskId, savedTabs);
      }
    },

    //! Convert version history tab to normal file tab (after saving)
    convertVersionHistoryTabToNormal: (fileId: string) => {
      const { tabs, contents, originals, currentTaskId } = get();

      const versionHistoryTab = tabs.find((t: Tab) => t.fileId === fileId);
      if (!versionHistoryTab || !versionHistoryTab.isVersionHistoryTab) return;

      const filePath = versionHistoryTab.filePath;
      const content = contents[fileId + ':original'] || '';
      const fileName = filePath.split('/').pop() || filePath;
      const fileType = versionHistoryTab.fileType;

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

      const newTabs = tabs
        .filter((t: Tab) => t.fileId !== fileId && t.filePath !== filePath)
        .map((t: Tab) => ({ ...t, isActive: false }));
      newTabs.push(newTab);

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

      if (currentTaskId) {
        const savedTabs = filterPersistableTabs(newTabs);
        saveTabsToStorage(currentTaskId, savedTabs);
      }
    },
  };
}