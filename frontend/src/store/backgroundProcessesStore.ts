//! 全局后台进程 store（跨 task，防泄露总览）
//!
//! tools.list_running（无 filter）返回所有 task 的 running tool_context
//! （含 external terminal + shell 工具 + persistent 服务）。供 Sider 底部
//! BackgroundProcessesButton 显示全局后台进程列表。

import { create } from 'zustand';
import { toolsListRunning, toolsCancel, type BackgroundToolStatusInfo } from '../services/runApi';

interface BackgroundProcessesState {
  /// 全局 running tool_context 列表
  processes: BackgroundToolStatusInfo[];
  /// 拉取（无 filter = 全局）
  fetch: () => Promise<void>;
  /// kill 某进程（toolsCancel）后自动刷新
  kill: (toolContextId: string) => Promise<void>;
}

export const useBackgroundProcessesStore = create<BackgroundProcessesState>((set, get) => ({
  processes: [],
  fetch: async () => {
    try {
      const result = await toolsListRunning();
      set({ processes: result.tools || [] });
    } catch (e) {
      // WebSocket 断开是正常的，不打日志
      if (!(e instanceof Error && e.message === 'WebSocket disconnected')) {
        console.error('fetch background processes failed:', e);
      }
    }
  },
  kill: async (toolContextId: string) => {
    try {
      await toolsCancel(toolContextId, true);
      await get().fetch();
    } catch (e) {
      console.error('kill background process failed:', e);
    }
  },
}));
