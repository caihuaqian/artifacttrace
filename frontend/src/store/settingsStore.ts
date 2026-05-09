//! Settings state store - 全局状态管理
//!
//! 管理 settings.json 和 agents 配置的状态

import { create } from 'zustand';
import type {
  Settings,
  SettingsGetResponse,
  SettingsUpdateParams,
  AgentUpdateParams,
} from '../types/settings';
import type { Agent } from '../services/api';
import {
  settingsGet,
  settingsUpdate,
  agentsList,
  agentsUpdate,
  agentsDelete,
  agentsCreate,
} from '../services/api';

// ============================================================================
// Store Types
// ============================================================================

interface SettingsStore {
  // State
  settings: Settings | null;
  agents: Agent[];
  selectedAgentId: string | null;
  isLoading: boolean;
  isSaving: boolean;
  error: string | null;
  mcpStatus: Record<string, 'connected' | 'disconnected' | 'error'>;

  // Actions - Settings
  loadSettings: () => Promise<void>;
  updateSettings: (params: SettingsUpdateParams) => Promise<boolean>;
  setSettings: (settings: Settings) => void;

  // Actions - Agents
  loadAgents: () => Promise<void>;
  selectAgent: (agentId: string | null) => void;
  updateAgent: (params: AgentUpdateParams) => Promise<boolean>;
  deleteAgent: (agentId: string) => Promise<boolean>;
  createAgent: (name: string, description?: string) => Promise<Agent | null>;
  getSelectedAgent: () => Agent | null;

  // Utility
  clearError: () => void;
  reset: () => void;
}

// ============================================================================
// Initial State
// ============================================================================

const initialState = {
  settings: null as Settings | null,
  agents: [] as Agent[],
  selectedAgentId: null as string | null,
  isLoading: false,
  isSaving: false,
  error: null as string | null,
  mcpStatus: {} as Record<string, 'connected' | 'disconnected' | 'error'>,
};

// ============================================================================
// Store
// ============================================================================

export const useSettingsStore = create<SettingsStore>((set, get) => ({
  ...initialState,

  // ─────────────────────────────────────────────────────────────────────
  // Settings Actions
  // ─────────────────────────────────────────────────────────────────────

  loadSettings: async () => {
    console.log('[SettingsStore] loadSettings START');
    set({ isLoading: true, error: null });
    try {
      console.log('[SettingsStore] calling settingsGet()...');
      const response: SettingsGetResponse = await settingsGet();
      console.log('[SettingsStore] settingsGet() returned:', response);
      set({
        settings: response.settings,
        mcpStatus: response.mcp_status || {},
        isLoading: false,
      });
      console.log('[SettingsStore] loadSettings COMPLETE');
    } catch (e) {
      console.error('[SettingsStore] loadSettings FAILED:', e);
      const error = e instanceof Error ? e.message : 'Failed to load settings';
      set({ error, isLoading: false });
    }
  },

  updateSettings: async (params: SettingsUpdateParams) => {
    set({ isSaving: true, error: null });
    try {
      const response = await settingsUpdate(params);
      set({
        settings: response.settings,
        isSaving: false,
      });
      return true;
    } catch (e) {
      const error = e instanceof Error ? e.message : 'Failed to update settings';
      set({ error, isSaving: false });
      return false;
    }
  },

  setSettings: (settings: Settings) => {
    set({ settings });
  },

  // ─────────────────────────────────────────────────────────────────────
  // Agents Actions
  // ─────────────────────────────────────────────────────────────────────

  loadAgents: async () => {
    console.log('[SettingsStore] loadAgents START');
    try {
      console.log('[SettingsStore] calling agentsList()...');
      const agents = await agentsList();
      console.log('[SettingsStore] agentsList() returned:', agents);
      set({ agents });

      // 如果没有选中的 agent，默认选中第一个
      if (!get().selectedAgentId && agents.length > 0) {
        set({ selectedAgentId: agents[0].id });
      }
      console.log('[SettingsStore] loadAgents COMPLETE');
    } catch (e) {
      console.error('[SettingsStore] loadAgents FAILED:', e);
      const error = e instanceof Error ? e.message : 'Failed to load agents';
      set({ error });
    }
  },

  selectAgent: (agentId: string | null) => {
    set({ selectedAgentId: agentId });
  },

  updateAgent: async (params: AgentUpdateParams) => {
    set({ isSaving: true, error: null });
    try {
      const response = await agentsUpdate(params);
      // 更新本地 agents 列表
      set((state) => ({
        agents: state.agents.map((a) =>
          a.id === params.agent_id ? response.agent : a
        ),
        isSaving: false,
      }));
      return true;
    } catch (e) {
      const error = e instanceof Error ? e.message : 'Failed to update agent';
      set({ error, isSaving: false });
      return false;
    }
  },

  deleteAgent: async (agentId: string) => {
    set({ isSaving: true, error: null });
    try {
      await agentsDelete(agentId);
      set((state) => ({
        agents: state.agents.filter((a) => a.id !== agentId),
        selectedAgentId:
          state.selectedAgentId === agentId ? null : state.selectedAgentId,
        isSaving: false,
      }));
      return true;
    } catch (e) {
      const error = e instanceof Error ? e.message : 'Failed to delete agent';
      set({ error, isSaving: false });
      return false;
    }
  },

  createAgent: async (name: string, description?: string) => {
    set({ isSaving: true, error: null });
    try {
      const agent = await agentsCreate({
        name,
        description,
      });
      set((state) => ({
        agents: [...state.agents, agent],
        selectedAgentId: agent.id,
        isSaving: false,
      }));
      return agent;
    } catch (e) {
      const error = e instanceof Error ? e.message : 'Failed to create agent';
      set({ error, isSaving: false });
      return null;
    }
  },

  getSelectedAgent: () => {
    const { agents, selectedAgentId } = get();
    return agents.find((a) => a.id === selectedAgentId) || null;
  },

  // ─────────────────────────────────────────────────────────────────────
  // Utility
  // ─────────────────────────────────────────────────────────────────────

  clearError: () => {
    set({ error: null });
  },

  reset: () => {
    set(initialState);
  },
}));