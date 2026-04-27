//! Editor Store Index
//!
//! Combines all slices into the main editor store

import { create } from 'zustand';
import { createTabActions } from './actions/tab';
import { createContentActions } from './actions/content';
import { createVersionActions } from './actions/version';
import { createBackgroundToolActions } from './actions/toolContext';
import { createTerminalActions } from './actions/terminal';
import type { EditorStore } from './types';

//! Re-export types
export {
  FileType,
  type Tab,
  type DiffInfo,
  type VersionInfo,
  type VersionHistoryInfo,
  type SavedTab,
  type FileInfo,
  type BackgroundToolInfo,
  type TerminalTabInfo,
  type EditorActions,
  type EditorStore,
} from './types';

//! Re-export localStorage helpers
export {
  loadTabsFromStorage,
  saveTabsToStorage,
  updateScrollCacheEntry,
  getScrollCacheEntry,
  detectFileType,
} from './localStorage';

//! Re-export utils
export { clearTabsFromStorage, getMonacoLanguage } from './utils';

//! Create editor store
export const useEditorStore = create<EditorStore>((set, get) => ({
  //! Initial state
  currentTaskId: null,
  tabs: [],
  activeTabId: null,
  contents: {},
  originals: {},
  isLoading: false,

  //! Combine all action slices
  ...createTabActions(set, get),
  ...createContentActions(set, get),
  ...createVersionActions(set, get),
  ...createBackgroundToolActions(set, get),
  ...createTerminalActions(set, get),
}));