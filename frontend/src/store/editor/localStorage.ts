//! Editor Store LocalStorage helpers

import type { Tab, SavedTab, FileType } from './types';

//! LocalStorage key prefix for task-specific editor state
const STORAGE_KEY_PREFIX = 'artifacttrace_editor_tabs_';
const SCROLL_CACHE_PREFIX = 'artifacttrace_scroll_cache_';
const SCROLL_CACHE_MAX_ENTRIES = 1000;

//! Filter out transient tabs (terminal, background tool, diff, version history)
//! These tabs won't work after page refresh (WebSocket disconnects, tool execution finishes)
export function filterPersistableTabs(tabs: Tab[]): SavedTab[] {
  return tabs
    .filter(t => !t.isTerminalTab && !t.isBackgroundToolTab && !t.isDiffTab && !t.isVersionHistoryTab)
    .map(t => ({
      fileId: t.fileId,
      fileName: t.fileName,
      filePath: t.filePath,
      fileType: t.fileType,
      scrollPosition: t.scrollPosition,
    }));
}

//! Get localStorage key for a task
export function getStorageKey(taskId: string): string {
  return STORAGE_KEY_PREFIX + taskId;
}

export function getScrollCacheKey(taskId: string): string {
  return SCROLL_CACHE_PREFIX + taskId;
}

//! Load tabs from localStorage
export function loadTabsFromStorage(taskId: string): SavedTab[] {
  try {
    const key = getStorageKey(taskId);
    const data = localStorage.getItem(key);
    if (data) {
      return JSON.parse(data);
    }
  } catch (e) {
    console.error('Failed to load tabs from storage:', e);
  }
  return [];
}

//! Save tabs to localStorage
export function saveTabsToStorage(taskId: string, tabs: SavedTab[]): void {
  try {
    const key = getStorageKey(taskId);
    localStorage.setItem(key, JSON.stringify(tabs));
  } catch (e) {
    console.error('Failed to save tabs to storage:', e);
  }
}

//! Scroll cache entry
interface ScrollCacheEntry {
  scrollPosition: number;
  lastUpdated: number;
}

//! Load scroll cache from localStorage
export function loadScrollCache(taskId: string): Record<string, ScrollCacheEntry> {
  try {
    const key = getScrollCacheKey(taskId);
    const data = localStorage.getItem(key);
    if (data) {
      return JSON.parse(data);
    }
  } catch (e) {
    console.error('Failed to load scroll cache:', e);
  }
  return {};
}

//! Save scroll cache to localStorage (with LRU eviction if > 1000 entries)
export function saveScrollCache(taskId: string, cache: Record<string, ScrollCacheEntry>): void {
  try {
    // LRU eviction: remove oldest entries if > 1000
    const entries = Object.entries(cache);
    if (entries.length > SCROLL_CACHE_MAX_ENTRIES) {
      entries.sort((a, b) => a[1].lastUpdated - b[1].lastUpdated);
      const toKeep = entries.slice(-SCROLL_CACHE_MAX_ENTRIES);
      cache = Object.fromEntries(toKeep);
    }
    const key = getScrollCacheKey(taskId);
    localStorage.setItem(key, JSON.stringify(cache));
  } catch (e) {
    console.error('Failed to save scroll cache:', e);
  }
}

//! Update scroll position for a single file
export function updateScrollCacheEntry(taskId: string, filePath: string, scrollPosition: number): void {
  const cache = loadScrollCache(taskId);
  cache[filePath] = {
    scrollPosition,
    lastUpdated: Date.now(),
  };
  saveScrollCache(taskId, cache);
}

//! Get scroll position for a file
export function getScrollCacheEntry(taskId: string, filePath: string): number | undefined {
  const cache = loadScrollCache(taskId);
  return cache[filePath]?.scrollPosition;
}

//! Detect file type from name
export function detectFileType(fileName: string): FileType {
  const ext = fileName.split('.').pop()?.toLowerCase() || '';
  console.log('[detectFileType] fileName:', fileName, 'ext:', ext);

  // 图片类型 (P0: 已实现预览)
  if (['png', 'jpg', 'jpeg', 'gif', 'bmp', 'ico', 'svg', 'webp'].includes(ext)) {
    console.log('[detectFileType] -> image');
    return 'image';
  }

  // 文档类型 (P0: pdf 已实现预览)
  if (['pdf'].includes(ext)) {
    console.log('[detectFileType] -> document');
    return 'document';
  }

  // 表格类型 (P1: 已实现预览)
  if (['xls', 'xlsx', 'csv'].includes(ext)) {
    console.log('[detectFileType] -> spreadsheet');
    return 'spreadsheet';
  }

  // 演示类型 (P2: 暂未实现预览，归类为 binary)
  if (['ppt', 'pptx'].includes(ext)) return 'binary';

  // Word 类型 (P2/P3: 暂未实现预览，归类为 binary)
  if (['doc', 'docx'].includes(ext)) return 'binary';

  // 音频类型 (P3: 暂未实现，归类为 binary)
  if (['mp3', 'wav', 'ogg', 'flac', 'aac'].includes(ext)) return 'binary';

  // 视频类型 (P3: 暂未实现，归类为 binary)
  if (['mp4', 'webm', 'mov', 'avi', 'mkv'].includes(ext)) return 'binary';

  // Markdown
  if (['md', 'markdown'].includes(ext)) return 'markdown';

  // YAML
  if (['yaml', 'yml'].includes(ext)) return 'yaml';

  // JSON
  if (['json'].includes(ext)) return 'json';

  // 代码类型
  if (['ts', 'tsx', 'js', 'jsx', 'py', 'rs', 'go', 'java', 'c', 'cpp', 'h', 'css', 'scss', 'html', 'sql', 'sh'].includes(ext)) return 'code';

  // 其他二进制
  if (['zip', 'tar', 'gz', 'rar', '7z', 'exe', 'dll', 'so', 'dylib'].includes(ext)) return 'binary';

  console.log('[detectFileType] -> text (default)');
  return 'text';
}