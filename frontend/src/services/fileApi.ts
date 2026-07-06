//! File API endpoints (HTTP)

export async function fileRead(taskId: string, path: string): Promise<string> {
  const response = await fetch(`/api/files/${taskId}/${path}`);
  if (!response.ok) {
    const error = await response.json().catch(() => ({ message: response.statusText }));
    throw new Error(error.message || `Failed to read file: ${response.statusText}`);
  }
  return response.text();
}

export async function fileWrite(taskId: string, path: string, content: string): Promise<{ success: boolean; size: number }> {
  const response = await fetch(`/api/files/${taskId}/${path}`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: content,
  });
  if (!response.ok) {
    const error = await response.json().catch(() => ({ message: response.statusText }));
    throw new Error(error.message || `Failed to write file: ${response.statusText}`);
  }
  const result = await response.json();
  return { success: result.success, size: result.size };
}

export async function fileWriteWithProgress(
  taskId: string,
  path: string,
  content: string,
  onProgress?: (loaded: number, total: number) => void
): Promise<void> {
  return new Promise((resolve, reject) => {
    const xhr = new XMLHttpRequest();
    xhr.open('PUT', `/api/files/${taskId}/${path}`);
    xhr.setRequestHeader('Content-Type', 'application/json');
    xhr.upload.onprogress = (e) => {
      if (onProgress && e.lengthComputable) onProgress(e.loaded, e.total);
    };
    xhr.onload = () => xhr.status >= 200 && xhr.status < 300 ? resolve() : reject(new Error(xhr.statusText));
    xhr.onerror = () => reject(new Error('Network error'));
    xhr.send(content);
  });
}

export async function fileDelete(taskId: string, path: string): Promise<{ success: boolean }> {
  const response = await fetch(`/api/files/${taskId}/${path}`, {
    method: 'DELETE',
  });
  if (!response.ok) {
    const error = await response.json().catch(() => ({ message: response.statusText }));
    throw new Error(error.message || `Failed to delete file: ${response.statusText}`);
  }
  const result = await response.json();
  return { success: result.success };
}

export async function fileInfo(taskId: string, path: string): Promise<{ size: number; type: string; lastModified: string }> {
  const response = await fetch(`/api/files/${taskId}/${path}`, { method: 'HEAD' });
  if (!response.ok) {
    throw new Error(`Failed to get file info: ${response.statusText}`);
  }
  return {
    size: parseInt(response.headers.get('Content-Length') || '0', 10),
    type: response.headers.get('Content-Type') || 'application/octet-stream',
    lastModified: response.headers.get('Last-Modified') || '',
  };
}

export async function fileCheckExternal(taskId: string, filePath: string): Promise<{
  has_external_change: boolean;
  run_id?: string;
  old_content?: string;
}> {
  const response = await fetch(`/api/tasks/${taskId}/files/${encodeURIComponent(filePath)}/check_external`);
  if (!response.ok) {
    throw new Error(`Failed to check external: ${response.statusText}`);
  }
  return response.json();
}

export async function fileMove(taskId: string, source: string, dest: string): Promise<{ success: boolean; source: string; dest: string }> {
  const response = await fetch(`/api/files/${taskId}/move`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ source, dest }),
  });
  if (!response.ok) {
    const error = await response.json().catch(() => ({ message: response.statusText }));
    throw new Error(error.message || `Failed to move file: ${response.statusText}`);
  }
  return response.json();
}

//! 在系统文件管理器中打开（Reveal in Finder / Explorer / xdg-open）
export async function fileOpenInFileManager(taskId: string, path: string): Promise<{ success: boolean }> {
  const response = await fetch(`/api/files/${taskId}/open_in_file_manager`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ path }),
  });
  if (!response.ok) {
    const error = await response.json().catch(() => ({ message: response.statusText }));
    throw new Error(error.message || `Failed to open in file manager: ${response.statusText}`);
  }
  return response.json();
}

//! 复制文件到系统剪贴板（文件引用，可在 Finder/微信等本地应用粘贴出文件本体）
export async function fileCopyToClipboard(taskId: string, path: string): Promise<{
  success: boolean;
  count?: number;
  fallback?: string;
}> {
  const response = await fetch(`/api/files/${taskId}/copy_to_clipboard`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ path }),
  });
  if (!response.ok) {
    const error = await response.json().catch(() => ({ message: response.statusText }));
    throw new Error(error.message || `Failed to copy file: ${response.statusText}`);
  }
  return response.json();
}

//! 从系统剪贴板粘贴文件/图片到目标目录
export async function filePasteFromClipboard(taskId: string, destDir: string): Promise<{
  success: boolean;
  kind: 'files' | 'image' | 'none';
  pasted?: string[];
  renamed?: string[];
  errors?: string[];
}> {
  const response = await fetch(`/api/files/${taskId}/paste_from_clipboard`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ dest_dir: destDir }),
  });
  if (!response.ok) {
    const error = await response.json().catch(() => ({ message: response.statusText }));
    throw new Error(error.message || `Failed to paste: ${response.statusText}`);
  }
  return response.json();
}