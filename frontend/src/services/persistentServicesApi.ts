//! Persistent Services API - 常驻服务配置管理

// ============================================================================
// Types
// ============================================================================

/** 服务类型 */
export type PersistentServiceType = 'mcp_stdio' | 'mcp_http' | 'script' | 'chrome' | 'daemon';

/** 服务状态 */
export type ServiceStatus = 'running' | 'stopped' | 'configured';

/** 服务配置 */
export interface PersistentServiceConfig {
  name: string;
  type: PersistentServiceType;
  command?: string;
  args?: string[];
  env?: Record<string, string>;
  path?: string;
  taskId?: string; // 关联的任务 ID
  workdir?: string;
  port?: number;
  url?: string;
  autoStart: boolean;
  description?: string;
  initTimeoutSeconds?: number;
  timeoutSeconds?: number;
}

/** 服务状态响应（包含运行时信息） */
export interface ServiceStatusResponse extends PersistentServiceConfig {
  status: ServiceStatus;
  pid?: number;
  toolContextId?: string;
}

/** 启动服务响应 */
export interface StartServiceResponse {
  success: boolean;
  toolContextId?: string;
  pid?: number;
  error?: string;
}

/** 基础响应 */
export interface BaseResponse {
  success: boolean;
  error?: string;
}

// ============================================================================
// API Functions
// ============================================================================

/** 获取所有常驻服务配置 */
export async function listPersistentServices(): Promise<ServiceStatusResponse[]> {
  const response = await fetch('/api/persistent-services');
  if (!response.ok) {
    throw new Error(`Failed to list persistent services: ${response.statusText}`);
  }
  return response.json();
}

/** 获取单个服务配置 */
export async function getPersistentService(name: string): Promise<ServiceStatusResponse> {
  const response = await fetch(`/api/persistent-services/${encodeURIComponent(name)}`);
  if (!response.ok) {
    if (response.status === 404) {
      throw new Error(`Service '${name}' not found`);
    }
    throw new Error(`Failed to get persistent service: ${response.statusText}`);
  }
  return response.json();
}

/** 添加常驻服务 */
export async function addPersistentService(
  service: PersistentServiceConfig
): Promise<{ success: boolean; name: string; error?: string }> {
  const response = await fetch('/api/persistent-services', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(service),
  });
  if (!response.ok) {
    throw new Error(`Failed to add persistent service: ${response.statusText}`);
  }
  return response.json();
}

/** 更新常驻服务配置 */
export async function updatePersistentService(
  name: string,
  service: Partial<PersistentServiceConfig>
): Promise<BaseResponse> {
  const response = await fetch(`/api/persistent-services/${encodeURIComponent(name)}`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ ...service, name }), // 确保 name 匹配
  });
  if (!response.ok) {
    throw new Error(`Failed to update persistent service: ${response.statusText}`);
  }
  return response.json();
}

/** 删除常驻服务配置 */
export async function deletePersistentService(name: string): Promise<BaseResponse> {
  const response = await fetch(`/api/persistent-services/${encodeURIComponent(name)}`, {
    method: 'DELETE',
  });
  if (!response.ok) {
    throw new Error(`Failed to delete persistent service: ${response.statusText}`);
  }
  return response.json();
}

/** 启动常驻服务 */
export async function startPersistentService(name: string): Promise<StartServiceResponse> {
  const response = await fetch(`/api/persistent-services/${encodeURIComponent(name)}/start`, {
    method: 'POST',
  });
  if (!response.ok) {
    throw new Error(`Failed to start persistent service: ${response.statusText}`);
  }
  return response.json();
}

/** 停止常驻服务 */
export async function stopPersistentService(name: string): Promise<BaseResponse> {
  const response = await fetch(`/api/persistent-services/${encodeURIComponent(name)}/stop`, {
    method: 'POST',
  });
  if (!response.ok) {
    throw new Error(`Failed to stop persistent service: ${response.statusText}`);
  }
  return response.json();
}