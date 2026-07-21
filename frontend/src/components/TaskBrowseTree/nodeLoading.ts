//! Task browse tree node loading utilities

import { tasksBrowse } from '../../services/api';
import type { TreeNode } from './types';
import { sortTreeChildren } from './utils';

/// Load children for a node
export async function loadNodeChildren(
  node: TreeNode,
  setNode: React.Dispatch<React.SetStateAction<TreeNode>>,
  taskId: string,
  isFolderExpanded: (path: string) => boolean,
  sortMode: 'name' | 'time' = 'name'
): Promise<void> {
  if (node.loaded || node.loading) return;

  setNode(prev => ({ ...prev, loading: true }));

  try {
    const result = await tasksBrowse(taskId, node.path || undefined);

    const children: TreeNode[] = [
      ...result.folders.map((f): TreeNode => ({
        name: f.name,
        path: f.path,
        type: 'folder' as const,
        ext: f.ext,
        mtime: f.mtime,
        loaded: false,
        expanded: isFolderExpanded(f.path),
        children: [],
        loading: false,
      })),
      ...result.files.map((f): TreeNode => ({
        name: f.name,
        path: f.path,
        type: 'file' as const,
        ext: f.ext,
        size: f.size,
        is_artifact: f.is_artifact,
        mtime: f.mtime,
        loaded: true,
        expanded: false,
        children: [],
        loading: false,
      })),
    ];

    sortTreeChildren(children, sortMode);

    setNode(prev => ({
      ...prev,
      children,
      loaded: true,
      loading: false,
    }));
  } catch (e) {
    // Don't log "WebSocket disconnected" errors - this is expected when connection closes
    if (!(e instanceof Error && e.message === 'WebSocket disconnected')) {
      console.error('Failed to load:', e);
    }
    setNode(prev => ({ ...prev, loading: false }));
  }
}

/// Build children from browse result
export function buildChildrenFromResult(
  result: { folders: { name: string; path: string; ext?: string; mtime?: number }[]; files: { name: string; path: string; ext?: string; size?: number; is_artifact?: boolean; mtime?: number }[] },
  isFolderExpanded: (path: string) => boolean,
  sortMode: 'name' | 'time' = 'name'
): TreeNode[] {
  const children: TreeNode[] = [
    ...result.folders.map((f): TreeNode => ({
      name: f.name,
      path: f.path,
      type: 'folder' as const,
      ext: f.ext,
      mtime: f.mtime,
      loaded: false,
      expanded: isFolderExpanded(f.path),
      children: [],
      loading: false,
    })),
    ...result.files.map((f): TreeNode => ({
      name: f.name,
      path: f.path,
      type: 'file' as const,
      ext: f.ext,
      size: f.size,
      is_artifact: f.is_artifact,
      mtime: f.mtime,
      loaded: true,
      expanded: false,
      children: [],
      loading: false,
    })),
  ];

  sortTreeChildren(children, sortMode);
  return children;
}

/// Update a specific node in the tree
export function updateNodeInTree(
  rootNode: TreeNode,
  targetPath: string,
  updater: (node: TreeNode) => TreeNode,
  setRootNode: React.Dispatch<React.SetStateAction<TreeNode>>
): void {
  function updateRecursive(node: TreeNode): TreeNode {
    if (node.path === targetPath) {
      return updater(node);
    }
    return {
      ...node,
      children: node.children.map(updateRecursive),
    };
  }
  setRootNode(updateRecursive(rootNode));
}