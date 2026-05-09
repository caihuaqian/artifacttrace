//! useTaskEvents hook - WebSocket event handling for task

import { useEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { message } from 'antd';
import { tasksSubscribe, subscribeRunEvents, fileRead } from '../../../services/api';
import { onWsReconnect } from '../../../services/ws';
import { useTaskChannelStore } from '../../../store/taskChannelStore';
import { saveEditorScrollPosition } from '../../../components/editor/editorScrollManager';
import type { Task, Agent, TraceEvent } from '../../../services/api';
import type { WsMessage } from '../../../services/ws';

interface UseTaskEventsParams {
  task: Task | null;
  agents: Agent[];
  taskRef: React.MutableRefObject<Task | null>;
  tabsRef: React.MutableRefObject<any[]>;
  reloadTabRef: React.MutableRefObject<((fileId: string, content: string) => void) | null>;
  onFileTreeRefresh: () => void;
}

export function useTaskEvents({
  task,
  agents,
  taskRef,
  tabsRef,
  reloadTabRef,
  onFileTreeRefresh,
}: UseTaskEventsParams) {
  const { t } = useTranslation();

  const { handleTraceEvent, updateAgentQueue, updateHistoryStats, setCompactProgress } = useTaskChannelStore();

  const unsubscribeRef = useRef<(() => void) | null>(null);
  const unsubReconnectRef = useRef<(() => void) | null>(null);

  // Subscribe to run events for the selected task
  useEffect(() => {
    if (task) {
      doSubscribe(task.id);

      // 注册重连回调 - 重连后重新订阅
      unsubReconnectRef.current = onWsReconnect(() => {
        console.log('[TaskDetail] WS reconnected, re-subscribing to task:', task.id);
        doSubscribe(task.id);
      });
    }

    return () => {
      if (unsubscribeRef.current) {
        unsubscribeRef.current();
      }
      if (unsubReconnectRef.current) {
        unsubReconnectRef.current();
      }
    };
  }, [task]);

  function doSubscribe(taskId: string) {
    tasksSubscribe(taskId)
      .then((result) => {
        console.log('[TaskDetail] Subscribed to task:', taskId, result);

        if (result.agent_queues) {
          for (const [agentId, items] of Object.entries(result.agent_queues)) {
            updateAgentQueue(taskId, agentId, items as any[]);
          }
          console.log('[TaskDetail] Synced queue state:', result.queue_count, 'items');
        }
      })
      .catch((e) => {
        // Don't log "WebSocket disconnected" errors - this is expected when connection closes
        if (!(e instanceof Error && e.message === 'WebSocket disconnected')) {
          console.error('[TaskDetail] Failed to subscribe to task:', e);
        }
      });

    unsubscribeRef.current = subscribeRunEvents((msg: WsMessage) => {
      handleRunEvent(msg);
    });
  }

  // Handle run events from WebSocket
  function handleRunEvent(msg: WsMessage) {
    // Handle history stats update
    if (msg.type === 'task.history_stats_updated') {
      const stats = msg.payload as {
        task_id: string;
        history_summary_tokens: number;
        history_messages_tokens: number;
        has_summary: boolean;
        recent_messages_count: number;
      };
      if (stats && task && stats.task_id === task.id) {
        updateHistoryStats(task.id, {
          historySummaryTokens: stats.history_summary_tokens,
          historyMessagesTokens: stats.history_messages_tokens,
          hasSummary: stats.has_summary,
          recentMessagesCount: stats.recent_messages_count,
        });
      }
      return;
    }

    // Handle run.deleted event
    if (msg.type === 'run.deleted') {
      console.log('[TaskDetail] run.deleted:', msg.payload);
      return;
    }

    if (msg.type !== 'run.event') return;

    const event = msg.payload as TraceEvent;
    if (!event) return;

    console.log('[useTaskEvents] run.event received:', event.event_type, 'task_id:', event.task_id, 'run_id:', event.run_id, 'current task:', task?.id);

    // Handle compact events
    if (handleCompactEvent(event)) return;

    // Handle file_changed event
    if (handleFileChangedEvent(event)) return;

    if (!event.run_id) return;
    if (task && event.task_id && event.task_id !== task.id) return;

    handleTraceEvent(task?.id || '', event, agents);
  }

  // Handle compact events
  function handleCompactEvent(event: TraceEvent): boolean {
    const taskId = event.task_id;

    if (event.event_type === 'compact_started') {
      if (taskId && task && taskId === task.id) {
        setCompactProgress(task.id, {
          compactId: event.run_id,
          progress: 0,
          status: 'pending',
          message: '准备压缩...',
        });
      }
      return true;
    }

    if (event.event_type === 'compact_progress') {
      if (taskId && task && taskId === task.id) {
        let progress = 0;
        let progressMessage: string | undefined;
        if (event.content) {
          try {
            const contentObj = typeof event.content === 'string' ? JSON.parse(event.content) : event.content;
            progress = contentObj.progress || 0;
            progressMessage = contentObj.message;
          } catch (e) {
            console.error('[TaskDetail] Failed to parse compact_progress content:', e);
          }
        }
        setCompactProgress(task.id, {
          compactId: event.run_id,
          progress,
          status: 'running',
          message: progressMessage,
        });
      }
      return true;
    }

    if (event.event_type === 'compact_completed') {
      if (taskId && task && taskId === task.id) {
        setCompactProgress(task.id, undefined);
      }
      return true;
    }

    if (event.event_type === 'compact_failed') {
      if (taskId && task && taskId === task.id) {
        setCompactProgress(task.id, undefined);
        if (event.head?.error) {
          if (event.head.error.includes('太少') || event.head.error === 'No new runs to compact') {
            message.info(t('taskDetail.noRunsToCompact'));
          } else {
            message.warning(t('taskDetail.compactFailed', { error: event.head.error }));
          }
        }
      }
      return true;
    }

    return false;
  }

  // Handle file_changed event
  function handleFileChangedEvent(event: TraceEvent): boolean {
    if (event.event_type !== 'file_changed') return false;

    const currentTask = taskRef.current;
    console.log('[TaskDetail] File changed event:', event);

    if (currentTask && event.task_id && event.task_id !== currentTask.id) {
      return true;
    }

    // Refresh file tree
    onFileTreeRefresh();

    // Extract changed path from content
    const content = (event as any).content;
    let changedPath: string | null = null;

    if (content) {
      try {
        let contentObj = typeof content === 'string' ? JSON.parse(content) : content;
        if (typeof contentObj === 'string') {
          contentObj = JSON.parse(contentObj);
        }
        changedPath = contentObj.path;
      } catch (e) {
        console.error('[TaskDetail] Failed to parse file_changed content:', e);
      }
    }

    const currentTabs = tabsRef.current;
    const currentReloadTab = reloadTabRef.current;

    if (changedPath && currentTabs.length > 0 && currentTask && currentReloadTab) {
      // Extract relative path
      let relativePath = changedPath;
      const taskPrefix = `tasks/${currentTask.id}/`;
      if (relativePath.startsWith(taskPrefix)) {
        relativePath = relativePath.substring(taskPrefix.length);
      } else if (relativePath.startsWith('tasks/')) {
        const withoutTasks = relativePath.substring(7);
        const slashIndex = withoutTasks.indexOf('/');
        if (slashIndex > 0) {
          relativePath = withoutTasks.substring(slashIndex + 1);
        }
      }

      // Find matching tab
      const matchingTab = currentTabs.find((tab: any) => tab.filePath === relativePath);

      if (matchingTab) {
        saveEditorScrollPosition(currentTask.id, matchingTab.fileId, matchingTab.filePath);
        fileRead(currentTask.id, matchingTab.filePath)
          .then((content) => {
            currentReloadTab(matchingTab.fileId, content);
          })
          .catch((e) => {
            console.error('[TaskDetail] Failed to reload file:', e);
          });
      }
    }

    return true;
  }

  return {
    handleRunEvent,
  };
}