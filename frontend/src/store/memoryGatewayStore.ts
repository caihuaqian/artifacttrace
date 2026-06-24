//! Memory Gateway 管理 Store
//!
//! 管理 Memory Gateway (TencentDB-Agent-Memory) 的启动、停止、状态检测

import { create } from 'zustand';

// ==================== 类型定义 ====================

export interface MemoryGatewayStatus {
  available: boolean;
  isRunning: boolean;
  port: number;
  host: string;
  gatewayUrl: string;
  healthStatus?: string;
}

export interface MemoryGatewayConfig {
  port: number;
  host: string;
}

interface MemoryGatewayState {
  // Gateway 状态
  available: boolean;
  isRunning: boolean;
  port: number;
  host: string;
  gatewayUrl: string;
  healthStatus: string | null;

  // UI 状态
  isLoading: boolean;
  isStarting: boolean;
  isStopping: boolean;
  isRestarting: boolean;
  error: string | null;

  // Actions
  checkStatus: () => Promise<void>;
  testConnection: (url: string) => Promise<{ success: boolean; healthStatus?: string; error?: string }>;
  startGateway: (port?: number) => Promise<void>;
  stopGateway: () => Promise<void>;
  restartGateway: () => Promise<void>;
  clearError: () => void;
}

// ==================== 默认配置 ====================

const DEFAULT_PORT = 8867;
const DEFAULT_HOST = '127.0.0.1';

// ==================== API 函数 ====================

async function apiGet<T>(path: string): Promise<T> {
  const response = await fetch(path);
  if (!response.ok) {
    throw new Error(`API error: ${response.status}`);
  }
  return response.json();
}

async function apiPost<T>(path: string, body?: object): Promise<T> {
  const response = await fetch(path, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: body ? JSON.stringify(body) : undefined,
  });
  if (!response.ok) {
    const error = await response.json().catch(() => ({ message: 'Unknown error' }));
    throw new Error(error.message || `API error: ${response.status}`);
  }
  return response.json();
}

// ==================== Store ====================

export const useMemoryGatewayStore = create<MemoryGatewayState>((set) => ({
  // 初始状态
  available: false,
  isRunning: false,
  port: DEFAULT_PORT,
  host: DEFAULT_HOST,
  gatewayUrl: `http://${DEFAULT_HOST}:${DEFAULT_PORT}`,
  healthStatus: null,

  isLoading: false,
  isStarting: false,
  isStopping: false,
  isRestarting: false,
  error: null,

  // 检查状态
  checkStatus: async () => {
    set({ isLoading: true, error: null });
    try {
      const result = await apiGet<MemoryGatewayStatus>('/api/memory-gateway/status');
      set({
        available: result.available,
        isRunning: result.isRunning,
        port: result.port,
        host: result.host,
        gatewayUrl: result.gatewayUrl,
        healthStatus: result.healthStatus || null,
        isLoading: false,
      });
    } catch (e) {
      set({
        error: `获取状态失败: ${e}`,
        isLoading: false,
      });
    }
  },

  // 测试连接（通过后端代理，避免跨域）
  testConnection: async (url: string) => {
    try {
      const result = await apiPost<{ success: boolean; healthStatus?: string; error?: string }>(
        '/api/memory-gateway/test',
        { url }
      );
      return result;
    } catch (e) {
      return { success: false, error: String(e) };
    }
  },

  // 启动 Gateway
  startGateway: async (port?: number) => {
    set({ isStarting: true, error: null });
    try {
      const body = port ? { port } : undefined;
      const result = await apiPost<{ success: boolean; gatewayUrl?: string; error?: string }>(
        '/api/memory-gateway/start',
        body
      );

      if (result.success) {
        set({
          isRunning: true,
          gatewayUrl: result.gatewayUrl || '',
          port: port || DEFAULT_PORT,
          isStarting: false,
        });
      } else {
        set({
          error: result.error || '启动失败',
          isStarting: false,
        });
      }
    } catch (e) {
      set({
        error: `启动 Memory Gateway 失败: ${e}`,
        isStarting: false,
      });
    }
  },

  // 停止 Gateway
  stopGateway: async () => {
    set({ isStopping: true, error: null });
    try {
      const result = await apiPost<{ success: boolean; error?: string }>(
        '/api/memory-gateway/stop'
      );

      if (result.success) {
        set({
          isRunning: false,
          healthStatus: null,
          isStopping: false,
        });
      } else {
        set({
          error: result.error || '停止失败',
          isStopping: false,
        });
      }
    } catch (e) {
      set({
        error: `停止 Memory Gateway 失败: ${e}`,
        isStopping: false,
      });
    }
  },

  // 重启 Gateway
  restartGateway: async () => {
    set({ isRestarting: true, error: null });
    try {
      const result = await apiPost<{ success: boolean; gatewayUrl?: string; error?: string }>(
        '/api/memory-gateway/restart'
      );

      if (result.success) {
        set({
          isRunning: true,
          gatewayUrl: result.gatewayUrl || '',
          isRestarting: false,
        });
      } else {
        set({
          error: result.error || '重启失败',
          isRestarting: false,
        });
      }
    } catch (e) {
      set({
        error: `重启 Memory Gateway 失败: ${e}`,
        isRestarting: false,
      });
    }
  },

  // 清除错误
  clearError: () => set({ error: null }),
}));