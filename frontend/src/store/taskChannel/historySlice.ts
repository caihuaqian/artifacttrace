//! History slice - manages historical run loading

import type { StateCreator } from 'zustand';
import type { TaskChannelStore, RunState } from './types';
import { DEFAULT_TASK_STATE } from './types';
import type { TraceEvent } from '../../services/api';
import type { ActivityItem } from '../../utils/activity';
import { traceEventToActivity } from '../../utils/activity';
import { parseTraceEventsToMessages } from '../../utils/traceEventParser';
import { buildFeedCardsFromHistory } from '../../utils/runFeedParser';

//! History slice actions
export interface HistorySlice {
  loadHistoryRuns: (taskId: string, runs: {
    id: string;
    status: string;
    events?: TraceEvent[];
    created_at?: string;
    completed_at?: string;
  }[], agents?: { id: string; name: string; avatar?: string }[], total?: number) => void;
  appendHistoryRuns: (taskId: string, runs: {
    id: string;
    status: string;
    events?: TraceEvent[];
    created_at?: string;
    completed_at?: string;
  }[], agents?: { id: string; name: string; avatar?: string }[], total?: number) => void;
  setHistoryLoaded: (taskId: string, loaded: boolean) => void;
}

//! Create history slice
export const createHistorySlice: StateCreator<TaskChannelStore, [], [], HistorySlice> = (set) => ({
  loadHistoryRuns: (taskId, runs, agents, total) => {
    console.log('[loadHistoryRuns] taskId:', taskId, 'runs count:', runs?.length, 'agents:', agents, 'total:', total);
    set((state) => {
      const taskState = state.taskStates[taskId] || { ...DEFAULT_TASK_STATE };

      // Skip if already loaded
      if (taskState.historyLoaded) {
        return state;
      }

      const newRuns: Record<string, RunState> = { ...taskState.runs };
      const newRunIds: string[] = [];
      const newActivities: ActivityItem[] = [];
      const agentsList = agents || [];

      // Helper: extract user input from run events
      const getUserInput = (events: TraceEvent[]): { content: string; timestamp: number; sourceAgentId?: string; sourceAgentName?: string } | null => {
        const modelCallStarted = events.find(e => e.event_type === 'model_call_started');
        if (modelCallStarted?.tail?.inputs) {
          const userInput = modelCallStarted.tail.inputs.find(
            (inp: { data_type?: string; content?: string }) => inp.data_type === 'user_input' && inp.content
          );
          if (userInput?.content) {
            return { content: userInput.content, timestamp: modelCallStarted.timestamp };
          }
          const agentRequest = modelCallStarted.tail.inputs.find(
            (inp: { data_type?: string; content?: string; data_id?: string }) => inp.data_type === 'agent_request' && inp.content
          );
          if (agentRequest?.content) {
            const sourceAgentId = (agentRequest as any).data_id || '';
            const sourceAgent = agentsList.find(a => a.id === sourceAgentId || a.name === sourceAgentId);
            return {
              content: agentRequest.content,
              timestamp: modelCallStarted.timestamp,
              sourceAgentId,
              sourceAgentName: sourceAgent?.name || sourceAgentId,
            };
          }
          const agentResult = modelCallStarted.tail.inputs.find(
            (inp: { data_type?: string; content?: string; data_id?: string }) => inp.data_type === 'agent_result' && inp.content
          );
          if (agentResult?.content) {
            const sourceAgentId = (agentResult as any).data_id || '';
            const sourceAgent = agentsList.find(a => a.id === sourceAgentId || a.name === sourceAgentId);
            return {
              content: agentResult.content,
              timestamp: modelCallStarted.timestamp,
              sourceAgentId,
              sourceAgentName: sourceAgent?.name || sourceAgentId,
            };
          }
        }
        return null;
      };

      // Group runs by user input content (same message = same batch)
      const batches: Map<string, typeof runs> = new Map();
      const runUserInputs: Map<string, { content: string; timestamp: number; sourceAgentId?: string; sourceAgentName?: string } | null> = new Map();

      for (const runDetail of runs) {
        const events = (runDetail.events || []) as TraceEvent[];
        const userInput = getUserInput(events);
        runUserInputs.set(runDetail.id, userInput);

        const key = userInput?.content || `no-input-${runDetail.id}`;
        if (!batches.has(key)) {
          batches.set(key, []);
        }
        batches.get(key)!.push(runDetail);
      }

      // Process each batch
      for (const [, batchRuns] of batches) {
        // Sort by creation time
        batchRuns.sort((a, b) =>
          new Date(a.created_at || 0).getTime() - new Date(b.created_at || 0).getTime()
        );

        const firstRun = batchRuns[0];
        const firstEvents = (firstRun.events || []) as TraceEvent[];
        const userInput = runUserInputs.get(firstRun.id);

        // 1. Create ONE user message for the batch
        if (userInput) {
          const userActivity: ActivityItem = {
            id: `user-${firstRun.id}`,
            type: 'user_message',
            timestamp: userInput.timestamp,
            actor: userInput.sourceAgentName || '用户',
            text: userInput.content,
            relatedRunId: firstRun.id,
          };
          newActivities.push(userActivity);
        }

        // 2. Create ONE system dispatch for the batch (all agents)
        const dispatchedAgents: string[] = [];
        for (const runDetail of batchRuns) {
          const events = (runDetail.events || []) as TraceEvent[];
          if (events.length > 0) {
            const agentId = events[0].agent_id || '';
            const agent = agentsList.find(a => a.id === agentId);
            const agentName = agent?.name || agentId;
            if (!dispatchedAgents.includes(agentName)) {
              dispatchedAgents.push(agentName);
            }
          }
        }

        if (dispatchedAgents.length > 0) {
          const runStarted = firstEvents.find(e => e.event_type === 'run_started');
          const dispatchActivity: ActivityItem = {
            id: `dispatch-${firstRun.id}`,
            type: 'system_dispatch',
            subType: 'dispatched',
            timestamp: runStarted?.timestamp || Date.now(),
            actor: '系统',
            text: dispatchedAgents.length > 1
              ? `已派发给 ${dispatchedAgents.length} 个 agent: ${dispatchedAgents.join('、')}`
              : `已派发给 ${dispatchedAgents[0]}`,
            relatedRunId: firstRun.id,
          };
          newActivities.push(dispatchActivity);
        }

        // 3. Process each run in the batch
        for (const runDetail of batchRuns) {
          if (newRuns[runDetail.id]) {
            continue;
          }

          const events = (runDetail.events || []) as TraceEvent[];

          let agentId = '';
          let agentName = '';
          let agentAvatar: string | undefined;
          if (events.length > 0) {
            agentId = events[0].agent_id || '';
            const agent = agentsList.find(a => a.id === agentId);
            agentName = agent?.name || agentId;
            agentAvatar = agent?.avatar;
          }

          //! Get userPrompt for this run
          const runUserInput = runUserInputs.get(runDetail.id);

          const messages = parseTraceEventsToMessages(
            events,
            runDetail.id,
            agentsList.map(a => ({ id: a.id, name: a.name, avatar: a.avatar }))
          );

          for (const event of events) {
            const activity = traceEventToActivity(event, agentsList);
            if (activity) {
              newActivities.push(activity);
            }
          }

          newRuns[runDetail.id] = {
            runId: runDetail.id,
            agentId,
            agentName,
            agentAvatar,
            status: runDetail.status as 'running' | 'completed' | 'failed',
            messages,
            startedAt: runDetail.created_at ? new Date(runDetail.created_at).getTime() : Date.now(),
            completedAt: runDetail.completed_at ? new Date(runDetail.completed_at).getTime() : undefined,
            //! Store userPrompt for ToolOutputStatusBar display
            userPrompt: runUserInput?.content,
          };
          newRunIds.push(runDetail.id);
        }
      }

      // Sort activities by timestamp
      newActivities.sort((a, b) => a.timestamp - b.timestamp);

      // Reverse runIds to get newest first
      newRunIds.reverse();

      // Find running runs
      const runningRunIds = newRunIds.filter(id => newRuns[id].status === 'running');

      // Build feed cards from history
      const agentList = agentsList.map(a => ({ id: a.id, name: a.name, avatar: a.avatar }));
      const feedCards = buildFeedCardsFromHistory(runs, agentList);

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            runs: newRuns,
            runIds: newRunIds,
            runningRunIds,
            activities: newActivities,
            feedCards,
            feedCardsLoaded: true,
            historyLoaded: true,
            totalRunsCount: total ?? runs.length,
            historyOffset: runs.length,
            hasMoreHistory: runs.length < (total ?? runs.length),
          },
        },
      };
    });
  },

  setHistoryLoaded: (taskId, loaded) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) return state;

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: { ...taskState, historyLoaded: loaded },
        },
      };
    });
  },

  appendHistoryRuns: (taskId, runs, agents, total) => {
    console.log('[appendHistoryRuns] taskId:', taskId, 'runs count:', runs?.length, 'agents:', agents, 'total:', total);
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) return state;

      const existingRuns = taskState.runs;
      const existingRunIds = taskState.runIds;
      const existingFeedCards = taskState.feedCards;
      const agentsList = agents || [];

      // Build new runs and runIds
      const newRuns: Record<string, RunState> = { ...existingRuns };
      const newRunIds: string[] = [];

      // Build new feed cards
      const agentList = agentsList.map(a => ({ id: a.id, name: a.name, avatar: a.avatar }));
      const newFeedCards = buildFeedCardsFromHistory(runs, agentList);

      // Filter out duplicates
      const uniqueNewCards = newFeedCards.filter(card => !existingFeedCards.some(c => c.runId === card.runId));

      // Process each run to update runs state
      for (const runDetail of runs) {
        if (newRuns[runDetail.id]) continue; // Skip existing

        const events = (runDetail.events || []) as TraceEvent[];
        let agentId = '';
        let agentName = '';
        let agentAvatar: string | undefined;

        if (events.length > 0) {
          agentId = events[0].agent_id || '';
          const agent = agentsList.find(a => a.id === agentId);
          agentName = agent?.name || agentId;
          agentAvatar = agent?.avatar;
        }

        const messages = parseTraceEventsToMessages(
          events,
          runDetail.id,
          agentList
        );

        newRuns[runDetail.id] = {
          runId: runDetail.id,
          agentId,
          agentName,
          agentAvatar,
          status: runDetail.status as 'running' | 'completed' | 'failed',
          messages,
          startedAt: runDetail.created_at ? new Date(runDetail.created_at).getTime() : Date.now(),
          completedAt: runDetail.completed_at ? new Date(runDetail.completed_at).getTime() : undefined,
        };
        newRunIds.push(runDetail.id);
      }

      // Append new runIds at the END (oldest position)
      const combinedRunIds = [...existingRunIds, ...newRunIds];
      const combinedFeedCards = [...existingFeedCards, ...uniqueNewCards];

      // Calculate new offset and hasMore
      const newOffset = taskState.historyOffset + runs.length;
      const newHasMore = newOffset < (total ?? taskState.totalRunsCount);

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            runs: newRuns,
            runIds: combinedRunIds,
            feedCards: combinedFeedCards,
            historyOffset: newOffset,
            hasMoreHistory: newHasMore,
          },
        },
      };
    });
  },
});