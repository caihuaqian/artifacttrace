//! BackgroundTool Actions
//!
//! BackgroundTool output tab actions for editor store

import { FileType } from '../types';
import type { Tab } from '../types';

//! BackgroundTool actions slice
export function createBackgroundToolActions(set: any, get: any) {
  return {
    //! Open a BackgroundTool output tab
    openBackgroundToolTab: (backgroundToolId: string, toolName: string, command: string, startTime: number, status: 'running' | 'completed' | 'failed' | 'cancelled', runId: string) => {
      const { tabs, contents, originals } = get();

      const fileId = `bg-output:${backgroundToolId}`;

      const displayName = command.length > 40
        ? `[${toolName}] ${command.slice(0, 40)}...`
        : `[${toolName}] ${command}`;

      const existingTab = tabs.find((t: Tab) => t.fileId === fileId);
      if (existingTab) {
        set({
          activeTabId: fileId,
          tabs: tabs.map((t: Tab) =>
            t.fileId === fileId
              ? { ...t, isActive: true, backgroundToolInfo: { ...t.backgroundToolInfo!, status, runId } }
              : { ...t, isActive: false }
          ),
        });
        return;
      }

      const newTab: Tab = {
        fileId,
        fileName: displayName,
        filePath: '',
        fileType: FileType.Text,
        isUnsaved: false,
        isActive: true,
        isExternallyModified: false,
        loadedAt: Date.now(),
        isBackgroundToolTab: true,
        backgroundToolInfo: {
          backgroundToolId,
          toolName,
          command,
          startTime,
          status,
          runId,
        },
      };

      set({
        tabs: [...tabs.map((t: Tab) => ({ ...t, isActive: false })), newTab],
        activeTabId: fileId,
        contents: { ...contents, [fileId]: '' },
        originals: { ...originals, [fileId]: '' },
      });
    },
  };
}