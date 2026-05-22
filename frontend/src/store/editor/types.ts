//! Editor Store Types
//!
//! File type classification and tab data structures

//! File type classification
export const FileType = {
  Markdown: 'markdown',
  Html: 'html',       // html (支持编辑+预览切换)
  Yaml: 'yaml',
  Json: 'json',
  Code: 'code',
  Text: 'text',
  Binary: 'binary',
  // 新增预览类型
  Image: 'image',       // png, jpg, jpeg, gif, svg, webp, bmp, ico
  Document: 'document', // pdf
  Spreadsheet: 'spreadsheet', // xls, xlsx (P1, 暂未实现)
  Presentation: 'presentation', // ppt, pptx (P2, 暂未实现)
  Audio: 'audio',       // mp3, wav, ogg (P3, 暂未实现)
  Video: 'video',       // mp4, webm, mov (P3, 暂未实现)
} as const;

export type FileType = typeof FileType[keyof typeof FileType];

//! Tab data structure
export interface Tab {
  //! Unique ID (file path)
  fileId: string;
  //! Display name
  fileName: string;
  //! Full path relative to task
  filePath: string;
  //! File type
  fileType: FileType;
  //! Has unsaved changes
  isUnsaved: boolean;
  //! Currently active
  isActive: boolean;
  //! File was modified externally (by other process)
  isExternallyModified: boolean;
  //! Loaded timestamp (0 = not loaded yet)
  loadedAt: number;
  //! Scroll position (first visible line number, 1-based)
  scrollPosition?: number;
  //! Preview mode for Markdown/HTML files: 'edit' | 'preview' | 'split'
  previewMode?: 'edit' | 'preview' | 'split';
  //! Is this a version view (read-only historical version)
  isVersionView?: boolean;
  //! Version run ID (if viewing historical version)
  versionRunId?: string;
  //! Version display message
  versionMessage?: string;
  //! Is this a diff comparison tab
  isDiffTab?: boolean;
  //! Diff info (for diff tabs)
  diffInfo?: DiffInfo;
  //! Is this a version history tab (with version/diff select dropdowns)
  isVersionHistoryTab?: boolean;
  //! Version history info (for version history tabs)
  versionHistoryInfo?: VersionHistoryInfo;
  //! Is this a BackgroundTool output tab
  isBackgroundToolTab?: boolean;
  //! BackgroundTool info (for BackgroundTool tabs)
  toolContextInfo?: BackgroundToolInfo;
  //! Is this a Terminal tab (xterm.js)
  isTerminalTab?: boolean;
  //! Terminal info (for Terminal tabs)
  terminalInfo?: TerminalTabInfo;
}

//! Diff comparison info
export interface DiffInfo {
  originalRunId: string;
  modifiedRunId: string;
  originalLabel: string;
  modifiedLabel: string;
  //! Blob IDs for version selection
  originalBlobId?: string;
  modifiedBlobId?: string;
}

//! Version view info
export interface VersionInfo {
  runId: string;
  versionMessage: string;
  timestampStr: string;
}

//! Version history tab info (with select dropdowns)
export interface VersionHistoryInfo {
  //! Left version blob_id
  leftBlobId: string;
  //! Right version blob_id (null means "无" - single view mode)
  rightBlobId: string | null;
}

//! BackgroundTool info for tab (display shell/http output)
export interface BackgroundToolInfo {
  //! Background tool ID (bg_xxx)
  toolContextId: string;
  //! Tool name (shell, http, etc.)
  toolName: string;
  //! Command or arguments
  command: string;
  //! Start timestamp
  startTime: number;
  //! Status: running, completed, failed, cancelled
  status: 'running' | 'completed' | 'failed' | 'cancelled';
  //! Run ID that triggered this tool (for finding triggering message)
  runId: string;
}

//! Terminal info for tab (PTY web terminal)
export interface TerminalTabInfo {
  //! Tool context ID (tc_xxx)
  toolContextId: string;
  //! Tool call ID (for matching)
  toolCallId: string;
  //! Tool name (shell)
  toolName: string;
  //! Command being executed
  command: string;
  //! Start timestamp
  startTime: number;
  //! Status: running, completed, failed, cancelled
  status: 'running' | 'completed' | 'failed' | 'cancelled';
  //! Run ID that triggered this tool
  runId: string;
  //! Task ID
  taskId: string;
}

//! Saved tab data for localStorage
export interface SavedTab {
  fileId: string;
  fileName: string;
  filePath: string;
  fileType: FileType;
  scrollPosition?: number;
}

//! File info for opening
export interface FileInfo {
  name: string;
  path: string;
  isDirectory: boolean;
}

//! Editor store state interface
export interface EditorState {
  //! Current task ID
  currentTaskId: string | null;
  //! Open tabs
  tabs: Tab[];
  //! Active tab ID
  activeTabId: string | null;
  //! File contents cache (fileId -> content)
  contents: Record<string, string>;
  //! Original contents (for unsaved detection)
  originals: Record<string, string>;
}

//! Editor store actions interface
export interface EditorActions {
  //! Initialize for a task
  initTask: (taskId: string) => void;
  //! Clear current task state
  clearTask: () => void;
  //! Open a file as new tab
  openFile: (file: FileInfo, initialContent?: string) => void;
  //! Open a historical version as new tab
  openVersion: (filePath: string, runId: string, versionMessage: string, timestampStr: string, content: string) => void;
  //! Open a diff comparison tab
  openDiffTab: (filePath: string, fileName: string, fileType: FileType, originalRunId: string, modifiedRunId: string, originalLabel: string, modifiedLabel: string, originalContent: string, modifiedContent: string) => void;
  //! Open a file diff tab (compare two different files)
  openFileDiffTab: (originalPath: string, originalName: string, modifiedPath: string, modifiedName: string, fileType: FileType, originalContent: string, modifiedContent: string) => void;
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
  //! Mark a tab as externally modified
  markExternallyModified: (fileId: string) => void;
  //! Clear external modification flag
  clearExternallyModified: (fileId: string) => void;
  //! Reload tab content
  reloadTab: (fileId: string, content: string) => void;
  //! Set preview mode for a tab
  setPreviewMode: (fileId: string, mode: 'edit' | 'preview' | 'split') => void;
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
  //! Open a BackgroundTool output tab
  openBackgroundToolTab: (toolContextId: string, toolName: string, command: string, startTime: number, status: 'running' | 'completed' | 'failed' | 'cancelled', runId: string) => void;
  //! Open a Terminal tab (xterm.js)
  openTerminalTab: (toolContextId: string, toolCallId: string, toolName: string, command: string, startTime: number, status: 'running' | 'completed' | 'failed' | 'cancelled', runId: string, taskId: string) => void;
  //! Update terminal status
  updateTerminalStatus: (toolContextId: string, status: 'running' | 'completed' | 'failed' | 'cancelled') => void;
  //! Is loading state
  isLoading: boolean;
}

export type EditorStore = EditorState & EditorActions;