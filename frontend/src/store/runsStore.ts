//! Runs state store - 全局状态管理
//!
//! 使用 taskId+agentId 作为 key，管理每个 runs 的状态
//! 支持缓存已加载的 runs，切换时丝滑加载

import { create } from 'zustand';
import type { ChatMessage } from '../components/MessageBubble';

/// Runs state for a specific taskId+agentId
export interface RunsState {
  /// 消息列表
  messages: ChatMessage[];
  /// 是否正在运行
  isRunning: boolean;
  /// 当前运行的 run_id
  currentRunId: string | null;
  /// 是否已加载历史
  historyLoaded: boolean;
}

/// 全局 store
interface RunsStore {
  /// (taskId+agentId) -> RunsState
  runsStates: Record<string, RunsState>;

  /// 获取 runs state (返回引用，用于 zustand selector)
  getRunsState: (taskId: string, agentId: string) => RunsState;

  /// 设置消息
  setMessages: (taskId: string, agentId: string, messages: ChatMessage[]) => void;

  /// 添加消息
  addMessage: (taskId: string, agentId: string, message: ChatMessage) => void;

  /// 更新最后一条消息
  updateLastMessage: (taskId: string, agentId: string, messageId: string, updater: (msg: ChatMessage) => ChatMessage) => void;

  /// 设置运行状态
  setRunning: (taskId: string, agentId: string, isRunning: boolean, runId: string | null) => void;

  /// 清空消息
  clearMessages: (taskId: string, agentId: string) => void;

  /// 设置历史已加载
  setHistoryLoaded: (taskId: string, agentId: string, loaded: boolean) => void;
}

/// 生成 key
function makeKey(taskId: string, agentId: string): string {
  return `${taskId}::${agentId}`;
}

/// 默认 state (单例，避免每次创建新对象)
const DEFAULT_STATE: RunsState = {
  messages: [],
  isRunning: false,
  currentRunId: null,
  historyLoaded: false,
};

export const useRunsStore = create<RunsStore>((set, get) => ({
  runsStates: {},

  getRunsState: (taskId: string, agentId: string): RunsState => {
    const key = makeKey(taskId, agentId);
    const state = get().runsStates[key];
    // 返回已存在的 state 或默认 state（单例）
    return state || DEFAULT_STATE;
  },

  setMessages: (taskId: string, agentId: string, messages: ChatMessage[]) => {
    const key = makeKey(taskId, agentId);
    set((state) => {
      const existing = state.runsStates[key];
      return {
        runsStates: {
          ...state.runsStates,
          [key]: { ...(existing || DEFAULT_STATE), messages },
        },
      };
    });
  },

  addMessage: (taskId: string, agentId: string, message: ChatMessage) => {
    const key = makeKey(taskId, agentId);
    set((state) => {
      const existing = state.runsStates[key] || DEFAULT_STATE;
      return {
        runsStates: {
          ...state.runsStates,
          [key]: {
            ...existing,
            messages: [...existing.messages, message],
          },
        },
      };
    });
  },

  updateLastMessage: (taskId: string, agentId: string, messageId: string, updater: (msg: ChatMessage) => ChatMessage) => {
    const key = makeKey(taskId, agentId);
    set((state) => {
      const existing = state.runsStates[key];
      if (!existing) return state;

      const messages = [...existing.messages];
      const lastIdx = messages.length - 1;
      if (lastIdx >= 0 && messages[lastIdx].id === messageId) {
        messages[lastIdx] = updater(messages[lastIdx]);
        return {
          runsStates: {
            ...state.runsStates,
            [key]: { ...existing, messages },
          },
        };
      }
      return state;
    });
  },

  setRunning: (taskId: string, agentId: string, isRunning: boolean, runId: string | null) => {
    const key = makeKey(taskId, agentId);
    set((state) => {
      const existing = state.runsStates[key] || DEFAULT_STATE;
      return {
        runsStates: {
          ...state.runsStates,
          [key]: { ...existing, isRunning, currentRunId: runId },
        },
      };
    });
  },

  clearMessages: (taskId: string, agentId: string) => {
    const key = makeKey(taskId, agentId);
    set((state) => {
      const existing = state.runsStates[key];
      if (!existing) return state;
      return {
        runsStates: {
          ...state.runsStates,
          [key]: { ...existing, messages: [], historyLoaded: false },
        },
      };
    });
  },

  setHistoryLoaded: (taskId: string, agentId: string, loaded: boolean) => {
    const key = makeKey(taskId, agentId);
    set((state) => {
      const existing = state.runsStates[key] || DEFAULT_STATE;
      return {
        runsStates: {
          ...state.runsStates,
          [key]: { ...existing, historyLoaded: loaded },
        },
      };
    });
  },
}));