//! Chrome 浏览器管理 Store
//!
//! 管理 Chrome/Chromium 的启动、停止、状态检测
//! 以及 Playwright 依赖状态

import { create } from 'zustand';

// ==================== 类型定义 ====================

export interface ChromeStatus {
  isRunning: boolean;
  port: number;
  pid?: number;
  version?: string;
  startedAt?: number;
}

export interface PlaywrightStatus {
  installed: boolean;
  version?: string;
  browsersInstalled: string[];
  needsInstall: boolean;
}

export interface ChromeConfig {
  executablePath: string;
  remoteDebuggingPort: number;
  userDataDir: string;
}

interface ChromeState {
  // Chrome 状态
  chromePath: string | null;
  alternativePaths: string[];
  isChromeRunning: boolean;
  chromePort: number;
  chromePid: number | null;
  chromeVersion: string | null;

  // Playwright 状态
  playwrightStatus: PlaywrightStatus;

  // UI 状态
  isLoading: boolean;
  isStarting: boolean;
  isStopping: boolean;
  error: string | null;

  // 配置
  config: ChromeConfig;

  // Actions
  detectChrome: () => Promise<void>;
  setChromePath: (path: string) => void;
  startChrome: (port?: number) => Promise<void>;
  stopChrome: () => Promise<void>;
  checkChromeStatus: () => Promise<void>;
  checkPlaywrightStatus: () => Promise<void>;
  clearError: () => void;
}

// ==================== 默认配置 ====================

const DEFAULT_PORT = 9222;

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

export const useChromeStore = create<ChromeState>((set, get) => ({
  // 初始状态
  chromePath: null,
  alternativePaths: [],
  isChromeRunning: false,
  chromePort: DEFAULT_PORT,
  chromePid: null,
  chromeVersion: null,

  playwrightStatus: {
    installed: false,
    browsersInstalled: [],
    needsInstall: true,
  },

  isLoading: false,
  isStarting: false,
  isStopping: false,
  error: null,

  config: {
    executablePath: '',
    remoteDebuggingPort: DEFAULT_PORT,
    userDataDir: '',
  },

  // 检测 Chrome 路径
  detectChrome: async () => {
    set({ isLoading: true, error: null });
    try {
      const result = await apiGet<{ path: string | null; alternatives: string[] }>('/api/chrome/detect');
      set({
        chromePath: result.path,
        alternativePaths: result.alternatives,
        config: {
          ...get().config,
          executablePath: result.path || '',
        },
      });
    } catch (e) {
      set({ error: `检测 Chrome 失败: ${e}` });
    } finally {
      set({ isLoading: false });
    }
  },

  // 设置 Chrome 路径
  setChromePath: (path: string) => {
    set({
      chromePath: path,
      config: {
        ...get().config,
        executablePath: path,
      },
    });
  },

  // 启动 Chrome
  startChrome: async (port?: number) => {
    const state = get();
    if (!state.chromePath) {
      set({ error: '请先选择 Chrome 可执行路径' });
      return;
    }

    set({ isStarting: true, error: null });
    try {
      const result = await apiPost<{ success: boolean; pid?: number; error?: string }>(
        '/api/chrome/start',
        {
          executablePath: state.chromePath,
          port: port || DEFAULT_PORT,
        }
      );

      if (result.success) {
        set({
          isChromeRunning: true,
          chromePid: result.pid || null,
          chromePort: port || DEFAULT_PORT,
        });
      } else {
        set({ error: result.error || '启动失败' });
      }
    } catch (e) {
      set({ error: `启动 Chrome 失败: ${e}` });
    } finally {
      set({ isStarting: false });
    }
  },

  // 停止 Chrome
  stopChrome: async () => {
    set({ isStopping: true, error: null });
    try {
      const result = await apiPost<{ success: boolean; error?: string }>('/api/chrome/stop');
      if (result.success) {
        set({
          isChromeRunning: false,
          chromePid: null,
        });
      } else {
        set({ error: result.error || '停止失败' });
      }
    } catch (e) {
      set({ error: `停止 Chrome 失败: ${e}` });
    } finally {
      set({ isStopping: false });
    }
  },

  // 检查 Chrome 状态
  checkChromeStatus: async () => {
    try {
      const result = await apiGet<ChromeStatus>('/api/chrome/status');
      set({
        isChromeRunning: result.isRunning,
        chromePort: result.port,
        chromePid: result.pid,
        chromeVersion: result.version,
      });
    } catch (e) {
      // 静默失败，不影响 UI
      console.error('Failed to check Chrome status:', e);
    }
  },

  // 检查 Playwright 状态
  checkPlaywrightStatus: async () => {
    try {
      const result = await apiGet<PlaywrightStatus>('/api/playwright/status');
      set({ playwrightStatus: result });
    } catch (e) {
      console.error('Failed to check Playwright status:', e);
    }
  },

  // 清除错误
  clearError: () => set({ error: null }),
}));