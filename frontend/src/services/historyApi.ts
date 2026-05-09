//! History API endpoints (Token Estimation & Compact)

import { getWsClient } from './ws';
import type { WsMessage } from './ws';
import type { RunStartContext } from './runApi';

//! Injection Plan Types

/// Inject mode enum
export type InjectMode = 'full' | 'excerpt' | 'none';

/// Excerpt strategy enum
export type ExcerptStrategy = 'head_tail' | 'selected_window';

/// Single injection item
export interface InjectionItem {
  path: string;
  inject_mode: InjectMode;
  reason: string;
  estimated_tokens: number;
  excerpt_strategy?: ExcerptStrategy;
  score: number;
}

/// Excluded item (sensitive file)
export interface ExcludedItem {
  path: string;
  reason: string;
}

/// Injection Plan
export interface InjectionPlan {
  task_items: InjectionItem[];
  working_items: InjectionItem[];
  manual_items: InjectionItem[];
  removed_items: string[];
  excluded_items: ExcludedItem[];
  total_estimated_tokens: number;
  summary: string;
}

//! Token Estimate Response - Layer breakdown
export interface TokenEstimateResponse {
  //! Layer 1: Identity tokens
  identity_tokens: number;
  //! Layer 2: History Summary tokens
  history_summary_tokens: number;
  //! Layer 3: Recent History tokens
  recent_history_tokens: number;
  //! Layer 4: Task Context tokens
  task_context_tokens: number;
  //! Layer 5: Environment tokens
  environment_tokens: number;
  //! Layer 6: Working Set tokens
  working_set_tokens: number;
  //! Layer 7: User Question tokens
  user_question_tokens: number;
  //! Total tokens
  total_tokens: number;
  //! Layer breakdown object
  layer_breakdown: {
    layer1_identity: number;
    layer2_history_summary: number;
    layer3_recent_history: number;
    layer4_task_context: number;
    layer5_environment: number;
    layer6_working_set: number;
    layer7_user_question: number;
  };
  //! Has history summary
  has_history_summary: boolean;
  //! Recent messages count
  recent_messages_count: number;
}

/// Full estimate response (with injection_plan)
export interface EstimateResponse {
  injection_plan: InjectionPlan;
  token_stats: TokenEstimateResponse;
  warnings: string[];
  estimated_duration_ms: number;
}

export interface CompactResultResponse {
  compact_id: string | null;
  status: 'pending' | 'skipped' | 'completed' | 'failed';
  summary_id?: string | null;
  compacted_runs?: number;
  original_tokens?: number;
  summary_tokens?: number;
  saved_tokens?: number;
  message?: string;
}

/// runs.estimate - Get default InjectionPlan and token estimation
export async function runsEstimate(
  taskId: string,
  agentId: string,
  userInput?: string,
  context?: RunStartContext,
  historyMode?: string
): Promise<EstimateResponse> {
  const response = await getWsClient().send('runs.estimate', {
    task_id: taskId,
    agent_id: agentId,
    user_input: userInput,
    context,
    history_mode: historyMode,
  });
  return response.payload as EstimateResponse;
}

/// estimateTokens - Legacy function for backward compatibility
/// (Now returns the same response but without injection_plan structure)
export async function estimateTokens(
  taskId: string,
  agentId: string,
  userInput?: string,
  context?: RunStartContext,
  historyMode?: string
): Promise<TokenEstimateResponse> {
  const response = await getWsClient().send('runs.estimate', {
    task_id: taskId,
    agent_id: agentId,
    user_input: userInput,
    context,
    history_mode: historyMode,
  });
  // Extract token_stats from the new response
  const payload = response.payload as EstimateResponse;
  return payload.token_stats;
}

//! Compact history messages via WebSocket (120s timeout for LLM)
export async function compactHistory(
  taskId: string,
  agentId?: string,
  keepRecent: number = 5
): Promise<CompactResultResponse> {
  const response: WsMessage = await getWsClient().send('history.compact', {
    task_id: taskId,
    agent_id: agentId,
    keep_recent: keepRecent,
  }, 120000);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as CompactResultResponse;
  }
  throw new Error('Invalid response');
}