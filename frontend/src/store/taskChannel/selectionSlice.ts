//! Selection slice - manages run/activity selection and state queries

import type { StateCreator } from 'zustand';
import type { TaskChannelStore } from './types';

//! Selection slice actions
export interface SelectionSlice {
  setSelectedRun: (taskId: string, runId: string | undefined) => void;
  removeRun: (taskId: string, runId: string) => void;
  clearTaskState: (taskId: string) => void;
  isRunning: (taskId: string) => boolean;
  isAgentRunning: (taskId: string, agentId: string) => boolean;
  getRunningAgentIds: (taskId: string) => string[];
  getActiveAgentCount: (taskId: string) => number;
}

//! Create selection slice
export const createSelectionSlice: StateCreator<TaskChannelStore, [], [], SelectionSlice> = (set, get) => ({
  setSelectedRun: (taskId, runId) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) return state;

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: { ...taskState, selectedRunId: runId },
        },
      };
    });
  },

  removeRun: (taskId, runId) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState || !taskState.runs[runId]) return state;

      const newRuns = { ...taskState.runs };
      delete newRuns[runId];

      const newRunIds = taskState.runIds.filter(id => id !== runId);
      const newRunningRunIds = taskState.runningRunIds.filter(id => id !== runId);

      // If the removed run was selected, select another run
      let newSelectedRunId = taskState.selectedRunId;
      if (taskState.selectedRunId === runId) {
        newSelectedRunId = newRunIds[0];
      }

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            runs: newRuns,
            runIds: newRunIds,
            runningRunIds: newRunningRunIds,
            selectedRunId: newSelectedRunId,
          },
        },
      };
    });
  },

  clearTaskState: (taskId) => {
    set((state) => {
      const newTaskStates = { ...state.taskStates };
      delete newTaskStates[taskId];
      return { taskStates: newTaskStates };
    });
  },

  isRunning: (taskId) => {
    const taskState = get().taskStates[taskId];
    return taskState?.runningRunIds.length > 0;
  },

  isAgentRunning: (taskId, agentId) => {
    const taskState = get().taskStates[taskId];
    if (!taskState) return false;
    return taskState.runningRunIds.some(runId => taskState.runs[runId]?.agentId === agentId);
  },

  getRunningAgentIds: (taskId) => {
    const taskState = get().taskStates[taskId];
    if (!taskState) return [];
    const agentIds = new Set<string>();
    for (const runId of taskState.runningRunIds) {
      const run = taskState.runs[runId];
      if (run?.agentId) {
        agentIds.add(run.agentId);
      }
    }
    return Array.from(agentIds);
  },

  getActiveAgentCount: (taskId) => {
    const taskState = get().taskStates[taskId];
    if (!taskState) return 0;
    const agentIds = new Set(taskState.runningRunIds.map(id => taskState.runs[id]?.agentId));
    return agentIds.size;
  },
});