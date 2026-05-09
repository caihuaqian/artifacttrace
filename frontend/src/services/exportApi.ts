//! Export Prompt API endpoint

import { getWsClient } from './ws';
import type { WsMessage } from './ws';
import type { RunStartContext } from './runApi';
import type { InjectionPlan } from './historyApi';

export interface ExportPromptParams {
  task_id: string;
  agent_id?: string;
  user_input?: string;  // 用户当前输入（Layer 7）
  context?: RunStartContext;
  history_limit?: number;
  injection_plan?: InjectionPlan;  // 上下文注入计划
}

export interface ExportPromptResult {
  markdown: string;
  bytes: number;
}

export async function tasksExportPrompt(params: ExportPromptParams): Promise<ExportPromptResult> {
  const response: WsMessage = await getWsClient().send('tasks.export_prompt', params);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as ExportPromptResult;
  }
  throw new Error('Invalid response');
}