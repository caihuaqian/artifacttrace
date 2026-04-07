//! Artifact Trace 数据过滤工具
//!
//! 从 runs.history 返回的 TraceEvent 数组中筛选与特定 Artifact 相关的事件
//!
//! 核心逻辑：
//! 1. 检查 tool_call_completed 事件的 head.side_effects
//! 2. side_effects 中的 affected_data.data_id 是文件路径
//! 3. tail.inputs 记录了工具执行时的上游输入

/// 时间线项
export interface TimelineItem {
  time: number;
  stepType: 'created' | 'updated' | 'derived_from' | 'derived_to';
  executor: string;
  summary: string;
  inputs?: string[];
  impact: string;
  runId: string;
  stepId?: string;
  /// 原始事件数据，用于查看证据详情
  rawEvent: TraceEventLike;
}

/// 关系项（上游输入/下游派生）
export interface RelationItem {
  name: string;
  type: 'user_input' | 'artifact' | 'external';
  path?: string;
  relation: 'input_of' | 'output_of';
}

/// Artifact Trace 数据
export interface ArtifactTraceData {
  artifact: {
    name: string;
    path: string;
    status: 'active' | 'deleted';
  };
  summary: string;
  timeline: TimelineItem[];
  upstream: RelationItem[];
  downstream: RelationItem[];
}

/// TraceEvent 简化类型（只包含我们关心的字段）
interface TraceEventLike {
  event_type: string;
  timestamp?: number;
  agent_id?: string;
  agent_name?: string;
  run_id?: string;
  step_id?: string;
  tool_call_id?: string;
  /// 尾部信息（事件发生时的输入）
  tail?: {
    algorithm?: {
      algo_id?: string;
      algo_type?: string;
    };
    configuration?: {
      arguments?: Record<string, unknown>;
    };
    inputs?: DataRef[];
  };
  /// 头部信息（事件完成后的输出）
  head?: {
    duration_ms?: number;
    outputs?: DataRef[];
    side_effects?: SideEffect[];
    status?: string;
  };
}

interface SideEffect {
  effect_type?: string;  // "file_created" | "file_modified"
  affected_data?: DataRef;
}

interface DataRef {
  data_id?: string;      // 文件路径或数据ID
  data_type?: string;    // "file" | "user_input" | "text" | "tool_output"
  content?: string;      // 内容或路径
  ref_type?: string;     // "read" | "write" | "prompt_injection"
  size?: number;
}

/// 检查两个路径是否指向同一个文件
/// 处理相对路径和绝对路径的情况
function isSameFile(path1: string, path2: string): boolean {
  // 直接相等
  if (path1 === path2) return true;

  // 提取文件名比较
  const name1 = path1.split('/').pop() || path1;
  const name2 = path2.split('/').pop() || path2;

  // 如果文件名不同，肯定不是同一个文件
  if (name1 !== name2) return false;

  // 文件名相同，检查路径后缀
  // 例如: "outputs/report.md" 和 "/workspace/task/outputs/report.md"
  if (path1.endsWith('/' + path2) || path2.endsWith('/' + path1)) {
    return true;
  }

  // 检查是否是同一个相对路径的不同表示
  const parts1 = path1.split('/').filter(Boolean);
  const parts2 = path2.split('/').filter(Boolean);

  // 从后往前比较，看是否有相同的路径后缀
  let matchCount = 0;
  const minLen = Math.min(parts1.length, parts2.length);
  for (let i = 1; i <= minLen; i++) {
    if (parts1[parts1.length - i] === parts2[parts2.length - i]) {
      matchCount++;
    } else {
      break;
    }
  }

  // 如果后缀路径匹配度足够高，认为是同一个文件
  // 至少匹配文件名所在目录
  return matchCount >= 1;
}

/// 从 runs.history 的 events 中筛选与 artifact 相关的数据
export function filterEventsForArtifact(
  events: TraceEventLike[],
  artifactPath: string
): ArtifactTraceData {
  const timeline: TimelineItem[] = [];
  const upstreamMap = new Map<string, RelationItem>();

  const fileName = artifactPath.split('/').pop() || artifactPath;

  for (const event of events) {
    const timestamp = event.timestamp || 0;
    const agentName = event.agent_id || 'Unknown';
    const runId = event.run_id || '';
    const stepId = event.step_id;

    // 只处理 tool_call_completed 事件
    if (event.event_type !== 'tool_call_completed') continue;

    const algoId = event.tail?.algorithm?.algo_id || '';
    const sideEffects = event.head?.side_effects || [];

    // 检查 side_effects 中是否涉及目标文件
    for (const se of sideEffects) {
      const affectedPath = se.affected_data?.data_id || '';
      if (!affectedPath) continue;

      // 使用路径匹配函数检查是否是同一个文件
      if (!isSameFile(affectedPath, artifactPath)) continue;

      // 找到了！提取信息
      const effectType = se.effect_type || '';
      const stepType: TimelineItem['stepType'] =
        effectType === 'file_created' ? 'created' :
        effectType === 'file_modified' ? 'updated' : 'updated';

      // 提取上游输入（来自 tail.inputs）
      const inputs: string[] = [];
      const eventInputs = event.tail?.inputs || [];
      for (const input of eventInputs) {
        if (input.data_type === 'file' && input.data_id) {
          const inputPath = input.data_id;
          // 排除目标文件本身
          if (!isSameFile(inputPath, artifactPath)) {
            inputs.push(inputPath);

            // 添加到上游关系
            const inputName = inputPath.split('/').pop() || inputPath;
            upstreamMap.set(inputPath, {
              name: inputName,
              type: 'artifact',
              path: inputPath,
              relation: 'input_of',
            });
          }
        }
        // 用户输入也是上游
        if (input.data_type === 'user_input' && input.content) {
          // 可以记录用户消息作为上下文
        }
      }

      // 获取工具参数中的额外信息
      const args = event.tail?.configuration?.arguments || {};
      let impact = '';
      if (algoId === 'write_file') {
        const contentLength = typeof args.content === 'string' ? args.content.length : 0;
        impact = `写入 ${contentLength} 字节`;
      } else if (algoId === 'apply_patch') {
        impact = '应用补丁修改';
      } else {
        impact = effectType || '文件变更';
      }

      timeline.push({
        time: timestamp,
        stepType,
        executor: agentName,
        summary: `${algoId} ${stepType === 'created' ? '创建' : '更新'}文件`,
        inputs: inputs.length > 0 ? inputs : undefined,
        impact,
        runId,
        stepId,
        rawEvent: event,
      });

      // 只处理第一个匹配的 side_effect（通常一个工具调用只影响一个文件）
      break;
    }
  }

  // 按时间排序
  timeline.sort((a, b) => a.time - b.time);

  // 生成摘要
  const summary = generateSummary(timeline, fileName);

  return {
    artifact: {
      name: fileName,
      path: artifactPath,
      status: 'active',
    },
    summary,
    timeline,
    upstream: Array.from(upstreamMap.values()),
    downstream: [],
  };
}

/// 生成来路摘要
function generateSummary(timeline: TimelineItem[], fileName: string): string {
  if (timeline.length === 0) {
    return `${fileName} 暂无形成记录`;
  }

  const creators = new Set(timeline.map(t => t.executor));
  const steps = timeline.length;
  const createdStep = timeline.find(t => t.stepType === 'created');

  if (createdStep) {
    const createTime = formatTime(createdStep.time);
    if (creators.size === 1) {
      return `${fileName} 由 ${createdStep.executor} 于 ${createTime} 创建，历经 ${steps} 次变更`;
    }
    return `${fileName} 于 ${createTime} 创建，由 ${creators.size} 个 agent 协作完成，历经 ${steps} 次变更`;
  }

  return `${fileName} 有 ${steps} 条变更记录，涉及 ${creators.size} 个 agent`;
}

/// 格式化时间戳
function formatTime(timestamp: number): string {
  const date = new Date(timestamp);
  return date.toLocaleString('zh-CN', {
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
  });
}

/// 格式化时间线项的时间
export function formatTimelineTime(timestamp: number): string {
  const date = new Date(timestamp);
  return date.toLocaleString('zh-CN', {
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  });
}

/// 获取步骤类型的显示文本
export function getStepTypeText(stepType: TimelineItem['stepType']): string {
  switch (stepType) {
    case 'created':
      return '创建';
    case 'updated':
      return '更新';
    case 'derived_from':
      return '派生自';
    case 'derived_to':
      return '派生出';
    default:
      return '未知';
  }
}

/// 获取步骤类型的图标颜色
export function getStepTypeColor(stepType: TimelineItem['stepType']): string {
  switch (stepType) {
    case 'created':
      return 'var(--system-green)';
    case 'updated':
      return 'var(--system-blue)';
    case 'derived_from':
      return 'var(--system-orange)';
    case 'derived_to':
      return 'var(--system-purple)';
    default:
      return 'var(--text-secondary)';
  }
}