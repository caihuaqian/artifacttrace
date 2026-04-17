//! Artifact API endpoints

import { getWsClient } from './ws';
import type { WsMessage } from './ws';

//! Task-level artifacts
export async function artifactsList(taskId: string): Promise<string[]> {
  const response: WsMessage = await getWsClient().send('artifacts.list', { task_id: taskId });
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { artifacts: string[] };
    return payload.artifacts || [];
  }
  return [];
}

export async function artifactsMark(taskId: string, path: string): Promise<{ marked: boolean; path: string }> {
  const response: WsMessage = await getWsClient().send('artifacts.mark', { task_id: taskId, path });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as { marked: boolean; path: string };
  }
  throw new Error('Invalid response');
}

export async function artifactsUnmark(taskId: string, path: string): Promise<{ unmarked: boolean; path: string }> {
  const response: WsMessage = await getWsClient().send('artifacts.unmark', { task_id: taskId, path });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as { unmarked: boolean; path: string };
  }
  throw new Error('Invalid response');
}

//! Global artifacts (cross-workspace)
export interface ArtifactRecord {
  id: string;
  path: string;
  name: string;
  ext?: string;
  task_id?: string;
  role: string;
  size?: number;
  created_at?: number;
  updated_at?: number;
  is_deleted: boolean;
}

export interface RunRecord {
  run_id: string;
  task_id: string;
  agent_id?: string;
  status: string;
  started_at?: number;
  finished_at?: number;
}

export interface ArtifactsGlobalListParams {
  task_id?: string;
  ext?: string;
  role?: string;
  search?: string;
  offset?: number;
  limit?: number;
}

export interface ArtifactsGlobalListResponse {
  artifacts: ArtifactRecord[];
  total: number;
  offset: number;
  limit: number;
}

export async function artifactsGlobalList(params: ArtifactsGlobalListParams = {}): Promise<ArtifactsGlobalListResponse> {
  const response: WsMessage = await getWsClient().send('artifacts.global_list', params);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as ArtifactsGlobalListResponse;
  }
  throw new Error('Invalid response');
}

export async function artifactsSearch(query: string, taskId?: string, offset = 0, limit = 50): Promise<ArtifactsGlobalListResponse> {
  const response: WsMessage = await getWsClient().send('artifacts.search', { query, task_id: taskId, offset, limit });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as ArtifactsGlobalListResponse;
  }
  throw new Error('Invalid response');
}

export async function artifactsGet(artifactId: string): Promise<ArtifactRecord> {
  const response: WsMessage = await getWsClient().send('artifacts.get', { artifact_id: artifactId });
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { artifact: ArtifactRecord };
    return payload.artifact;
  }
  throw new Error('Invalid response');
}

export interface ArtifactsTraceResponse {
  artifact_id: string;
  produced_by: RunRecord[];
  used_by: RunRecord[];
}

export async function artifactsTrace(artifactId: string): Promise<ArtifactsTraceResponse> {
  const response: WsMessage = await getWsClient().send('artifacts.trace', { artifact_id: artifactId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as ArtifactsTraceResponse;
  }
  throw new Error('Invalid response');
}

export interface ArtifactsReindexResponse {
  success: boolean;
  stats: {
    runs_count: number;
    artifacts_count: number;
    relations_count: number;
  };
  duration_ms: number;
}

export async function artifactsReindex(force = false): Promise<ArtifactsReindexResponse> {
  const response: WsMessage = await getWsClient().send('artifacts.reindex', { force });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as ArtifactsReindexResponse;
  }
  throw new Error('Invalid response');
}

export interface ArtifactsFiltersResponse {
  task_ids: string[];
  extensions: string[];
  roles: string[];
}

export async function artifactsFilters(): Promise<ArtifactsFiltersResponse> {
  const response: WsMessage = await getWsClient().send('artifacts.filters', {});
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as ArtifactsFiltersResponse;
  }
  throw new Error('Invalid response');
}

//! Debug endpoints
export interface ArtifactsInitIndexResponse {
  status: 'completed' | 'indexing';
  stats?: {
    runs_count: number;
    artifacts_count: number;
    relations_count: number;
  };
  duration_ms?: number;
  db_path?: string;
  message?: string;
}

export async function artifactsInitIndex(): Promise<ArtifactsInitIndexResponse> {
  const response: WsMessage = await getWsClient().send('artifacts.init_index', {});
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as ArtifactsInitIndexResponse;
  }
  throw new Error('Invalid response');
}

export interface ArtifactsIndexStatusResponse {
  status: 'not_indexed' | 'indexing' | 'indexed' | 'error';
  error?: string;
  stats?: {
    artifacts_count: number;
    tasks_count: number;
  };
  db_path?: string;
}

export async function artifactsIndexStatus(): Promise<ArtifactsIndexStatusResponse> {
  const response: WsMessage = await getWsClient().send('artifacts.index_status', {});
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as ArtifactsIndexStatusResponse;
  }
  throw new Error('Invalid response');
}