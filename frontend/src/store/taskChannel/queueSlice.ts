//! Queue slice - manages both frontend pending queue and backend agent queues

import type { StateCreator } from 'zustand';
import type { TaskChannelStore, AgentQueueState, PendingQueueItem } from './types';
import { DEFAULT_TASK_STATE } from './types';
import type { QueueItem } from '../../services/api';

//! Queue slice actions
export interface QueueSlice {
  enqueueMessage: (taskId: string, item: PendingQueueItem) => void;
  dequeueMessage: (taskId: string) => PendingQueueItem | undefined;
  getQueueLength: (taskId: string) => number;
  clearQueue: (taskId: string) => void;
  updateAgentQueue: (taskId: string, agentId: string, items: QueueItem[]) => void;
  addQueueItem: (taskId: string, item: QueueItem) => void;
  removeQueueItem: (taskId: string, queueId: string) => void;
  getAgentQueueLength: (taskId: string, agentId: string) => number;
  clearAgentQueue: (taskId: string, agentId?: string) => void;
}

//! Create queue slice
export const createQueueSlice: StateCreator<TaskChannelStore, [], [], QueueSlice> = (set, get) => ({
  // ========== 前端队列 ==========

  enqueueMessage: (taskId, item) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || { ...DEFAULT_TASK_STATE };
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            pendingQueue: [...taskState.pendingQueue, item],
          },
        },
      };
    });
  },

  dequeueMessage: (taskId) => {
    const taskState = get().taskStates[taskId];
    if (!taskState || taskState.pendingQueue.length === 0) return undefined;

    const [first, ...rest] = taskState.pendingQueue;
    set((state) => ({
      taskStates: {
        ...state.taskStates,
        [taskId]: {
          ...state.taskStates[taskId],
          pendingQueue: rest,
        },
      },
    }));
    return first;
  },

  getQueueLength: (taskId) => {
    const taskState = get().taskStates[taskId];
    return taskState?.pendingQueue.length || 0;
  },

  clearQueue: (taskId) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) return state;
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            pendingQueue: [],
          },
        },
      };
    });
  },

  // ========== 后端队列 ==========

  updateAgentQueue: (taskId, agentId, items) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || DEFAULT_TASK_STATE;
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            agentQueues: {
              ...taskState.agentQueues,
              [agentId]: {
                items,
                updatedAt: Date.now(),
              },
            },
          },
        },
      };
    });
  },

  addQueueItem: (taskId, item) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || DEFAULT_TASK_STATE;
      const existingQueue = taskState.agentQueues[item.agent_id] || { items: [], updatedAt: 0 };
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            agentQueues: {
              ...taskState.agentQueues,
              [item.agent_id]: {
                items: [...existingQueue.items, item],
                updatedAt: Date.now(),
              },
            },
          },
        },
      };
    });
  },

  removeQueueItem: (taskId, queueId) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) return state;

      const newAgentQueues: Record<string, AgentQueueState> = {};
      for (const [agentId, queue] of Object.entries(taskState.agentQueues)) {
        const filteredItems = queue.items.filter((item) => item.queue_id !== queueId);
        if (filteredItems.length > 0) {
          newAgentQueues[agentId] = {
            items: filteredItems,
            updatedAt: Date.now(),
          };
        }
      }

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            agentQueues: newAgentQueues,
          },
        },
      };
    });
  },

  getAgentQueueLength: (taskId, agentId) => {
    const taskState = get().taskStates[taskId];
    if (!taskState) return 0;
    return taskState.agentQueues[agentId]?.items.length || 0;
  },

  clearAgentQueue: (taskId, agentId) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) return state;

      if (agentId) {
        // 清空特定 agent 的队列
        const { [agentId]: _, ...restQueues } = taskState.agentQueues;
        return {
          taskStates: {
            ...state.taskStates,
            [taskId]: {
              ...taskState,
              agentQueues: restQueues,
            },
          },
        };
      } else {
        // 清空所有 agent 的队列
        return {
          taskStates: {
            ...state.taskStates,
            [taskId]: {
              ...taskState,
              agentQueues: {},
            },
          },
        };
      }
    });
  },
});