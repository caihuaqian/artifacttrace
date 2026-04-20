//! Stats slice - manages token statistics and history stats

import type { StateCreator } from 'zustand';
import type { TaskChannelStore, CompactProgress } from './types';
import { DEFAULT_TASK_STATE } from './types';

//! Stats slice actions
export interface StatsSlice {
  updateHistoryStats: (taskId: string, stats: {
    historySummaryTokens: number;
    historyMessagesTokens: number;
    hasSummary: boolean;
    recentMessagesCount: number;
  }) => void;
  setCompactProgress: (taskId: string, progress: CompactProgress | undefined) => void;
  setTaskTokens: (taskId: string, inputTokens: number, outputTokens: number) => void;
  addTaskTokens: (taskId: string, inputTokens: number, outputTokens: number) => void;
}

//! Create stats slice
export const createStatsSlice: StateCreator<TaskChannelStore, [], [], StatsSlice> = (set) => ({
  updateHistoryStats: (taskId, stats) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || DEFAULT_TASK_STATE;
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            historyStats: {
              ...taskState.historyStats,
              ...stats,
              compactProgress: undefined, // Stats updated means compact completed
            },
          },
        },
      };
    });
  },

  setCompactProgress: (taskId, progress) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || DEFAULT_TASK_STATE;
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            historyStats: {
              ...taskState.historyStats,
              compactProgress: progress,
            },
          },
        },
      };
    });
  },

  setTaskTokens: (taskId, inputTokens, outputTokens) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || DEFAULT_TASK_STATE;
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            totalInputTokens: inputTokens,
            totalOutputTokens: outputTokens,
          },
        },
      };
    });
  },

  addTaskTokens: (taskId, inputTokens, outputTokens) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) return state;
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            totalInputTokens: taskState.totalInputTokens + inputTokens,
            totalOutputTokens: taskState.totalOutputTokens + outputTokens,
            completedRunCount: taskState.completedRunCount + 1,
          },
        },
      };
    });
  },
});