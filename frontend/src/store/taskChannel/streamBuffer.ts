//! Stream buffer for reducing React state update frequency

import type { TraceEvent } from '../../services/api';
import type { TaskChannelStore } from './types';
import { handleRealtimeTraceEvent } from '../../utils/traceEventParser';

//! 流式内容缓冲区（mutable，避免触发 React 更新）
interface StreamBuffer {
  //! 累积的内容
  content: string;
  //! 最后同步时间
  lastSyncTime: number;
  //! 同步定时器 ID
  syncTimerId: number | null;
  //! 对应的 taskId
  taskId: string;
  //! 对应的 runId
  runId: string;
  //! 是否有待处理的工具进度更新
  hasToolProgress?: boolean;
  //! 最后一个工具进度事件
  lastToolEvent?: TraceEvent;
}

//! 全局流式缓冲区 Map: runId -> StreamBuffer
const streamBuffers = new Map<string, StreamBuffer>();

//! 同步间隔（毫秒）- 使用较长间隔避免超出 React 更新深度限制
const STREAM_SYNC_INTERVAL = 500;

//! 同步缓冲区内容到状态（使用 requestAnimationFrame 进行批处理）
export function syncStreamBufferToState(
  runId: string,
  store: TaskChannelStore
): void {
  const buffer = streamBuffers.get(runId);
  // 需要有内容或有工具进度待处理才同步
  if (!buffer || (buffer.content.length === 0 && !buffer.hasToolProgress)) return;

  // 清除定时器
  if (buffer.syncTimerId !== null) {
    clearTimeout(buffer.syncTimerId);
    buffer.syncTimerId = null;
  }

  // 使用 requestAnimationFrame 确保与 React 渲染周期同步
  requestAnimationFrame(() => {
    // 双重检查 - 缓冲区可能已被清除
    const currentBuffer = streamBuffers.get(runId);
    if (!currentBuffer) return;

    // 获取当前状态
    const taskState = store.getTaskState(currentBuffer.taskId);
    const run = taskState?.runs[runId];
    if (!run) return;

    let newMessages = run.messages;

    // 1. 处理流式文本内容
    if (currentBuffer.content.length > 0) {
      const placeholderId = `stream-${runId}`;
      const placeholderIdx = newMessages.findIndex(m => m.id === placeholderId);
      const placeholderTexts = ['...', '正在处理...', '正在思考...'];

      if (placeholderIdx >= 0) {
        newMessages = [...newMessages];
        const currentContent = newMessages[placeholderIdx].content || '';
        const newContent = placeholderTexts.includes(currentContent)
          ? currentBuffer.content
          : currentContent + currentBuffer.content;
        newMessages[placeholderIdx] = {
          ...newMessages[placeholderIdx],
          content: newContent,
        };
      } else {
        newMessages = [
          ...newMessages,
          {
            id: placeholderId,
            role: 'assistant',
            content: currentBuffer.content,
            timestamp: run.startedAt || Date.now(),
            runId,
            agentId: run.agentId,
            agentName: run.agentName,
            agentAvatar: run.agentAvatar,
          },
        ];
      }
      currentBuffer.content = '';
    }

    // 2. 处理工具进度更新
    if (currentBuffer.hasToolProgress && currentBuffer.lastToolEvent) {
      newMessages = handleRealtimeTraceEvent(
        newMessages,
        currentBuffer.lastToolEvent,
        runId,
        run.agentId ? { id: run.agentId, name: run.agentName, avatar: run.agentAvatar } : undefined
      );
      currentBuffer.hasToolProgress = false;
      currentBuffer.lastToolEvent = undefined;
    }

    currentBuffer.lastSyncTime = Date.now();

    // 更新状态
    store.setRunMessages(currentBuffer.taskId, runId, newMessages);
  });
}

//! 处理流式 chunk - 追加到缓冲区，定时同步到状态
export function handleStreamChunk(
  taskId: string,
  runId: string,
  content: string,
  store: TaskChannelStore
): void {
  // 获取或创建缓冲区
  let buffer = streamBuffers.get(runId);
  if (!buffer) {
    buffer = {
      content: '',
      lastSyncTime: Date.now(),
      syncTimerId: null,
      taskId,
      runId,
    };
    streamBuffers.set(runId, buffer);
  }

  // 追加内容到缓冲区
  buffer.content += content;

  // 如果没有定时器，设置一个定时同步（较长间隔）
  if (buffer.syncTimerId === null) {
    buffer.syncTimerId = window.setTimeout(() => {
      syncStreamBufferToState(runId, store);
    }, STREAM_SYNC_INTERVAL);
  }
}

//! 清除流式缓冲区（run 结束时调用）
export function clearStreamBuffer(runId: string): void {
  const buffer = streamBuffers.get(runId);
  if (buffer) {
    if (buffer.syncTimerId !== null) {
      clearTimeout(buffer.syncTimerId);
    }
    streamBuffers.delete(runId);
  }
}

//! 获取流式缓冲区
export function getStreamBuffer(runId: string): StreamBuffer | undefined {
  return streamBuffers.get(runId);
}

//! 创建或获取流式缓冲区
export function createOrGetStreamBuffer(
  taskId: string,
  runId: string,
  _store: TaskChannelStore
): StreamBuffer {
  let buffer = streamBuffers.get(runId);
  if (!buffer) {
    buffer = {
      content: '',
      lastSyncTime: Date.now(),
      syncTimerId: null,
      taskId,
      runId,
    };
    streamBuffers.set(runId, buffer);
  }
  return buffer;
}

//! 设置工具进度待处理
export function setToolProgressPending(
  buffer: StreamBuffer,
  event: TraceEvent,
  runId: string,
  store: TaskChannelStore
): void {
  buffer.hasToolProgress = true;
  buffer.lastToolEvent = event;
  if (buffer.syncTimerId === null) {
    buffer.syncTimerId = window.setTimeout(() => {
      syncStreamBufferToState(runId, store);
    }, STREAM_SYNC_INTERVAL);
  }
}