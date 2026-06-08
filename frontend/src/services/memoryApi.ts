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

export type MemoryMarkdownView = 'domain' | 'profile';

export interface MemoryMarkdownFileInfo {
  file_id: string;
  view: MemoryMarkdownView;
  title: string;
  updated_at: string;
  version: string;
  summary?: string;
  heat?: number;
}

export interface ListMemoryMarkdownFilesResponse {
  files: MemoryMarkdownFileInfo[];
}

export interface MemoryMarkdownFileDetail extends MemoryMarkdownFileInfo {
  content: string;
  created_at?: string;
  scene_navigation?: string;
}

export interface UpdateMemoryMarkdownFileRequest {
  expected_version: string;
  content: string;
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

export async function listMemoryMarkdownFiles(
  view: MemoryMarkdownView,
): Promise<ListMemoryMarkdownFilesResponse> {
  const res = await fetch(`/api/memory/markdown-files?view=${encodeURIComponent(view)}`);
  const data: ApiResponse<ListMemoryMarkdownFilesResponse> = await res.json();

  if (!data.success || !data.payload) {
    throw new Error(data.error?.message || 'Failed to list memory markdown files');
  }

  return data.payload;
}

export async function getMemoryMarkdownFile(
  fileId: string,
): Promise<MemoryMarkdownFileDetail> {
  const res = await fetch(`/api/memory/markdown-files/${encodeURIComponent(fileId)}`);
  const data: ApiResponse<MemoryMarkdownFileDetail> = await res.json();

  if (!data.success || !data.payload) {
    throw new Error(data.error?.message || 'Failed to read memory markdown file');
  }

  return data.payload;
}

export async function updateMemoryMarkdownFile(
  fileId: string,
  request: UpdateMemoryMarkdownFileRequest,
): Promise<MemoryMarkdownFileDetail> {
  const res = await fetch(`/api/memory/markdown-files/${encodeURIComponent(fileId)}`, {
    method: 'PATCH',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(request),
  });
  const data: ApiResponse<MemoryMarkdownFileDetail> = await res.json();

  if (!data.success || !data.payload) {
    throw new Error(data.error?.message || 'Failed to update memory markdown file');
  }

  return data.payload;
}
