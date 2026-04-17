//! Task browse tree utilities

/// Check if file extension is editable (not binary)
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

/// Format file size
export function formatSize(size?: number): string {
  if (!size) return '';
  if (size < 1024) return `${size} B`;
  if (size < 1024 * 1024) return `${(size / 1024).toFixed(1)} KB`;
  return `${(size / (1024 * 1024)).toFixed(1)} MB`;
}

/// Sort tree children: folders first, then files, alphabetically
export function sortTreeChildren(children: { type: 'folder' | 'file'; name: string }[]): void {
  children.sort((a, b) => {
    if (a.type !== b.type) return a.type === 'folder' ? -1 : 1;
    return a.name.localeCompare(b.name);
  });
}