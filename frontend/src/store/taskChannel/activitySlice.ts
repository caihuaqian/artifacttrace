//! Activity slice - manages activity feed

import type { StateCreator } from 'zustand';
import type { TaskChannelStore } from './types';
import { DEFAULT_TASK_STATE } from './types';
import type { ActivityItem } from '../../utils/activity';

//! Activity slice actions
export interface ActivitySlice {
  addActivity: (taskId: string, activity: ActivityItem) => void;
  setSelectedActivity: (taskId: string, activityId: string | undefined) => void;
  clearActivities: (taskId: string) => void;
  setPendingUserMessage: (taskId: string, message: { text: string; timestamp: number; mentionedAgents: string[] } | undefined) => void;
}

//! Create activity slice
export const createActivitySlice: StateCreator<TaskChannelStore, [], [], ActivitySlice> = (set) => ({
  addActivity: (taskId, activity) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || { ...DEFAULT_TASK_STATE };
      // Check for duplicate
      if (taskState.activities.some(a => a.id === activity.id)) {
        return state;
      }
      // Append to the end (oldest first, like chat history)
      const newActivities = [...taskState.activities, activity];
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            activities: newActivities,
          },
        },
      };
    });
  },

  setSelectedActivity: (taskId, activityId) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) return state;

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            selectedActivityId: activityId,
            // Also update selectedRunId if activity has a runId
            selectedRunId: activityId
              ? taskState.activities.find(a => a.id === activityId)?.relatedRunId
              : taskState.selectedRunId,
          },
        },
      };
    });
  },

  clearActivities: (taskId) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) return state;

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            activities: [],
            selectedActivityId: undefined,
          },
        },
      };
    });
  },

  setPendingUserMessage: (taskId, message) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || { ...DEFAULT_TASK_STATE };
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            pendingUserMessage: message,
          },
        },
      };
    });
  },
});