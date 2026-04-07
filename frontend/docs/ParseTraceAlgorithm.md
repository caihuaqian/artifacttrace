# TraceEvent 解析算法

本文档描述 `parseTraceEventsToMessages` 和 `handleRealtimeTraceEvent` 算法的实现细节。

## 概述

TraceEvent 是 ArtifactTrace 框架的核心事件类型，记录 Agent 执行过程中的所有关键动作。前端需要将这些事件转换为用户友好的聊天消息格式。

## 数据结构

### TraceEvent

```typescript
interface TraceEvent {
  event_id: string;
  event_type: string;
  timestamp: number;
  run_id: string;
  step_id?: string;
  agent_id?: string;
  task_id?: string;
  content?: string;
  tail?: {
    inputs?: DpmlDataRef[];
    outputs?: DpmlDataRef[];
    algorithm?: { algo_id: string };
    configuration?: Record<string, any>;
  };
  head?: {
    inputs?: DpmlDataRef[];
    outputs?: DpmlDataRef[];
    error?: string;
  };
}
```

### ChatMessage

```typescript
interface ChatMessage {
  id: string;
  role: 'user' | 'assistant' | 'system';
  content: string;
  timestamp: number;
  runId: string;
}
```

## parseTraceEventsToMessages 算法

### 目的

将历史 TraceEvent 数组转换为 ChatMessage 列表，用于显示聊天历史。

### 处理流程

```
输入: events: TraceEvent[], runIdPrefix: string
输出: ChatMessage[]

1. 初始化 messages = [], userMessageAdded = false

2. 遍历每个 event:
   - 生成消息ID: msgId = `${runIdPrefix}-${event.event_id}`

   - 根据 event_type 分发处理:

   a) model_call_started:
      - 仅在首次调用时提取用户输入
      - 从 tail.inputs 中查找 data_type === 'user_input'
      - 创建 user 角色消息

   b) model_call_completed:
      - 从 head.outputs 提取响应
      - 优先查找 text 类型输出 → 创建 assistant 消息
      - 否则查找 tool_call_request → 创建工具调用提示消息

   c) tool_call_started:
      - 从 tail.algorithm.algo_id 获取工具名
      - 从 tail.configuration.arguments 获取参数
      - 创建 system 消息: "🔧 toolName(args)"

   d) tool_call_completed:
      - 从 head.outputs 查找 tool_output
      - 或从 content 字段获取结果
      - 创建 system 消息: "✓ toolName: result"

   e) tool_call_failed:
      - 从 head.error 获取错误信息
      - 创建 system 消息: "✗ toolName 失败: error"

   f) model_call_chunk:
      - 不处理（实时流式消息，不在历史记录中）

3. 返回 messages
```

### 消息角色映射

| Event Type | ChatMessage Role | 前缀 |
|------------|-----------------|------|
| model_call_started (user_input) | user | - |
| model_call_completed (text) | assistant | - |
| model_call_completed (tool_call_request) | assistant | - |
| tool_call_started | system | 🔧 |
| tool_call_completed | system | ✓ |
| tool_call_failed | system | ✗ |

## handleRealtimeTraceEvent 算法

### 目的

处理实时 TraceEvent，更新当前消息列表（支持流式输出）。

### 关键概念: Placeholder 消息

为了支持流式输出，我们使用一个特殊的占位消息：

```typescript
{
  id: `stream-${runId}`,
  role: 'assistant',
  content: '...',  // 初始占位符
}
```

### 处理流程

```
输入: messages: ChatMessage[], event: TraceEvent, currentRunId: string | null
输出: ChatMessage[] (更新后)

1. 检查 run_id 是否匹配当前 run（不匹配则忽略）

2. 根据 event_type 分发处理:

   a) model_call_chunk:
      - 查找占位消息 placeholderId = `stream-${event.run_id}`
      - 如果找到: 追加 content 到占位消息
      - 如果未找到: 创建新的占位消息

   b) tool_call_started:
      - 查找占位消息
      - 如果占位消息有内容（非 "..."）:
        - 将占位内容转为正式 assistant 消息
        - 插入 tool 消息
        - 重置占位消息
      - 否则:
        - 在占位消息前插入 tool 消息

   c) tool_call_completed:
      - 创建结果消息
      - 在占位消息前插入

   d) tool_call_failed:
      - 创建错误消息
      - 在占位消息前插入
```

### 示例

**场景: 用户发送消息，模型回复并调用工具**

```
初始状态: []

1. model_call_started (user_input: "hello")
   → [{ id: 'msg-user', role: 'user', content: 'hello' }]

2. 创建占位消息
   → [..., { id: 'stream-run123', role: 'assistant', content: '...' }]

3. model_call_chunk: "Let me"
   → [..., { id: 'stream-run123', role: 'assistant', content: 'Let me' }]

4. model_call_chunk: " help"
   → [..., { id: 'stream-run123', role: 'assistant', content: 'Let me help' }]

5. tool_call_started (tool: read_file)
   - 将占位内容转为正式消息
   - 插入 tool 消息
   → [
      { role: 'user', content: 'hello' },
      { role: 'assistant', content: 'Let me help' },
      { role: 'system', content: '🔧 执行工具: read_file' },
      { id: 'stream-run123', content: '' }  // 重置
     ]

6. tool_call_completed (result: "file content...")
   → [
      ...,
      { role: 'system', content: '✓ read_file: file content...' },
      { id: 'stream-run123', content: '' }
     ]

7. model_call_chunk: "Here is"
   → [..., { id: 'stream-run123', content: 'Here is' }]

8. model_call_completed (text: "Here is the answer...")
   → 最终消息列表
```

## 设计决策

### 为什么 user_input 只在第一个 model_call_started 提取？

一个 Run 可能包含多次模型调用（多轮对话或工具调用后继续），但用户的原始输入只在第一次调用时存在。后续调用是模型根据工具结果继续生成，不包含新的用户输入。

### 为什么需要占位消息？

实时流式输出需要：
1. 显示 "正在输入" 状态
2. 逐步追加内容，避免频繁创建新消息
3. 在工具调用时保留已输出的文本

### 为什么 tool 消息插入在占位消息之前？

当模型在输出中途调用工具时：
- 已输出的文本应作为独立消息保留
- 工具消息在已输出文本之后
- 占位消息重置，用于后续继续输出

## 注意事项

1. **事件过滤**: `parseTraceEventsToMessages` 不处理 `model_call_chunk`，因为流式事件不持久化
2. **run_id 检查**: 实时处理时必须验证事件属于当前 run
3. **不可变更新**: 所有消息列表更新使用展开运算符，确保 React 重新渲染