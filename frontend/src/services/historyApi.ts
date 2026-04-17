//! History API endpoints (Token Estimation & Compact)

import { getWsClient } from './ws';
import type { WsMessage } from './ws';
import type { RunStartContext } from './runApi';

export interface TokenEstimateResponse {
  system_prompt_tokens: number;
  history_summary_tokens: number;
  history_messages_tokens: number;
  user_input_tokens: number;
  context_tokens: number;
  total_tokens: number;
  has_summary: boolean;
  recent_messages_count: number;
}

export interface CompactResultResponse {
  summary_id: string | null;
  compacted_runs: number;
  original_tokens: number;
  summary_tokens: number;
  saved_tokens: number;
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