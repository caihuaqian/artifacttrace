//! Workspace Chat View - shows all messages from all runs in a task
//!
//! Displays messages in chronological order with agent avatars
//! Uses shared data from taskChannelStore (loaded by TaskChannel)
//! This component is the content area (like RunFeed), header is in TaskChannel

import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { MessageList } from './MessageList';
import type { ChatMessage } from './MessageBubble';
import type { Agent } from '../services/api';
import { useTaskChannelStore } from '../store/taskChannelStore';

interface WorkspaceChatViewProps {
  /// Current task ID
  taskId: string;
  /// Available agents list (for avatar lookup)
  agents?: Agent[];
}

/// Default empty task state
const DEFAULT_TASK_STATE = {
  runs: {} as Record<string, any>,
  runIds: [] as string[],
  runningRunIds: [] as string[],
  historyLoaded: false,
};

export function WorkspaceChatView({
  taskId,
  agents,
}: WorkspaceChatViewProps) {
  const { t } = useTranslation();
  const taskState = useTaskChannelStore((state) => state.taskStates[taskId] || DEFAULT_TASK_STATE);

  // Collect and sort messages from all runs
  const allMessages = useMemo(() => {
    console.log('[WorkspaceChatView] computing allMessages, runIds:', taskState.runIds.length);
    const messages: ChatMessage[] = [];
    for (const runId of taskState.runIds) {
      const run = taskState.runs[runId];
      if (run?.messages) {
        console.log('[WorkspaceChatView] run:', runId, 'messages:', run.messages.length, 'agent:', run.agentName);
        for (const msg of run.messages) {
          // Enrich assistant messages with agent info
          if (msg.role === 'assistant' && run.agentName) {
            messages.push({
              ...msg,
              agentId: run.agentId,
              agentName: run.agentName,
              agentAvatar: run.agentAvatar,
            });
          } else {
            messages.push(msg);
          }
        }
      }
    }

    // Sort: placeholder (stream-*) goes last within same run
    const sorted = [...messages].sort((a, b) => {
      const aIsPlaceholder = a.id.startsWith('stream-');
      const bIsPlaceholder = b.id.startsWith('stream-');
      if (a.runId === b.runId) {
        if (aIsPlaceholder && !bIsPlaceholder) return 1;
        if (!aIsPlaceholder && bIsPlaceholder) return -1;
      }
      return a.timestamp - b.timestamp;
    });

    console.log('[WorkspaceChatView] total messages:', sorted.length);
    return sorted;
  }, [taskState.runs, taskState.runIds]);

  return (
    <MessageList
      messages={allMessages}
      agents={agents?.map(a => ({ id: a.id, name: a.name, avatar: a.avatar }))}
      taskId={taskId}
      mode="group_chat"
      loading={!taskState.historyLoaded}
      loadingText={t('taskDetail.loadingWorkspaceMessages')}
      emptyText={t('taskDetail.noMessages')}
      emptySubText={t('taskDetail.sendMessageToStart')}
      sortPlaceholdersLast={false}
    />
  );
}