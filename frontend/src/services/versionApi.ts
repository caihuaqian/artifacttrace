//! File Version API endpoints (HTTP)

export interface FileVersion {
  blob_id: string;
  run_id: string;
  type?: string; //! "baseline", "patch", "run_complete"
  timestamp: number;
  timestamp_str: string;
  user_message?: string;
}

export interface FileVersionContent {
  blob_id: string;
  run_id: string;
  type?: string;
  content: string;
  timestamp: number;
}

export async function fileVersionsList(taskId: string, filePath: string): Promise<FileVersion[]> {
  const response = await fetch(`/api/tasks/${taskId}/files/${encodeURIComponent(filePath)}/versions`);
  if (!response.ok) {
    throw new Error(`Failed to get versions: ${response.statusText}`);
  }
  const data = await response.json();
  return data.versions || [];
}

export async function fileVersionGet(taskId: string, filePath: string, blobId: string): Promise<FileVersionContent> {
  const response = await fetch(`/api/tasks/${taskId}/files/${encodeURIComponent(filePath)}/versions/${encodeURIComponent(blobId)}`);
  if (!response.ok) {
    throw new Error(`Failed to get version content: ${response.statusText}`);
  }
  return response.json();
}

export async function fileVersionRestore(taskId: string, filePath: string, runId: string): Promise<{ success: boolean; message: string }> {
  const response = await fetch(`/api/tasks/${taskId}/files/${encodeURIComponent(filePath)}/restore/${encodeURIComponent(runId)}`, {
    method: 'POST',
  });
  if (!response.ok) {
    throw new Error(`Failed to restore version: ${response.statusText}`);
  }
  return response.json();
}

export async function fileVersionDelete(taskId: string, filePath: string, blobId: string): Promise<{ success: boolean; message: string }> {
  const response = await fetch(`/api/tasks/${taskId}/files/${encodeURIComponent(filePath)}/versions/${encodeURIComponent(blobId)}`, {
    method: 'DELETE',
  });
  if (!response.ok) {
    throw new Error(`Failed to delete version: ${response.statusText}`);
  }
  return response.json();
}