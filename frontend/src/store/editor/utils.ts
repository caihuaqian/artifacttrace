//! Editor Store Utilities
//!
//! Helper functions for editor store

import { FileType, type FileType as FileTypeType } from './types';

//! Clear tabs from localStorage for a specific task
export function clearTabsFromStorage(taskId: string): void {
  try {
    const key = 'artifacttrace_editor_tabs_' + taskId;
    localStorage.removeItem(key);
  } catch (e) {
    console.error('Failed to clear tabs from localStorage:', e);
  }
}

//! Monaco language mapping
export function getMonacoLanguage(fileType: FileTypeType, fileName: string): string {
  const ext = fileName.split('.').pop()?.toLowerCase() || '';

  switch (fileType) {
    case FileType.Markdown:
      return 'markdown';
    case FileType.Html:
      return 'html';
    case FileType.Yaml:
      return 'yaml';
    case FileType.Json:
      return 'json';
    case FileType.Code:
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