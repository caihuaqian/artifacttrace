//! Editor Store LocalStorage helpers

import type { SavedTab, FileType } from './types';

//! LocalStorage key prefix for task-specific editor state
const STORAGE_KEY_PREFIX = 'artifacttrace_editor_tabs_';
const SCROLL_CACHE_PREFIX = 'artifacttrace_scroll_cache_';
const SCROLL_CACHE_MAX_ENTRIES = 1000;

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
  if (['md', 'markdown'].includes(ext)) return 'markdown';
  if (['yaml', 'yml'].includes(ext)) return 'yaml';
  if (['json'].includes(ext)) return 'json';
  if (['ts', 'tsx', 'js', 'jsx', 'py', 'rs', 'go', 'java', 'c', 'cpp', 'h', 'css', 'scss', 'html', 'sql', 'sh'].includes(ext)) return 'code';
  if (['png', 'jpg', 'jpeg', 'gif', 'bmp', 'ico', 'svg', 'pdf', 'zip', 'tar', 'gz'].includes(ext)) return 'binary';
  return 'text';
}