//! Memory import API

export interface ImportSourceRequest {
  source_type: string;
}

export interface ImportSourceResult {
  source_type: string;
  status: string;
  conversation_count: number;
  message_count: number;
}

export interface CreateImportRunResponse {
  import_run_id: string;
  output_file: string;
  status: string;
  source_count: number;
  conversation_count: number;
  message_count: number;
  started_at: string;
  finished_at: string;
  sources: ImportSourceResult[];
}

export interface ApiResponse<T> {
  success: boolean;
  payload: T | null;
  error: { code: string; message: string } | null;
  timestamp: number;
}

export async function createImportRun(sources: ImportSourceRequest[]): Promise<CreateImportRunResponse> {
  const res = await fetch('/api/memory/import-runs', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ sources }),
  });

  const data: ApiResponse<CreateImportRunResponse> = await res.json();

  if (!data.success || !data.payload) {
    throw new Error(data.error?.message || 'Import failed');
  }

  return data.payload;
}
