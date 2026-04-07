//! Default Agent Store
//!
//! Stores the default agent ID in localStorage
//! Used to determine which agent receives messages when no @mention is specified

import { create } from 'zustand';
import { persist } from 'zustand/middleware';

interface DefaultAgentState {
  /// Default agent ID (stored in localStorage)
  defaultAgentId: string | null;
  /// Set the default agent
  setDefaultAgent: (agentId: string | null) => void;
  /// Clear the default agent
  clearDefaultAgent: () => void;
}

const STORAGE_KEY = 'artifacttrace-default-agent';

export const useDefaultAgentStore = create<DefaultAgentState>()(
  persist(
    (set) => ({
      defaultAgentId: null,
      setDefaultAgent: (agentId) => set({ defaultAgentId: agentId }),
      clearDefaultAgent: () => set({ defaultAgentId: null }),
    }),
    {
      name: STORAGE_KEY,
    }
  )
);