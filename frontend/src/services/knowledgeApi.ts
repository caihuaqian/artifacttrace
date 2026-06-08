//! Knowledge API - 知识库同步接口
//!
//! 同步 artifacts 到 OPL 知识库

const API_BASE = '';

/// 知识库信息
export interface KnowledgeInfo {
  id: string;
  name: string;
  description?: string;
  created_at?: number;
}

/// 知识库列表响应
export interface KnowledgeListResponse {
  success: boolean;
  error?: string;
  items: KnowledgeInfo[];
  total: number;
}

/// 知识库同步状态
export interface KnowledgeStatusResponse {
  success: boolean;
  error?: string;
  has_web_token: boolean;
  knowledge_id?: string;
  knowledge_name?: string;
  last_sync_at?: string;
  total_artifacts: number;
  synced_count: number;
  pending_count: number;
  updated_count: number;
  artifacts: ArtifactSyncStatus[];
}

/// 单个 artifact 同步状态
export interface ArtifactSyncStatus {
  path: string;
  synced: boolean;
  needs_update: boolean;
  synced_at?: string;
  local_hash?: string;
  remote_hash?: string;
}

/// 同步请求
export interface KnowledgeSyncRequest {
  knowledge_id?: string;  // 目标知识库 ID
  files?: string[];  // 可选：指定要同步的文件
}

/// 同步响应
export interface KnowledgeSyncResponse {
  success: boolean;
  error?: string;
  knowledge_id: string;
  synced_files: SyncedFile[];
  skipped_files: string[];
  failed_files: FailedFile[];
  synced_at: string;
}

/// 已同步文件
export interface SyncedFile {
  path: string;
  file_id: string;
  size?: number;
}

/// 同步失败的文件
export interface FailedFile {
  path: string;
  error: string;
}

/// 刷新 token 响应
export interface RefreshTokenResponse {
  success: boolean;
  error?: string;
  web_token?: string;
  message?: string;
}

/// GET /api/knowledge/status - 获取同步状态
export async function knowledgeStatus(): Promise<KnowledgeStatusResponse> {
  const response = await fetch(`${API_BASE}/api/knowledge/status`);
  return response.json();
}

/// GET /api/knowledge/list - 获取知识库列表（从 OPL API）
export async function knowledgeList(): Promise<KnowledgeListResponse> {
  const response = await fetch(`${API_BASE}/api/knowledge/list`);
  return response.json();
}

/// POST /api/knowledge/sync - 执行同步
export async function knowledgeSync(params?: KnowledgeSyncRequest): Promise<KnowledgeSyncResponse> {
  const response = await fetch(`${API_BASE}/api/knowledge/sync`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(params || {}),
  });
  return response.json();
}

/// POST /api/knowledge/refresh_token - 刷新 web_token
export async function knowledgeRefreshToken(): Promise<RefreshTokenResponse> {
  const response = await fetch(`${API_BASE}/api/knowledge/refresh_token`, {
    method: 'POST',
  });
  return response.json();
}