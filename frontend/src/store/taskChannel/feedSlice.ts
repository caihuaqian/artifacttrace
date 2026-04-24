//! Feed slice - manages RunFeedCard state

import type { StateCreator } from 'zustand';
import type { TaskChannelStore } from './types';
import { DEFAULT_TASK_STATE } from './types';
import type { RunFeedCard } from '../../types/runFeed';
import type { TraceEvent } from '../../services/api';
import { updateFeedCardFromEvent } from '../../utils/runFeedParser';
import { buildFeedCardsFromHistory } from '../../utils/runFeedParser';

//! Feed slice actions
export interface FeedSlice {
  updateFeedCard: (taskId: string, runId: string, updates: Partial<RunFeedCard>) => void;
  addFeedCard: (taskId: string, card: RunFeedCard) => void;
  setFeedCards: (taskId: string, cards: RunFeedCard[]) => void;
  setFeedCardsLoaded: (taskId: string, loaded: boolean) => void;
  removeFeedCard: (taskId: string, runId: string) => void;
  handleFeedCardEvent: (taskId: string, event: TraceEvent, agents: { id: string; name: string; avatar?: string }[]) => void;
  loadHistoryFeedCards: (taskId: string, runs: {
    id: string;
    status: string;
    events?: TraceEvent[];
    created_at?: string;
    completed_at?: string;
  }[], agents: { id: string; name: string; avatar?: string }[]) => void;
}

//! Create feed slice
export const createFeedSlice: StateCreator<TaskChannelStore, [], [], FeedSlice> = (set, get) => ({
  updateFeedCard: (taskId, runId, updates) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) return state;

      const cardIndex = taskState.feedCards.findIndex(c => c.runId === runId);
      if (cardIndex < 0) return state;

      const updatedCards = [...taskState.feedCards];
      updatedCards[cardIndex] = { ...updatedCards[cardIndex], ...updates };

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: { ...taskState, feedCards: updatedCards },
        },
      };
    });
  },

  addFeedCard: (taskId, card) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || DEFAULT_TASK_STATE;

      // Check for duplicate
      if (taskState.feedCards.some(c => c.runId === card.runId)) {
        return state;
      }

      // Insert at the beginning (newest first)
      const newCards = [card, ...taskState.feedCards];

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: { ...taskState, feedCards: newCards },
        },
      };
    });
  },

  setFeedCards: (taskId, cards) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || DEFAULT_TASK_STATE;
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: { ...taskState, feedCards: cards },
        },
      };
    });
  },

  setFeedCardsLoaded: (taskId, loaded) => {
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) return state;
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: { ...taskState, feedCardsLoaded: loaded },
        },
      };
    });
  },

  removeFeedCard: (taskId, runId) => {
    console.log('[taskChannelStore] removeFeedCard called:', { taskId, runId });
    set((state) => {
      const taskState = state.taskStates[taskId];
      if (!taskState) {
        console.log('[taskChannelStore] taskState not found for taskId:', taskId);
        return state;
      }

      console.log('[taskChannelStore] Current feedCards count:', taskState.feedCards.length);
      const newCards = taskState.feedCards.filter(c => c.runId !== runId);
      console.log('[taskChannelStore] New feedCards count:', newCards.length);
      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: { ...taskState, feedCards: newCards },
        },
      };
    });
  },

  handleFeedCardEvent: (taskId, event, agents) => {
    const runId = event.run_id;
    // Build agent map with both id and name as keys (agent_id could be name or id)
    const agentMap = new Map<string, { id: string; name: string; avatar?: string }>();
    for (const a of agents) {
      agentMap.set(a.id, a);
      agentMap.set(a.name, a);  // Also allow lookup by name
    }

    console.log('[handleFeedCardEvent] agents:', agents);
    console.log('[handleFeedCardEvent] agentMap keys:', Array.from(agentMap.keys()));
    console.log('[handleFeedCardEvent] event.agent_id:', event.agent_id);

    switch (event.event_type) {
      case 'run_started': {
        // Create new feed card
        const agentId = event.agent_id || '';
        const agent = agentMap.get(agentId);
        console.log('[handleFeedCardEvent] run_started - agentId:', agentId, 'agent:', agent);
        const card: RunFeedCard = {
          runId,
          agentId: agent?.id || agentId,
          agentName: agent?.name || agentId,
          agentAvatar: agent?.avatar,
          status: 'running',
          triggerType: 'user_input',
          triggerContent: '',
          currentStep: 0,
          startedAt: event.timestamp,
        };
        console.log('[handleFeedCardEvent] run_started - card.agentAvatar:', card.agentAvatar);
        get().addFeedCard(taskId, card);
        break;
      }

      case 'model_call_started':
      case 'tool_call_started':
      case 'tool_call_completed':
      case 'tool_call_failed':
      case 'model_call_completed':
      case 'run_completed':
      case 'run_failed':
      case 'run_cancelled': {
        // Update existing card
        const taskState = get().taskStates[taskId];
        const existingCard = taskState?.feedCards.find(c => c.runId === runId);
        if (existingCard) {
          const updatedCard = updateFeedCardFromEvent(existingCard, event, agentMap);
          get().updateFeedCard(taskId, runId, updatedCard);
        }
        break;
      }
    }
  },

  loadHistoryFeedCards: (taskId, runs, agents) => {
    set((state) => {
      const taskState = state.taskStates[taskId] || DEFAULT_TASK_STATE;

      // Skip if already loaded
      if (taskState.feedCardsLoaded) {
        return state;
      }

      const agentList = agents.map(a => ({ id: a.id, name: a.name, avatar: a.avatar }));
      const cards = buildFeedCardsFromHistory(runs, agentList);

      return {
        taskStates: {
          ...state.taskStates,
          [taskId]: {
            ...taskState,
            feedCards: cards,
            feedCardsLoaded: true,
          },
        },
      };
    });
  },
});