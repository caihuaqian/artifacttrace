//! Activity types and conversion utilities
//!
//! Activity Feed 是用户友好的活动流视图，从 TraceEvent 转换而来
//! 只保留 5 类：用户消息、系统派工、agent状态、文件事件、结果

/// Activity 类型
export type ActivityType =
  | 'user_message'    // 用户消息
  | 'system_dispatch' // 系统派工
  | 'agent_status'    // agent 状态（开始/完成/失败）
  | 'file_event'      // 文件事件（创建/更新/删除）
  | 'agent_result';   // agent 完成结果

/// Activity 子类型
export type ActivitySubType =
  // agent_status
  | 'started'
  | 'completed'
  | 'failed'
  // file_event
  | 'file_created'
  | 'file_updated'
  | 'file_deleted'
  // system_dispatch
  | 'dispatched'
  | 'queued';

/// 单条 Activity
export interface ActivityItem {
  /// 唯一 ID
  id: string;
  /// 类型
  type: ActivityType;
  /// 子类型
  subType?: ActivitySubType;
  /// 时间戳
  timestamp: number;
  /// 行动者（用户/agent名）
  actor: string;
  /// 显示文本
  text: string;
  /// 关联文件
  relatedFile?: string;
  /// 关联 Run ID
  relatedRunId?: string;
  /// 是否选中状态（用于点击高亮）
  isSelected?: boolean;
  /// Token 使用量（仅在 run_completed/run_failed 时有值）
  tokenUsage?: {
    input: number;
    output: number;
  };
}

import type { TraceEvent } from '../services/api';

/// 文件相关工具列表
const FILE_TOOLS = ['write_file', 'apply_patch', 'delete_file', 'copy_file', 'move_file'];

/// 将 TraceEvent 转换为 ActivityItem
export function traceEventToActivity(event: TraceEvent, agents: { id: string; name: string }[]): ActivityItem | null {
  const agentName = agents.find(a => a.id === event.agent_id)?.name || event.agent_id || 'Agent';

  switch (event.event_type) {
    case 'run_started': {
      // run_started 不创建 activity，系统派工消息在 store 中处理
      return null;
    }

    case 'model_call_started': {
      // model_call_started 不再创建用户消息
      // 用户消息在发送时已经创建
      return null;
    }

    case 'tool_call_completed': {
      const toolName = event.tail?.algorithm?.algo_id;
      if (!toolName) return null;

      // 文件相关工具
      if (FILE_TOOLS.includes(toolName)) {
        const args = event.tail?.configuration?.arguments as Record<string, unknown> | undefined;
        const path = args?.path as string | undefined;

        if (path) {
          const fileName = path.split('/').pop() || path;
          let text = '';
          let subType: ActivitySubType = 'file_created';

          if (toolName === 'write_file') {
            // 检查 side_effects 判断是创建还是更新
            const sideEffects = event.head?.side_effects;
            const hasFileCreated = sideEffects?.some((se: { effect_type?: string }) => se.effect_type === 'file_created');
            const hasFileModified = sideEffects?.some((se: { effect_type?: string }) => se.effect_type === 'file_modified');

            if (hasFileCreated) {
              text = `创建了 ${fileName}`;
              subType = 'file_created';
            } else if (hasFileModified) {
              text = `更新了 ${fileName}`;
              subType = 'file_updated';
            } else {
              text = `写入了 ${fileName}`;
              subType = 'file_updated';
            }
          } else if (toolName === 'apply_patch') {
            text = `编辑了 ${fileName}`;
            subType = 'file_updated';
          } else if (toolName === 'delete_file') {
            text = `删除了 ${fileName}`;
            subType = 'file_deleted';
          } else if (toolName === 'copy_file') {
            text = `复制了 ${fileName}`;
            subType = 'file_created';
          } else if (toolName === 'move_file') {
            text = `移动了 ${fileName}`;
            subType = 'file_updated';
          }

          return {
            id: `activity-${event.event_id}`,
            type: 'file_event',
            subType,
            timestamp: event.timestamp,
            actor: agentName,
            text,
            relatedFile: path,
            relatedRunId: event.run_id,
          };
        }
      }
      return null;
    }

    case 'run_completed': {
      // 获取输出文本
      const outputs = event.head?.outputs;
      let resultText = '已完成';
      if (outputs && Array.isArray(outputs)) {
        const textOutput = outputs.find((out: { data_type?: string; content?: string }) => out.data_type === 'text' && out.content);
        if (textOutput?.content) {
          // 截取前 50 字符
          const content = textOutput.content;
          resultText = content.length > 50 ? content.slice(0, 50) + '...' : content;
        }
      }

      // Extract token usage
      const tokenUsage = event.head?.token_usage ? {
        input: (event.head.token_usage as { input: number; output: number }).input || 0,
        output: (event.head.token_usage as { input: number; output: number }).output || 0,
      } : undefined;

      return {
        id: `activity-${event.event_id}`,
        type: 'agent_result',
        subType: 'completed',
        timestamp: event.timestamp,
        actor: agentName,
        text: resultText,
        relatedRunId: event.run_id,
        tokenUsage,
      };
    }

    case 'run_failed': {
      const errorMsg = event.head?.error || '失败了';

      // Extract token usage
      const tokenUsage = event.head?.token_usage ? {
        input: (event.head.token_usage as { input: number; output: number }).input || 0,
        output: (event.head.token_usage as { input: number; output: number }).output || 0,
      } : undefined;

      return {
        id: `activity-${event.event_id}`,
        type: 'agent_status',
        subType: 'failed',
        timestamp: event.timestamp,
        actor: agentName,
        text: `失败: ${errorMsg}`,
        relatedRunId: event.run_id,
        tokenUsage,
      };
    }

    default:
      return null;
  }
}

/// 从用户输入文本解析 @mentions
export function parseMentions(text: string, agents: { id: string; name: string }[]): string[] {
  const mentionRegex = /@(\S+)/g;
  const matches = text.match(mentionRegex) || [];
  const mentionedNames: string[] = [];

  for (const match of matches) {
    const name = match.slice(1);
    const agent = agents.find(a => a.name === name || a.id === name);
    if (agent) {
      mentionedNames.push(agent.name);
    }
  }

  return mentionedNames;
}

/// 创建系统派工 Activity
export function createDispatchActivity(
  mentionedAgents: string[],
  runIds: string[],
  timestamp: number
): ActivityItem {
  const count = mentionedAgents.length;
  const agentList = mentionedAgents.join('、');
  const text = count > 0 ? `已派发给 ${count} 个 agent: ${agentList}` : '已派发';

  return {
    id: `dispatch-${timestamp}`,
    type: 'system_dispatch',
    subType: 'dispatched',
    timestamp,
    actor: '系统',
    text,
    relatedRunId: runIds[0],
  };
}