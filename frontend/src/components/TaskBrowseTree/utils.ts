//! Task browse tree utilities

import type { TreeNode } from './types';

/// Check if file extension is editable (not binary)
/// Note: image/document types are not "editable" but are "viewable"
export function isEditableFile(ext?: string): boolean {
  if (!ext) return true; // No extension, treat as text
  const binaryExts = new Set([
    'png', 'jpg', 'jpeg', 'gif', 'svg', 'webp', 'ico', 'bmp',
    'pdf', 'doc', 'docx', 'xls', 'xlsx', 'ppt', 'pptx',
    'zip', 'tar', 'gz', 'rar', '7z', 'bz2',
    'mp3', 'mp4', 'wav', 'avi', 'mov', 'mkv', 'flv',
    'exe', 'dll', 'so', 'dylib', 'app', 'dmg',
    'db', 'sqlite', 'sqlite3',
    'pyc', 'pyo', 'class', 'jar', 'war',
  ]);
  return !binaryExts.has(ext.toLowerCase());
}

/// Check if file extension is viewable (editable or previewable)
/// Previewable: image, pdf, docx, pptx, spreadsheet (xls/xlsx)
export function isViewableFile(ext?: string): boolean {
  if (!ext) return true; // No extension, treat as text
  const extLower = ext.toLowerCase();

  // Image types (viewable in ImagePreviewTab)
  const imageExts = new Set(['png', 'jpg', 'jpeg', 'gif', 'svg', 'webp', 'ico', 'bmp']);
  if (imageExts.has(extLower)) return true;

  // Document types (viewable in DocumentPreviewTab / DocxPreviewTab)
  const documentExts = new Set(['pdf', 'docx']);
  if (documentExts.has(extLower)) return true;

  // Presentation types (viewable in PptxPreviewTab)
  const presentationExts = new Set(['pptx']);
  if (presentationExts.has(extLower)) return true;

  // Spreadsheet types (viewable in SpreadsheetPreviewTab)
  const spreadsheetExts = new Set(['xls', 'xlsx', 'csv']);
  if (spreadsheetExts.has(extLower)) return true;

  // Check if editable
  return isEditableFile(ext);
}

/// Format file size
export function formatSize(size?: number): string {
  if (!size) return '';
  if (size < 1024) return `${size} B`;
  if (size < 1024 * 1024) return `${(size / 1024).toFixed(1)} KB`;
  return `${(size / (1024 * 1024)).toFixed(1)} MB`;
}

/// Filter tree: only keep files whose name matches query (case-insensitive)
/// and their ancestor folders. Folders with matching descendants are kept
/// and forced to expanded=true. Unloaded folders (loaded=false) are treated
/// as having no matching children.
export function filterTree(node: TreeNode, query: string): TreeNode {
  if (!query) return node;

  const q = query.toLowerCase();

  function filterRecursive(n: TreeNode): TreeNode | null {
    if (n.type === 'file') {
      return n.name.toLowerCase().includes(q) ? n : null;
    }

    // Folder: recursively filter children
    const matchedChildren: TreeNode[] = [];
    for (const child of n.children) {
      const result = filterRecursive(child);
      if (result) {
        matchedChildren.push(result);
      }
    }

    // Also check folder name itself
    const nameMatches = n.name.toLowerCase().includes(q);

    // Unloaded folder with no name match has no visible children
    if (!n.loaded && !nameMatches) return null;

    // Keep folder if it has matched children or its name matches
    if (matchedChildren.length > 0 || nameMatches) {
      return {
        ...n,
        children: matchedChildren,
        expanded: true, // Force expand to show matches
      };
    }

    return null;
  }

  const result = filterRecursive(node);
  return result ?? { ...node, children: [] };
}

/// 自然排序比较：数字段按数值比较（PPTV9 < PPTV10 < PPTV11），其余按字符。
function naturalCompare(a: string, b: string): number {
  const re = /(\d+|\D+)/g;
  const ax = a.toLowerCase().match(re) || [];
  const bx = b.toLowerCase().match(re) || [];
  let i = 0;
  while (i < ax.length && i < bx.length) {
    const an = ax[i];
    const bn = bx[i];
    const nn = parseInt(an, 10);
    const mm = parseInt(bn, 10);
    if (Number.isNaN(nn) || Number.isNaN(mm)) {
      // 非数字段：按字符
      if (an < bn) return -1;
      if (an > bn) return 1;
    } else {
      if (nn < mm) return -1;
      if (nn > mm) return 1;
    }
    i++;
  }
  return ax.length - bx.length;
}

/// Sort tree children: 文件夹优先；名字模式=自然排序，时间模式=按 mtime 倒序（新的在前）。
export function sortTreeChildren(
  children: { type: 'folder' | 'file'; name: string; mtime?: number }[],
  mode: 'name' | 'time' = 'name'
): void {
  children.sort((a, b) => {
    if (a.type !== b.type) return a.type === 'folder' ? -1 : 1;
    if (mode === 'time') {
      const at = a.mtime ?? 0;
      const bt = b.mtime ?? 0;
      if (at !== bt) return bt - at; // 新的在前
    }
    return naturalCompare(a.name, b.name); // 名字模式 / 时间相同时的自然排序兜底
  });
}

/// 对整棵已加载的树按 mode 重新排序（原地，返回新根节点）。
export function resortTree<T extends { children: T[]; type: 'folder' | 'file'; name: string; mtime?: number }>(
  node: T,
  mode: 'name' | 'time'
): T {
  const children = [...node.children];
  sortTreeChildren(children, mode);
  return { ...node, children: children.map(c => resortTree(c, mode)) };
}