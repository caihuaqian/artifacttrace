//! RunFeedCard 类型定义
//!
//! 用于 TaskChannel 的 RUN Feed 展示模式

/// RUN 触发类型
export type TriggerType = 'user_input' | 'agent_request' | 'agent_return';

/// 正在执行的 ToolCall 信息
export interface RunningToolCall {
  /// Tool call ID
  id: string;
  /// Tool name
  name: string;
  /// 开始时间戳
  startedAt: number;
  /// 已执行时间（毫秒）
  durationMs?: number;
}

/// RUN Feed 卡片数据
export interface RunFeedCard {
  // 基本信息
  runId: string;
  agentId: string;
  agentName: string;
  agentAvatar?: string;
  status: 'pending' | 'running' | 'completed' | 'failed' | 'cancelled';

  // 触发信息
  triggerType: TriggerType;
  triggerContent: string;  // 请求内容（truncate 到 ~100 字符用于显示）
  originalPrompt?: string; // 原始完整 user message（用于复制）
  sourceAgentId?: string;  // agent_request 来源智能体
  sourceAgentName?: string;
  sourceAgentAvatar?: string;

  // 进度信息
  currentStep: number;     // 当前执行的 step 序号
  currentAction?: string;  // 当前动作描述（如 "调用工具 read_file"）
  totalSteps?: number;     // 已完成的总 step 数（completed 时使用）

  /// 正在执行的 ToolCall（用于取消/切后台功能）
  runningToolCall?: RunningToolCall;

  // 结果信息
  finalResponse?: string;  // 最终回复（truncate 到 ~200 字符）
  error?: string;          // 失败时的错误信息

  // 时间信息
  startedAt?: number;
  completedAt?: number;

  // Token 信息
  inputTokens?: number;
  outputTokens?: number;
}

/// 创建空的 RunFeedCard（用于初始化）
export function createEmptyFeedCard(runId: string): RunFeedCard {
  return {
    runId,
    agentId: '',
    agentName: '',
    status: 'pending',
    triggerType: 'user_input',
    triggerContent: '',
    currentStep: 0,
  };
}

/// Truncate 文本到指定长度
export function truncateText(text: string, maxLen: number): string {
  if (!text) return '';
  if (text.length <= maxLen) return text;
  return text.slice(0, maxLen) + '...';
}