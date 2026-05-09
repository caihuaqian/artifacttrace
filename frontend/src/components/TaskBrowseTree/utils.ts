//! Task browse tree utilities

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
/// Previewable: image, pdf, spreadsheet (xls/xlsx)
export function isViewableFile(ext?: string): boolean {
  if (!ext) return true; // No extension, treat as text
  const extLower = ext.toLowerCase();

  // Image types (viewable in ImagePreviewTab)
  const imageExts = new Set(['png', 'jpg', 'jpeg', 'gif', 'svg', 'webp', 'ico', 'bmp']);
  if (imageExts.has(extLower)) return true;

  // Document types (viewable in DocumentPreviewTab)
  const documentExts = new Set(['pdf']);
  if (documentExts.has(extLower)) return true;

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

/// Sort tree children: folders first, then files, alphabetically
export function sortTreeChildren(children: { type: 'folder' | 'file'; name: string }[]): void {
  children.sort((a, b) => {
    if (a.type !== b.type) return a.type === 'folder' ? -1 : 1;
    return a.name.localeCompare(b.name);
  });
}