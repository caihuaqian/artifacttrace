//! History API endpoints (Token Estimation & Compact)

import { getWsClient } from './ws';
import type { WsMessage } from './ws';
import type { RunStartContext } from './runApi';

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
  return response.payload as TokenEstimateResponse;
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