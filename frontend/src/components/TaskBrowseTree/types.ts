//! Task browse tree types

/// Drag item type for react-dnd
export const DRAG_TYPE = 'TREE_NODE';

/// Drag item data
export interface DragItem {
  type: typeof DRAG_TYPE;
  node: TreeNode;
  taskId: string;
}

/// Tree node data structure
export interface TreeNode {
  name: string;
  path: string;
  type: 'folder' | 'file';
  ext?: string;
  size?: number;
  is_artifact?: boolean;
  /// 修改时间（ms，用于"按时间排序"）
  mtime?: number;
  /// For folders: children loaded?
  loaded: boolean;
  /// For folders: is expanded? (local cache, actual state in store)
  expanded: boolean;
  /// Children nodes
  children: TreeNode[];
  /// Loading state
  loading: boolean;
}

/// 文件树排序模式
export type TreeSortMode = 'name' | 'time';

export interface TaskBrowseTreeProps {
  taskId: string;
  selectedFilePath: string | null;
  onFileSelect: (path: string) => void;
  onArtifactChange?: () => void;
  /// 刷新 key，变化时触发重新加载
  refreshKey?: number;
}

/// Tree node view component props
export interface TreeNodeViewProps {
  node: TreeNode;
  taskId: string;
  selectedFilePath: string | null;
  onFileSelect: (path: string) => void;
  /// Update a node at the given path
  onUpdateNode: (targetPath: string, updater: (node: TreeNode) => TreeNode) => void;
  onArtifactChange?: () => void;
  level: number;
  /// Is this the last child in its parent's children list? (for indent guide)
  isLastChild?: boolean;
  /// Translation function
  t: (key: string, options?: any) => string;
  /// 当前排序模式（透传给子目录加载）
  sortMode: TreeSortMode;
}