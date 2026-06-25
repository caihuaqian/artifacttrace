//! Tab Attention Tracker Store
//!
//! Tracks tab focus time and activation history for Layer 6 file selection scoring.
//! Priority: modified files > viewed files (focus_time > 5s)
//! Max tracked tabs: 10

import { create } from 'zustand';

//! Tab attention entry
export interface TabAttentionEntry {
  //! File path (relative to task)
  path: string;
  //! Tab opened timestamp (ms)
  openedAt: number;
  //! Last activated timestamp (ms)
  lastActivatedAt: number;
  //! Accumulated focus time (ms)
  totalFocusTime: number;
  //! Focus time segments (for tracking continuous focus)
  focusSegments: Array<{
    start: number;
    end: number;
  }>;
  //! Whether the file was edited/modified during this session
  wasEdited: boolean;
}

//! Tab attention tracker state
interface TabAttentionState {
  //! Tracked tabs (max 10, sorted by lastActivatedAt desc)
  tabs: TabAttentionEntry[];
  //! Currently active tab path
  activeTab: string | null;
  //! Maximum tabs to track
  maxTabs: number;
  //! Recently closed tabs (last 5)
  recentClosed: Array<{
    path: string;
    closedAt: number;
    wasEdited: boolean;
  }>;
  //! Focus timer reference (internal)
  _focusTimer: ReturnType<typeof setInterval> | null;
  //! Current focus segment start (internal)
  _currentFocusStart: number | null;

  //! Open a tab (or re-activate existing)
  openTab: (path: string) => void;

  //! Activate a tab (switch focus)
  activateTab: (path: string) => void;

  //! Close a tab
  closeTab: (path: string) => void;

  //! Mark a tab as edited
  markEdited: (path: string) => void;

  //! Get tab attention context for run.start API
  getTabAttentionContext: () => TabAttentionContext;

  //! Clear all tracked data
  clearAll: () => void;

  //! Start focus timer (internal)
  _startFocusTimer: () => void;

  //! Stop focus timer (internal)
  _stopFocusTimer: () => void;
}

//! Tab attention context for API
export interface TabAttentionContext {
  tabs: Array<{
    path: string;
    focus_time_ms: number;
    last_activated_at: number; //! Relative time (seconds ago)
    was_edited: boolean;
  }>;
  recent_closed?: Array<{
    path: string;
    closed_at: number; //! Relative time (seconds ago)
    was_edited: boolean;
  }>;
}

const MAX_TABS = 10;
const MAX_RECENT_CLOSED = 5;
const FOCUS_TIMER_INTERVAL = 1000; //! 1 second

//! Create tab attention store
export const useTabAttentionStore = create<TabAttentionState>((set, get) => ({
  tabs: [],
  activeTab: null,
  maxTabs: MAX_TABS,
  recentClosed: [],
  _focusTimer: null,
  _currentFocusStart: null,

  //! Open a tab (or re-activate existing)
  openTab: (path: string) => {
    const { tabs } = get();
    const now = Date.now();

    // Check if tab already exists
    const existingIndex = tabs.findIndex(t => t.path === path);

    if (existingIndex >= 0) {
      // Re-activate existing tab
      get().activateTab(path);
      return;
    }

    // Create new entry
    const newEntry: TabAttentionEntry = {
      path,
      openedAt: now,
      lastActivatedAt: now,
      totalFocusTime: 0,
      focusSegments: [],
      wasEdited: false,
    };

    // Add to tabs, enforce max limit
    let newTabs = [...tabs, newEntry];
    if (newTabs.length > MAX_TABS) {
      // Remove oldest (by lastActivatedAt)
      newTabs.sort((a, b) => b.lastActivatedAt - a.lastActivatedAt);
      newTabs = newTabs.slice(0, MAX_TABS);
    }

    set({
      tabs: newTabs,
      activeTab: path,
    });

    // Start focus timer if not running
    get()._startFocusTimer();
  },

  //! Activate a tab (switch focus)
  activateTab: (path: string) => {
    const { tabs, activeTab, _currentFocusStart } = get();
    const now = Date.now();

    // Find the tab
    const tab = tabs.find(t => t.path === path);
    if (!tab) {
      // Tab not tracked, open it instead
      get().openTab(path);
      return;
    }

    // Finalize previous focus segment if there was an active tab
    if (activeTab && _currentFocusStart) {
      const prevTab = tabs.find(t => t.path === activeTab);
      if (prevTab) {
        const focusDuration = now - _currentFocusStart;
        const updatedPrevTab: TabAttentionEntry = {
          ...prevTab,
          totalFocusTime: prevTab.totalFocusTime + focusDuration,
          focusSegments: [...prevTab.focusSegments, { start: _currentFocusStart, end: now }],
        };

        set({
          tabs: tabs.map(t => t.path === activeTab ? updatedPrevTab : t),
        });
      }
    }

    // Update active tab
    const updatedTab: TabAttentionEntry = {
      ...tab,
      lastActivatedAt: now,
    };

    // Sort tabs by lastActivatedAt desc
    const newTabs = tabs
      .map(t => t.path === path ? updatedTab : t)
      .sort((a, b) => b.lastActivatedAt - a.lastActivatedAt);

    set({
      tabs: newTabs,
      activeTab: path,
      _currentFocusStart: now,
    });
  },

  //! Close a tab
  closeTab: (path: string) => {
    const { tabs, activeTab, recentClosed, _currentFocusStart } = get();
    const now = Date.now();

    // Finalize focus segment if closing active tab
    if (activeTab === path && _currentFocusStart) {
      const tab = tabs.find(t => t.path === path);
      if (tab) {
        // Note: focus duration tracked for future use if needed

        // Add to recent closed
        const closedEntry = {
          path,
          closedAt: now,
          wasEdited: tab.wasEdited,
        };

        let newRecentClosed = [closedEntry, ...recentClosed];
        if (newRecentClosed.length > MAX_RECENT_CLOSED) {
          newRecentClosed = newRecentClosed.slice(0, MAX_RECENT_CLOSED);
        }

        set({
          tabs: tabs.filter(t => t.path !== path),
          activeTab: null,
          recentClosed: newRecentClosed,
          _currentFocusStart: null,
        });

        // Stop focus timer if no more tabs
        if (tabs.length <= 1) {
          get()._stopFocusTimer();
        }
        return;
      }
    }

    // Regular close (not active tab)
    const tab = tabs.find(t => t.path === path);
    if (tab) {
      const closedEntry = {
        path,
        closedAt: now,
        wasEdited: tab.wasEdited,
      };

      let newRecentClosed = [closedEntry, ...recentClosed];
      if (newRecentClosed.length > MAX_RECENT_CLOSED) {
        newRecentClosed = newRecentClosed.slice(0, MAX_RECENT_CLOSED);
      }

      set({
        tabs: tabs.filter(t => t.path !== path),
        recentClosed: newRecentClosed,
      });
    }
  },

  //! Mark a tab as edited
  markEdited: (path: string) => {
    const { tabs } = get();
    set({
      tabs: tabs.map(t =>
        t.path === path ? { ...t, wasEdited: true } : t
      ),
    });
  },

  //! Get tab attention context for run.start API
  //! **重要**: tabs[0] 必须是当前激活的 tab（last_activated_at = 0）
  getTabAttentionContext: () => {
    const { tabs, activeTab, recentClosed } = get();
    const now = Date.now();

    // Sort: active tab first (last_activated_at = 0), then others by lastActivatedAt desc
    const sortedTabs = [...tabs].sort((a, b) => {
      // Active tab always first
      if (a.path === activeTab) return -1;
      if (b.path === activeTab) return 1;
      // Others sorted by lastActivatedAt desc
      return b.lastActivatedAt - a.lastActivatedAt;
    });

    const contextTabs = sortedTabs.map(t => ({
      path: t.path,
      focus_time_ms: t.totalFocusTime,
      //! Active tab: last_activated_at = 0, others: relative time (seconds ago)
      last_activated_at: t.path === activeTab ? 0 : Math.floor((now - t.lastActivatedAt) / 1000),
      was_edited: t.wasEdited,
    }));

    const contextRecentClosed = recentClosed.length > 0
      ? recentClosed.map(c => ({
          path: c.path,
          closed_at: Math.floor((now - c.closedAt) / 1000), //! Seconds ago
          was_edited: c.wasEdited,
        }))
      : undefined;

    return {
      tabs: contextTabs,
      recent_closed: contextRecentClosed,
    };
  },

  //! Clear all tracked data
  clearAll: () => {
    const { _focusTimer } = get();
    if (_focusTimer) {
      clearInterval(_focusTimer);
    }
    set({
      tabs: [],
      activeTab: null,
      recentClosed: [],
      _focusTimer: null,
      _currentFocusStart: null,
    });
  },

  //! Start focus timer (internal)
  _startFocusTimer: () => {
    const { _focusTimer } = get();
    if (_focusTimer) return; //! Already running

    const timer = setInterval(() => {
      const { activeTab, tabs, _currentFocusStart } = get();
      if (!activeTab || !_currentFocusStart) return;

      const now = Date.now();
      const tab = tabs.find(t => t.path === activeTab);
      if (!tab) return;

      //! Update focus time every second
      const focusDuration = 1000; //! 1 second per tick
      set({
        tabs: tabs.map(t =>
          t.path === activeTab
            ? {
                ...t,
                totalFocusTime: t.totalFocusTime + focusDuration,
                focusSegments: [...t.focusSegments, { start: now - focusDuration, end: now }],
              }
            : t
        ),
      });
    }, FOCUS_TIMER_INTERVAL);

    set({ _focusTimer: timer, _currentFocusStart: Date.now() });
  },

  //! Stop focus timer (internal)
  _stopFocusTimer: () => {
    const { _focusTimer, activeTab, tabs, _currentFocusStart } = get();

    if (_focusTimer) {
      clearInterval(_focusTimer);
    }

    //! Finalize current focus segment if active
    if (activeTab && _currentFocusStart) {
      const now = Date.now();
      const tab = tabs.find(t => t.path === activeTab);
      if (tab) {
        const focusDuration = now - _currentFocusStart;
        set({
          tabs: tabs.map(t =>
            t.path === activeTab
              ? {
                  ...t,
                  totalFocusTime: t.totalFocusTime + focusDuration,
                  focusSegments: [...t.focusSegments, { start: _currentFocusStart, end: now }],
                }
              : t
          ),
        });
      }
    }

    set({
      _focusTimer: null,
      _currentFocusStart: null,
    });
  },
}));