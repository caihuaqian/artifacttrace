//! Task channel store - Activity Feed 模式
//!
//! 中列显示 Activity Feed（用户友好的活动流）
//! 右侧显示选中 Activity 的详情或文件预览
//!
//! 使用 Zustand slice pattern 模块化组织

import { create } from 'zustand';
import type { TaskChannelStore } from './types';
import { createRunSlice } from './runSlice';
import { createActivitySlice } from './activitySlice';
import { createQueueSlice } from './queueSlice';
import { createFeedSlice } from './feedSlice';
import { createHistorySlice } from './historySlice';
import { createStatsSlice } from './statsSlice';
import { createSelectionSlice } from './selectionSlice';
import { createToolOutputSlice } from './toolOutputSlice';

//! 组合所有 slice 创建 store
export const useTaskChannelStore = create<TaskChannelStore>((...a) => ({
  taskStates: {},
  ...createRunSlice(...a),
  ...createActivitySlice(...a),
  ...createQueueSlice(...a),
  ...createFeedSlice(...a),
  ...createHistorySlice(...a),
  ...createStatsSlice(...a),
  ...createSelectionSlice(...a),
  ...createToolOutputSlice(...a),
}));

//! Helper to create a user message (legacy, for backward compatibility)
export function createUserMessage(content: string) {
  return {
    id: `user-${Date.now()}`,
    role: 'user',
    content,
    timestamp: Date.now(),
  };
}

// Re-export types
export type {
  RunState,
  AgentQueueState,
  TaskRunsState,
  PendingQueueItem,
  TaskChannelStore,
  CompactProgress,
  ToolOutputBuffer,
} from './types';