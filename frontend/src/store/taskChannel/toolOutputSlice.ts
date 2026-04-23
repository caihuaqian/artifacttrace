//! Tool Output Buffer slice - manages tool output buffers for long-running tools

import type { StateCreator } from 'zustand';
import type { TaskChannelStore, ToolOutputBuffer } from './types';

//! Tool Output slice actions
export interface ToolOutputSlice {
  addToolOutputBuffer: (taskId: string, toolCallId: string, buffer: ToolOutputBuffer) => void;
  updateToolOutputBuffer: (taskId: string, toolCallId: string, output: string) => void;
  updateToolOutputCommand: (taskId: string, toolCallId: string, command: string) => void;
  updateToolOutputRunId: (taskId: string, toolCallId: string, runId: string) => void;
  updateToolOutputStartTime: (taskId: string, toolCallId: string, startTime: number) => void;
  setToolOutputContent: (taskId: string, toolCallId: string, output: string) => void;
  setToolOutputStatus: (taskId: string, toolCallId: string, status: 'running' | 'completed' | 'failed' | 'cancelled') => void;
  clearToolOutputBuffer: (taskId: string, toolCallId: string) => void;
  getRunningToolCount: (taskId: string) => number;
}

//! Create tool output slice
export const createToolOutputSlice: StateCreator<TaskChannelStore, [], [], ToolOutputSlice> = (set, get) => ({
  addToolOutputBuffer: (taskId, toolCallId, buffer) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) return state;

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            toolOutputBuffers: {
              ...taskState.toolOutputBuffers,
              [toolCallId]: buffer,
            },
          },
        },
      };
    });
  },

  updateToolOutputBuffer: (taskId, toolCallId, output) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState || !taskState.toolOutputBuffers[toolCallId]) return state;

      const buffer = taskState.toolOutputBuffers[toolCallId];
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            toolOutputBuffers: {
              ...taskState.toolOutputBuffers,
              [toolCallId]: {
                ...buffer,
                output: buffer.output + output,
              },
            },
          },
        },
      };
    });
  },

  //! Update command for existing buffer (called from tools.list_running API)
  updateToolOutputCommand: (taskId, toolCallId, command) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState || !taskState.toolOutputBuffers[toolCallId]) return state;

      const buffer = taskState.toolOutputBuffers[toolCallId];
      //! Only update if buffer doesn't have command or command is empty
      if (buffer.command && buffer.command.length > 0) return state;

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            toolOutputBuffers: {
              ...taskState.toolOutputBuffers,
              [toolCallId]: {
                ...buffer,
                command,
              },
            },
          },
        },
      };
    });
  },

  //! Update runId for existing buffer (called from tools.list_running API)
  updateToolOutputRunId: (taskId, toolCallId, runId) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState || !taskState.toolOutputBuffers[toolCallId]) return state;

      const buffer = taskState.toolOutputBuffers[toolCallId];
      //! Only update if buffer doesn't have runId
      if (buffer.runId) return state;

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            toolOutputBuffers: {
              ...taskState.toolOutputBuffers,
              [toolCallId]: {
                ...buffer,
                runId,
              },
            },
          },
        },
      };
    });
  },

  //! Update startTime (UTC timestamp in ms) from tools.list_running API
  updateToolOutputStartTime: (taskId, toolCallId, startTime) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState || !taskState.toolOutputBuffers[toolCallId]) return state;

      const buffer = taskState.toolOutputBuffers[toolCallId];
      //! Only update if buffer startTime is 0 or invalid
      if (buffer.startTime > 0) return state;

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            toolOutputBuffers: {
              ...taskState.toolOutputBuffers,
              [toolCallId]: {
                ...buffer,
                startTime,
              },
            },
          },
        },
      };
    });
  },

  //! Set output content (from tools.list_running API, replaces existing)
  setToolOutputContent: (taskId, toolCallId, output) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState || !taskState.toolOutputBuffers[toolCallId]) return state;

      const buffer = taskState.toolOutputBuffers[toolCallId];
      //! Only update if buffer output is empty (avoid overwriting newer data)
      if (buffer.output.length > 0) return state;

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            toolOutputBuffers: {
              ...taskState.toolOutputBuffers,
              [toolCallId]: {
                ...buffer,
                output,
              },
            },
          },
        },
      };
    });
  },

  setToolOutputStatus: (taskId, toolCallId, status) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState || !taskState.toolOutputBuffers[toolCallId]) return state;

      const buffer = taskState.toolOutputBuffers[toolCallId];
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            toolOutputBuffers: {
              ...taskState.toolOutputBuffers,
              [toolCallId]: {
                ...buffer,
                status,
              },
            },
          },
        },
      };
    });

    // 2分钟后清理已完成的 buffer
    if (status === 'completed' || status === 'failed') {
      setTimeout(() => {
        get().clearToolOutputBuffer(taskId, toolCallId);
      }, 2 * 60 * 1000);
    }
  },

  clearToolOutputBuffer: (taskId, toolCallId) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState || !taskState.toolOutputBuffers[toolCallId]) return state;

      const newBuffers = { ...taskState.toolOutputBuffers };
      delete newBuffers[toolCallId];

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            toolOutputBuffers: newBuffers,
          },
        },
      };
    });
  },

  getRunningToolCount: (taskId) => {
    const taskState = get().taskStates[taskId];
    if (!taskState) return 0;

    return Object.values(taskState.toolOutputBuffers).filter(
      (buffer) => buffer.status === 'running'
    ).length;
  },
});