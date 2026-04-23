//! Editor Scroll Position Manager
//!
//! Shared module for tracking and persisting editor scroll positions.
//! Uses localStorage to persist scroll positions across sessions.

import { updateScrollCacheEntry, getScrollCacheEntry } from '../../store/editorStore';

//! Global map to store editor instances by fileId
const editorInstances = new Map<string, any>();

//! Register an editor instance for a fileId
export function registerEditorInstance(fileId: string, editor: any): void {
  editorInstances.set(fileId, editor);
}

//! Unregister an editor instance
export function unregisterEditorInstance(fileId: string): void {
  editorInstances.delete(fileId);
}

//! Get editor instance for a fileId
export function getEditorInstance(fileId: string): any | undefined {
  return editorInstances.get(fileId);
}

//! Save scroll position for a specific fileId before external operations
//! Returns the saved scroll position (first visible line number)
export function saveEditorScrollPosition(taskId: string, fileId: string, filePath: string): number | undefined {
  const editor = editorInstances.get(fileId);
  if (!editor) return undefined;

  const visibleRanges = editor.getVisibleRanges();
  if (visibleRanges && visibleRanges.length > 0) {
    const firstVisibleLine = visibleRanges[0].startLineNumber;
    updateScrollCacheEntry(taskId, filePath, firstVisibleLine);
    return firstVisibleLine;
  }
  return undefined;
}

//! Restore scroll position for a file
export function restoreEditorScrollPosition(
  taskId: string,
  filePath: string,
  editor: any,
  delay: number = 100
): void {
  const cachedPosition = getScrollCacheEntry(taskId, filePath);
  if (cachedPosition && cachedPosition > 1) {
    setTimeout(() => {
      editor.revealLine(cachedPosition, 0);
    }, delay);
  }
}

//! Get all registered editor instance IDs (for debugging)
export function getRegisteredEditorIds(): string[] {
  return Array.from(editorInstances.keys());
}