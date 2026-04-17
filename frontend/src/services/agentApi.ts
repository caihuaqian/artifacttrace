//! Agent API endpoints

import { getWsClient } from './ws';
import type { WsMessage } from './ws';

export interface ToolPermissions {
  mode: 'all' | 'whitelist' | 'blacklist';
  allowed: string[];
  denied: string[];
}

export interface AgentMetadata {
  version: string;
  createdAt?: string;
  createdBy?: string;
}

export interface Agent {
  id: string;
  name: string;
  description?: string;
  avatar?: string;
  defaultModel?: string;
  toolPermissions: ToolPermissions;
  metadata: AgentMetadata;
}

export interface AgentHistoryRun {
  id: string;
  status: string;
  preview: string;
  created_at?: string;
}

export interface AgentHistoryMessage {
  role: 'user' | 'assistant';
  content: string;
}

export async function agentsList(): Promise<Agent[]> {
  const response: WsMessage = await getWsClient().send('agents.list', {});
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { agents: Agent[] };
    return payload.agents || [];
  }
  return [];
}

export async function agentsGet(agentId: string): Promise<Agent> {
  const response: WsMessage = await getWsClient().send('agents.get', { agent_id: agentId });
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { agent: Agent };
    return payload.agent;
  }
  throw new Error('Invalid response');
}

export interface AgentsCreateParams {
  name: string;
  description?: string;
  avatar?: string;
  default_model?: string;
  tool_permissions?: ToolPermissions;
}

export async function agentsCreate(params: AgentsCreateParams): Promise<Agent> {
  const response: WsMessage = await getWsClient().send('agents.create', params);
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { agent: Agent };
    return payload.agent;
  }
  throw new Error('Invalid response');
}

export async function agentsHistory(agentId: string): Promise<AgentHistoryRun[]> {
  const response: WsMessage = await getWsClient().send('agents.history', { agent_id: agentId });
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { runs: AgentHistoryRun[] };
    return payload.runs || [];
  }
  return [];
}

export async function agentsHistoryMessages(agentId: string, runId: string): Promise<AgentHistoryMessage[]> {
  const response: WsMessage = await getWsClient().send('agents.history', { agent_id: agentId, run_id: runId });
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { messages: AgentHistoryMessage[] };
    return payload.messages || [];
  }
  return [];
}

//! Update/Delete agents (from settingsApi types)
import type { AgentUpdateParams, AgentUpdateResponse } from '../types/settings';

export async function agentsUpdate(params: AgentUpdateParams): Promise<AgentUpdateResponse> {
  const response: WsMessage = await getWsClient().send('agents.update', params);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as AgentUpdateResponse;
  }
  throw new Error('Invalid response');
}

export async function agentsDelete(agentId: string): Promise<{ success: boolean }> {
  const response: WsMessage = await getWsClient().send('agents.delete', { agent_id: agentId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as { success: boolean };
  }
  throw new Error('Invalid response');
}