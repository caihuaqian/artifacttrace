//! Tools API endpoints

import { getWsClient } from './ws';
import type { WsMessage } from './ws';

export interface ToolInfo {
  name: string;
  description: string;
  source: 'builtin' | 'mcp';
  server?: string;
  original_name?: string;
}

export interface ToolsListResponse {
  tools: ToolInfo[];
  total: number;
}

export async function toolsList(): Promise<ToolsListResponse> {
  const response: WsMessage = await getWsClient().send('tools.list', {});
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as ToolsListResponse;
  }
  throw new Error('Invalid response');
}