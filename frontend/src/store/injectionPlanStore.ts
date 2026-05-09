//! Injection Plan Store
//!
//! Manages injection_plan state for context injection feature.
//! Allows adding/removing files from manual_items.

import { create } from 'zustand';
import type { InjectionPlan, InjectionItem, InjectMode } from '../services/historyApi';

//! Injection plan state
interface InjectionPlanState {
  //! Current injection plan
  plan: InjectionPlan | null;
  //! Base token estimate (Layer 1-3,5,7 without Layer 4,6)
  baseTokenEstimate: {
    identity_tokens: number;
    history_summary_tokens: number;
    recent_history_tokens: number;
    environment_tokens: number;
    user_question_tokens: number;
    total_tokens: number;
  } | null;

  //! Set the injection plan
  setPlan: (plan: InjectionPlan | null) => void;

  //! Set base token estimate
  setBaseTokenEstimate: (estimate: InjectionPlanState['baseTokenEstimate']) => void;

  //! Add a file to manual_items
  addManualFile: (path: string, estimatedTokens: number) => void;

  //! Remove a file (add to removed_items)
  removeFile: (path: string) => void;

  //! Undo remove a file
  undoRemoveFile: (path: string) => void;

  //! Clear the plan
  clearPlan: () => void;

  //! Get clean plan for API calls (remove files in removed_items)
  getCleanPlan: () => InjectionPlan | undefined;
}

//! Format token summary
function formatTokenSummary(tokens: number): string {
  if (tokens < 1000) return `${tokens} tokens`;
  if (tokens < 10000) return `约 ${(tokens / 1000).toFixed(1)}K tokens`;
  return `约 ${(tokens / 1000).toFixed(0)}K tokens`;
}

//! Create injection plan store
export const useInjectionPlanStore = create<InjectionPlanState>((set, get) => ({
  plan: null,
  baseTokenEstimate: null,

  //! Set the injection plan
  setPlan: (plan) => set({ plan }),

  //! Set base token estimate
  setBaseTokenEstimate: (estimate) => set({ baseTokenEstimate: estimate }),

  //! Add a file to manual_items
  addManualFile: (path, estimatedTokens) => {
    const { plan } = get();
    if (!plan) {
      console.log('[InjectionPlanStore] addManualFile: plan is null, skipping');
      return;
    }

    // Check if file already exists
    const allPaths = [
      ...plan.task_items,
      ...plan.working_items,
      ...plan.manual_items,
    ].map(i => i.path);

    if (allPaths.includes(path)) {
      console.log('[InjectionPlanStore] addManualFile: file already exists in plan:', path);
      // Already exists, remove from removed_items if present
      if (plan.removed_items.includes(path)) {
        console.log('[InjectionPlanStore] addManualFile: removing from removed_items:', path);
        const newPlan = { ...plan };
        newPlan.removed_items = newPlan.removed_items.filter(p => p !== path);

        // Recalculate total
        const activeItems = [...newPlan.task_items, ...newPlan.working_items, ...newPlan.manual_items]
          .filter(item => item.inject_mode !== 'none' && !newPlan.removed_items.includes(item.path));
        newPlan.total_estimated_tokens = activeItems.reduce((sum, item) => sum + item.estimated_tokens, 0);
        newPlan.summary = formatTokenSummary(newPlan.total_estimated_tokens);

        set({ plan: newPlan });
      }
      return;
    }

    console.log('[InjectionPlanStore] addManualFile: adding new file:', path, 'tokens:', estimatedTokens);

    // Create new injection item
    const newItem: InjectionItem = {
      path,
      inject_mode: 'full' as InjectMode,
      reason: '手动添加',
      estimated_tokens: estimatedTokens,
      excerpt_strategy: undefined,
      score: 10,  // Manual add has highest priority
    };

    const newPlan = { ...plan };
    newPlan.manual_items = [...newPlan.manual_items, newItem];

    // Remove from removed_items if present
    newPlan.removed_items = newPlan.removed_items.filter(p => p !== path);

    // Recalculate total
    const activeItems = [...newPlan.task_items, ...newPlan.working_items, ...newPlan.manual_items]
      .filter(item => item.inject_mode !== 'none' && !newPlan.removed_items.includes(item.path));
    newPlan.total_estimated_tokens = activeItems.reduce((sum, item) => sum + item.estimated_tokens, 0);
    newPlan.summary = formatTokenSummary(newPlan.total_estimated_tokens);

    console.log('[InjectionPlanStore] addManualFile: updated plan, total items:', activeItems.length, 'tokens:', newPlan.total_estimated_tokens);
    set({ plan: newPlan });
  },

  //! Remove a file (add to removed_items)
  removeFile: (path) => {
    const { plan } = get();
    if (!plan) return;
    if (plan.removed_items.includes(path)) return;

    const newPlan = { ...plan };
    newPlan.removed_items = [...newPlan.removed_items, path];

    // Recalculate total
    const activeItems = [...newPlan.task_items, ...newPlan.working_items, ...newPlan.manual_items]
      .filter(item => item.inject_mode !== 'none' && !newPlan.removed_items.includes(item.path));
    newPlan.total_estimated_tokens = activeItems.reduce((sum, item) => sum + item.estimated_tokens, 0);
    newPlan.summary = formatTokenSummary(newPlan.total_estimated_tokens);

    set({ plan: newPlan });
  },

  //! Undo remove a file
  undoRemoveFile: (path) => {
    const { plan } = get();
    if (!plan) return;

    const newPlan = { ...plan };
    newPlan.removed_items = newPlan.removed_items.filter(p => p !== path);

    // Recalculate total
    const activeItems = [...newPlan.task_items, ...newPlan.working_items, ...newPlan.manual_items]
      .filter(item => item.inject_mode !== 'none' && !newPlan.removed_items.includes(item.path));
    newPlan.total_estimated_tokens = activeItems.reduce((sum, item) => sum + item.estimated_tokens, 0);
    newPlan.summary = formatTokenSummary(newPlan.total_estimated_tokens);

    set({ plan: newPlan });
  },

  //! Clear the plan
  clearPlan: () => set({ plan: null, baseTokenEstimate: null }),

  //! Get clean plan for API calls
  getCleanPlan: () => {
    const { plan } = get();
    if (!plan) return undefined;

    return {
      task_items: plan.task_items.filter(item => !plan.removed_items.includes(item.path)),
      working_items: plan.working_items.filter(item => !plan.removed_items.includes(item.path)),
      manual_items: plan.manual_items.filter(item => !plan.removed_items.includes(item.path)),
      removed_items: [],  // Clear removed_items
      excluded_items: plan.excluded_items,
      total_estimated_tokens: plan.total_estimated_tokens,
      summary: plan.summary,
    };
  },
}));