//! Default Agent Store
//!
//! Stores the default agent ID in localStorage
//! Used to determine which agent receives messages when no @mention is specified

import { create } from 'zustand';
import { persist } from 'zustand/middleware';

interface DefaultAgentState {
  /// Default agent ID (stored in localStorage) —— 全局默认（AgentsSettings 手动设置）
  defaultAgentId: string | null;
  /// 每个 task 独立的默认智能体（群聊里 @ 的第一个智能体自动记录）
  /// taskId -> agentId
  taskDefaults: Record<string, string>;
  /// Set the global default agent
  setDefaultAgent: (agentId: string | null) => void;
  /// Clear the global default agent
  clearDefaultAgent: () => void;
  /// 设置某 task 的默认智能体（@ 自动记录）
  setTaskDefault: (taskId: string, agentId: string) => void;
  /// 清除某 task 的默认智能体
  clearTaskDefault: (taskId: string) => void;
}

const STORAGE_KEY = 'artifacttrace-default-agent';

export const useDefaultAgentStore = create<DefaultAgentState>()(
  persist(
    (set, get) => ({
      defaultAgentId: null,
      taskDefaults: {},
      setDefaultAgent: (agentId) => set({ defaultAgentId: agentId }),
      clearDefaultAgent: () => set({ defaultAgentId: null }),
      setTaskDefault: (taskId, agentId) =>
        set({ taskDefaults: { ...get().taskDefaults, [taskId]: agentId } }),
      clearTaskDefault: (taskId) =>
        set({
          taskDefaults: Object.fromEntries(
            Object.entries(get().taskDefaults).filter(([k]) => k !== taskId)
          ),
        }),
    }),
    {
      name: STORAGE_KEY,
    }
  )
);