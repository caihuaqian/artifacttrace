//! Layout state management
//!
//! Maintains sidebar collapsed state

import { create } from 'zustand';

interface LayoutState {
  /// Sidebar collapsed state
  sidebarCollapsed: boolean;

  // Actions
  setSidebarCollapsed: (collapsed: boolean) => void;
  toggleSidebar: () => void;
}

export const useLayoutStore = create<LayoutState>((set, get) => ({
  sidebarCollapsed: false,

  setSidebarCollapsed: (collapsed) => set({ sidebarCollapsed: collapsed }),

  toggleSidebar: () => set({ sidebarCollapsed: !get().sidebarCollapsed }),
}));