//! Memory import API

export interface ImportSourceRequest {
  source_type: string;
}

export interface ImportSourceResult {
  source_type: string;
  status: string;
  conversation_count: number;
  message_count: number;
  batch_count: number;
  should_continue_import: boolean;
  stop_reason?: string | null;
  batches: ImportBatchResult[];
}

export interface ImportBatchResult {
  batch_index: number;
  conversation_count: number;
  message_count: number;
  l0_recorded_count: number;
  duplicate_count: number;
  failed_count: number;
  source_has_more: boolean;
  memory_wants_more: boolean;
  should_continue_import: boolean;
  stop_reason?: string | null;
}

export interface MemoryIngestResult {
  status: string;
  l0_recorded_count: number;
  duplicate_count: number;
  failed_count: number;
  should_continue_import: boolean;
}

export interface TencentDbSeedResponse {
  sessions_processed: number;
  rounds_processed: number;
  messages_processed: number;
  l0_recorded: number;
  duration_ms: number;
  output_dir: string;
}

export interface CreateImportRunResponse {
  import_run_id: string;
  output_file: string;
  status: string;
  source_count: number;
  conversation_count: number;
  message_count: number;
  batch_count: number;
  started_at: string;
  finished_at: string;
  memory_ingests: MemoryIngestResult[];
  tencentdb_seed?: TencentDbSeedResponse;
  should_continue_import: boolean;
  stop_reason?: string | null;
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
