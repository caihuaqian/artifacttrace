//! RunFeedCard 解析工具
//!
//! 将 TraceEvent 转换/更新为 RunFeedCard

import type { TraceEvent } from '../services/api';
import type { RunFeedCard, TriggerType } from '../types/runFeed';
import { truncateText } from '../types/runFeed';

/// Agent info for enriching feed cards
export interface AgentInfo {
  id: string;
  name: string;
  avatar?: string;
}

/// 从 inputs 提取触发类型
function extractTriggerType(event: TraceEvent): TriggerType {
  const inputs = event.tail?.inputs;
  if (!inputs || !Array.isArray(inputs)) return 'user_input';

  const hasUserInput = inputs.some((inp: any) => inp.data_type === 'user_input');
  const hasAgentRequest = inputs.some((inp: any) => inp.data_type === 'agent_request');
  const hasAgentResult = inputs.some((inp: any) => inp.data_type === 'agent_result');

  if (hasAgentRequest) return 'agent_request';
  if (hasAgentResult) return 'agent_return';
  if (hasUserInput) return 'user_input';
  return 'user_input';
}

/// 从 inputs 提取完整触发内容（用于复制）
function extractOriginalPrompt(event: TraceEvent): string {
  const inputs = event.tail?.inputs;
  if (!inputs || !Array.isArray(inputs)) return '';

  // 按优先级提取完整内容
  const userInput = inputs.find((inp: any) => inp.data_type === 'user_input');
  if (userInput?.content) return userInput.content;

  const agentRequest = inputs.find((inp: any) => inp.data_type === 'agent_request');
  if (agentRequest?.content) return agentRequest.content;

  const agentResult = inputs.find((inp: any) => inp.data_type === 'agent_result');
  if (agentResult?.content) return agentResult.content;

  return '';
}

/// 从 inputs 提取触发内容（truncate 用于显示）
function extractTriggerContent(event: TraceEvent): string {
  const original = extractOriginalPrompt(event);
  return truncateText(original, 100);
}

/// 从 inputs 提取 source agent 信息（agent_request 类型）
function extractSourceAgent(event: TraceEvent, agentMap: Map<string, AgentInfo>): {
  sourceAgentId?: string;
  sourceAgentName?: string;
  sourceAgentAvatar?: string;
} {
  const inputs = event.tail?.inputs;
  if (!inputs || !Array.isArray(inputs)) return {};

  const agentRequest = inputs.find((inp: any) => inp.data_type === 'agent_request');
  if (agentRequest) {
    // caller_agent_id is the actual source agent (e.g., "阿排")
    const callerAgentId = (agentRequest as any).caller_agent_id || '';
    const sourceAgent = agentMap.get(callerAgentId);
    return {
      sourceAgentId: callerAgentId,
      sourceAgentName: sourceAgent?.name || callerAgentId,
      sourceAgentAvatar: sourceAgent?.avatar,
    };
  }

  const agentResult = inputs.find((inp: any) => inp.data_type === 'agent_result');
  if (agentResult) {
    // For agent_result, the source is the child agent that completed
    const callerAgentId = (agentResult as any).caller_agent_id || '';
    const sourceAgent = agentMap.get(callerAgentId);
    return {
      sourceAgentId: callerAgentId,
      sourceAgentName: sourceAgent?.name || callerAgentId,
      sourceAgentAvatar: sourceAgent?.avatar,
    };
  }

  return {};
}

/// 从 outputs 提取最终回复
function extractFinalResponse(event: TraceEvent): string {
  const outputs = event.head?.outputs;
  if (!outputs || !Array.isArray(outputs)) return '';

  const textOutput = outputs.find((out: any) => out.data_type === 'text');
  if (textOutput?.content) return truncateText(textOutput.content, 200);

  return '';
}

/// 从 events 统计步骤数量 (tool_call + model_call)
function countSteps(events: TraceEvent[]): number {
  // Each model_call is one step
  const modelCalls = events.filter(e =>
    e.event_type === 'model_call_completed'
  ).length;
  // Each tool_call is one step
  const toolCalls = events.filter(e =>
    e.event_type === 'tool_call_completed'
  ).length;
  return modelCalls + toolCalls;
}

/// 从 run events 构建 RunFeedCard
export function buildFeedCardFromEvents(
  events: TraceEvent[],
  runId: string,
  agentMap: Map<string, AgentInfo>
): RunFeedCard | null {
  if (!events || events.length === 0) return null;

  // 获取 agent info
  const firstEvent = events[0];
  const agentId = firstEvent.agent_id || '';
  const agentInfo = agentMap.get(agentId);
  console.log('[buildFeedCardFromEvents] runId:', runId, 'agent_id:', agentId, 'agentInfo:', agentInfo);

  const card: RunFeedCard = {
    runId,
    agentId,
    agentName: agentInfo?.name || agentId,
    agentAvatar: agentInfo?.avatar,
    status: 'pending',
    triggerType: 'user_input',
    triggerContent: '',
    currentStep: 0,
    startedAt: firstEvent.timestamp,
  };
  console.log('[buildFeedCardFromEvents] card.agentAvatar:', card.agentAvatar);

  // 遍历 events 填充信息
  let stepCount = 0;
  for (const event of events) {
    switch (event.event_type) {
      case 'run_started':
        card.status = 'running';
        card.startedAt = event.timestamp;
        break;

      case 'model_call_started':
        card.triggerType = extractTriggerType(event);
        card.triggerContent = extractTriggerContent(event);
        card.originalPrompt = extractOriginalPrompt(event);
        const sourceInfo = extractSourceAgent(event, agentMap);
        card.sourceAgentId = sourceInfo.sourceAgentId;
        card.sourceAgentName = sourceInfo.sourceAgentName;
        card.sourceAgentAvatar = sourceInfo.sourceAgentAvatar;
        stepCount++;
        card.currentStep = stepCount;
        break;

      case 'tool_call_started':
        const toolName = event.tail?.algorithm?.algo_id || '工具';
        const toolCallId = event.tool_call_id || '';
        card.currentAction = `调用 ${toolName}`;
        // Set running tool call info (only for last tool_call_started in history)
        if (toolCallId) {
          card.runningToolCall = {
            id: toolCallId,
            name: toolName,
            startedAt: event.timestamp,
          };
        }
        break;

      case 'tool_call_completed':
      case 'tool_call_failed':
        card.currentAction = undefined;
        card.runningToolCall = undefined;  // Clear running tool call
        break;

      case 'model_call_completed':
        card.finalResponse = extractFinalResponse(event);
        card.currentAction = undefined;  // 清除当前动作
        break;

      case 'run_completed':
        card.status = 'completed';
        card.totalSteps = countSteps(events);
        card.completedAt = event.timestamp;
        card.currentAction = undefined;
        break;

      case 'run_failed':
        card.status = 'failed';
        card.error = event.head?.error || '执行失败';
        card.completedAt = event.timestamp;
        card.currentAction = undefined;
        break;

      case 'run_cancelled':
        card.status = 'cancelled';
        card.error = event.head?.error || '用户取消';
        card.completedAt = event.timestamp;
        card.currentAction = undefined;
        break;
    }
  }

  // 如果没有 run_completed，根据最后事件推断状态
  if (card.status === 'pending' || card.status === 'running') {
    const lastEvent = events[events.length - 1];
    if (lastEvent.event_type === 'model_call_completed') {
      // 有 model_call_completed 但没有 run_completed，可能是历史数据
      card.status = 'completed';
      card.totalSteps = countSteps(events);
    }
  }

  return card;
}

/// 处理实时 TraceEvent，更新 RunFeedCard
export function updateFeedCardFromEvent(
  card: RunFeedCard,
  event: TraceEvent,
  agentMap: Map<string, AgentInfo>
): RunFeedCard {
  const updated = { ...card };

  switch (event.event_type) {
    case 'run_started':
      updated.status = 'running';
      updated.startedAt = event.timestamp;
      updated.agentId = event.agent_id || card.agentId;
      const agentInfo = agentMap.get(updated.agentId);
      if (agentInfo) {
        updated.agentName = agentInfo.name;
        updated.agentAvatar = agentInfo.avatar;
      }
      break;

    case 'model_call_started':
      updated.triggerType = extractTriggerType(event);
      updated.triggerContent = extractTriggerContent(event);
      updated.originalPrompt = extractOriginalPrompt(event);
      updated.currentStep = (updated.currentStep || 0) + 1;  // model_call is a step
      const sourceInfo = extractSourceAgent(event, agentMap);
      updated.sourceAgentId = sourceInfo.sourceAgentId;
      updated.sourceAgentName = sourceInfo.sourceAgentName;
      updated.sourceAgentAvatar = sourceInfo.sourceAgentAvatar;
      break;

    case 'tool_call_started':
        const toolName = event.tail?.algorithm?.algo_id || '工具';
        const toolCallId = event.tool_call_id || '';
        updated.currentAction = `调用 ${toolName}`;
        // Set running tool call info
        if (toolCallId) {
          updated.runningToolCall = {
            id: toolCallId,
            name: toolName,
            startedAt: event.timestamp,
          };
        }
        break;

      case 'tool_call_completed':
      case 'tool_call_failed':
        updated.currentAction = undefined;
        updated.runningToolCall = undefined;  // Clear running tool call
        break;

    case 'model_call_completed':
      updated.finalResponse = extractFinalResponse(event);
      updated.currentAction = undefined;
      break;

    case 'run_completed':
      updated.status = 'completed';
      updated.totalSteps = updated.currentStep;
      updated.completedAt = event.timestamp;
      updated.currentAction = undefined;
      break;

    case 'run_failed':
      updated.status = 'failed';
      updated.error = event.head?.error || '执行失败';
      updated.completedAt = event.timestamp;
      updated.currentAction = undefined;
      break;

    case 'run_cancelled':
      updated.status = 'cancelled';
      updated.error = event.head?.error || '用户取消';
      updated.completedAt = event.timestamp;
      updated.currentAction = undefined;
      break;
  }

  return updated;
}

/// 从多个 runs 批量构建 FeedCards（用于加载历史）
export function buildFeedCardsFromHistory(
  runs: Array<{ id: string; events?: TraceEvent[]; status: string }>,
  agents: AgentInfo[]
): RunFeedCard[] {
  console.log('[buildFeedCardsFromHistory] agents:', agents);
  // Build agent map with both id and name as keys (agent_id could be name or id)
  const agentMap = new Map<string, AgentInfo>();
  for (const agent of agents) {
    console.log('[buildFeedCardsFromHistory] adding agent to map:', agent.id, agent.name, agent.avatar);
    agentMap.set(agent.id, agent);
    agentMap.set(agent.name, agent);  // Also allow lookup by name
  }
  console.log('[buildFeedCardsFromHistory] agentMap keys:', Array.from(agentMap.keys()));

  const cards: RunFeedCard[] = [];
  for (const run of runs) {
    if (run.events && run.events.length > 0) {
      const card = buildFeedCardFromEvents(run.events, run.id, agentMap);
      if (card) {
        // 如果 run.status 是 running，保持 running 状态
        if (run.status === 'running') {
          card.status = 'running';
        }
        cards.push(card);
      }
    }
  }

  // 按时间排序，最新的在前
  return cards.sort((a, b) => (b.startedAt || 0) - (a.startedAt || 0));
}