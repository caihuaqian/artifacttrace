//! Terminal Tab Actions
//!
//! Terminal (xterm.js) tab actions for editor store

import { FileType } from '../types';
import type { Tab, TerminalTabInfo } from '../types';

//! Terminal actions slice
export function createTerminalActions(set: any, get: any) {
  return {
    //! Open a Terminal tab (xterm.js)
    openTerminalTab: (toolContextId: string, toolCallId: string, toolName: string, command: string, startTime: number, status: 'running' | 'completed' | 'failed' | 'cancelled', runId: string, taskId: string) => {
      const { tabs } = get();

      // Tab ID: terminal-{toolContextId} (same toolContextId = one tab)
      const fileId = `terminal-${toolContextId}`;

      // Tab title: shell: {command}
      const displayName = command.length > 50
        ? `shell: ${command.slice(0, 50)}...`
        : `shell: ${command}`;

      const existingTab = tabs.find((t: Tab) => t.fileId === fileId);
      if (existingTab) {
        // Tab already exists - activate it and update status
        set({
          activeTabId: fileId,
          tabs: tabs.map((t: Tab) =>
            t.fileId === fileId
              ? { ...t, isActive: true, terminalInfo: { ...t.terminalInfo!, status } }
              : { ...t, isActive: false }
          ),
        });
        return;
      }

      const terminalInfo: TerminalTabInfo = {
        toolContextId,
        toolCallId,
        toolName,
        command,
        startTime,
        status,
        runId,
        taskId,
      };

      const newTab: Tab = {
        fileId,
        fileName: displayName,
        filePath: '',  // No file path - it's a virtual tab
        fileType: FileType.Text,
        isUnsaved: false,
        isActive: true,
        isExternallyModified: false,
        loadedAt: Date.now(),
        isTerminalTab: true,
        terminalInfo,
      };

      set({
        tabs: [...tabs.map((t: Tab) => ({ ...t, isActive: false })), newTab],
        activeTabId: fileId,
      });
    },

    //! Update terminal status (when tool completes/fails/cancels)
    updateTerminalStatus: (toolContextId: string, status: 'running' | 'completed' | 'failed' | 'cancelled') => {
      const { tabs } = get();
      const fileId = `terminal-${toolContextId}`;

      const existingTab = tabs.find((t: Tab) => t.fileId === fileId);
      if (!existingTab) return;

      // Update status and tab title to show "(已结束)"
      let displayName = existingTab.fileName;
      if (status !== 'running') {
        displayName = `${existingTab.fileName} (已结束)`;
      }

      set({
        tabs: tabs.map((t: Tab) =>
          t.fileId === fileId
            ? {
                ...t,
                fileName: displayName,
                terminalInfo: { ...t.terminalInfo!, status },
              }
            : t
        ),
      });
    },
  };
}