//! Content Actions
//!
//! Content management actions for editor store

import { useTabAttentionStore } from '../../tabAttentionStore';
import type { Tab } from '../types';

//! Content actions slice
export function createContentActions(set: any, get: any) {
  return {
    //! Update content for a tab
    updateContent: (fileId: string, content: string) => {
      const { tabs, contents, originals } = get();
      const original = originals[fileId] || '';
      const isUnsaved = content !== original;

      const tab = tabs.find((t: Tab) => t.fileId === fileId);

      set({
        contents: { ...contents, [fileId]: content },
        tabs: tabs.map((t: Tab) =>
          t.fileId === fileId ? { ...t, isUnsaved } : t
        ),
      });

      if (tab && isUnsaved) {
        useTabAttentionStore.getState().markEdited(tab.filePath);
      }
    },

    //! Update scroll position for a tab
    updateScrollPosition: (fileId: string, firstVisibleLine: number) => {
      const { tabs } = get();
      set({
        tabs: tabs.map((t: Tab) =>
          t.fileId === fileId ? { ...t, scrollPosition: firstVisibleLine } : t
        ),
      });
    },

    //! Get scroll position for a tab
    getScrollPosition: (fileId: string) => {
      const { tabs } = get();
      const tab = tabs.find((t: Tab) => t.fileId === fileId);
      return tab?.scrollPosition;
    },

    //! Set loading state
    setLoading: (loading: boolean) => {
      set({ isLoading: loading });
    },

    //! Load content from external source
    loadContent: (fileId: string, content: string) => {
      const { contents, originals, tabs } = get();

      set({
        contents: { ...contents, [fileId]: content },
        originals: { ...originals, [fileId]: content },
        tabs: tabs.map((t: Tab) =>
          t.fileId === fileId
            ? { ...t, loadedAt: Date.now(), isUnsaved: false }
            : t
        ),
      });
    },

    //! Mark tab as saved
    markSaved: (fileId: string) => {
      const { tabs, contents, originals } = get();

      set({
        originals: { ...originals, [fileId]: contents[fileId] || '' },
        tabs: tabs.map((t: Tab) =>
          t.fileId === fileId ? { ...t, isUnsaved: false } : t
        ),
      });
    },

    //! Mark tab as externally modified
    markExternallyModified: (fileId: string) => {
      const { tabs } = get();

      set({
        tabs: tabs.map((t: Tab) =>
          t.fileId === fileId ? { ...t, isExternallyModified: true } : t
        ),
      });
    },

    //! Clear external modification flag
    clearExternallyModified: (fileId: string) => {
      const { tabs } = get();

      set({
        tabs: tabs.map((t: Tab) =>
          t.fileId === fileId ? { ...t, isExternallyModified: false } : t
        ),
      });
    },

    //! Reload tab content (discard local changes)
    reloadTab: (fileId: string, content: string) => {
      const { tabs, contents, originals } = get();

      set({
        contents: { ...contents, [fileId]: content },
        originals: { ...originals, [fileId]: content },
        tabs: tabs.map((t: Tab) =>
          t.fileId === fileId
            ? { ...t, isUnsaved: false, isExternallyModified: false, loadedAt: Date.now() }
            : t
        ),
      });
    },
  };
}