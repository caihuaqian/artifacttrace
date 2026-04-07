# TODO.TRACE.md - ArtifactTrace 交互式 Trace 界面实现计划

## 概述

基于 `run_file_relations` 表和 `trace.jsonl` 文件，构建一个交互式 Trace 界面：
- **图探索**：展示 Run 与 Data 之间的关系
- **详情阅读**：查看 Run 执行过程、文件内容、对话内容
- **复制操作**：低摩擦的复制能力贯穿全程

---

## Phase 1: 数据层 (Backend)

### 1.1 API 设计

#### 新增 WebSocket API 方法

| 方法 | 说明 | 参数 |
|------|------|------|
| `trace.get_artifact_trace` | 获取 artifact 的完整 trace | `artifact_id` 或 `path` |
| `trace.get_run_detail` | 获取 run 详情 + 消息流 | `run_id`, `task_id` |
| `trace.get_file_content` | 获取文件内容 | `task_id`, `path` |
| `trace.get_conversation` | 获取对话上下文 | `run_id`, `data_id` |

#### `trace.get_artifact_trace` 返回结构

```json
{
  "artifact": {
    "id": "art_xxx",
    "path": "outputs/report.md",
    "task_id": "03-31-test"
  },
  "produced_by": [
    {
      "run_id": "run_xxx",
      "step_id": "step_1",
      "relation_type": "write"
    }
  ],
  "used_by": [
    {
      "run_id": "run_yyy",
      "step_id": "step_2",
      "relation_type": "read"
    }
  ],
  "runs": [
    {
      "run_id": "run_xxx",
      "task_id": "03-31-test",
      "agent_id": "小蜗牛",
      "status": "completed",
      "started_at": 1234567890,
      "finished_at": 1234567900
    }
  ]
}
```

### 1.2 后端实现

- [ ] `crates/api/src/ws/methods/trace.rs` - 新增 trace 方法处理
- [ ] `crates/api/src/ws/message.rs` - 新增 `MSG_TRACE_*` 常量
- [ ] `crates/indexer/src/store.rs` - 新增查询方法
  - `get_artifact_trace(data_id)` - 获取 artifact 的上下游关系
  - `get_run_relations(run_id)` - 获取 run 的所有关系
  - `get_run_inputs(run_id)` - 获取 run 的输入
  - `get_run_outputs(run_id)` - 获取 run 的输出

---

## Phase 2: 前端路由与布局

### 2.1 路由配置

- [ ] 在 `App.tsx` 添加 `/trace` 路由
- [ ] 支持 URL hash 参数：`/trace#artifact_id` 或 `/trace?path=xxx&task_id=xxx`

### 2.2 页面布局

采用 **两栏布局**（MVP）：
- **左侧 (40%)**：详情面板
- **右侧 (60%)**：Trace 图主画布

```
┌─────────────────────────────────────────────────────────────┐
│  Trace / report.md                           [Back] [Reset] │
├─────────────────────────┬───────────────────────────────────┤
│                         │                                    │
│   Detail Panel          │     Trace Graph Canvas            │
│   (固定宽度，可滚动)      │     (可缩放、可拖拽)              │
│                         │                                    │
│   ┌───────────────────┐ │     ┌───────┐    ┌───────┐       │
│   │ Header            │ │     │ Run 1 │───▶│ File  │       │
│   │ Actions           │ │     └───────┘    └───────┘       │
│   │ Content           │ │          │                        │
│   │ Related Summary   │ │          ▼                        │
│   └───────────────────┘ │     ┌───────┐                    │
│                         │     │ Run 2 │                    │
│                         │     └───────┘                    │
└─────────────────────────┴───────────────────────────────────┘
```

### 2.3 组件结构

```
frontend/src/
├── pages/
│   └── Trace.tsx              # Trace 主页面
├── components/
│   ├── TraceGraph.tsx         # 图可视化组件
│   ├── TraceDetailPanel.tsx   # 详情面板容器
│   ├── detail/
│   │   ├── RunDetail.tsx      # Run 详情查看器
│   │   ├── FileDetail.tsx     # 文件详情查看器
│   │   └── MessageDetail.tsx  # 对话消息查看器
│   └── trace/
│       ├── TraceNode.tsx      # 图节点组件
│       └── TraceEdge.tsx      # 图边组件
└── services/
    └── api.ts                 # 新增 trace API
```

---

## Phase 3: Artifacts 页面集成

### 3.1 表格 Action 列

- [ ] 在 `ArtifactList.tsx` 的 action 列添加 "Trace" 按钮
- [ ] 点击后跳转到 `/trace#artifact_id`

### 3.2 API 修改

- [ ] `artifacts.global_list` 返回数据中包含 `id` 字段（用于 trace 跳转）

---

## Phase 4: Trace 图实现

### 4.1 图数据结构

```typescript
interface TraceNode {
  id: string;
  type: 'run' | 'file' | 'user_input' | 'model_output' | 'tool_output';
  label: string;
  data: {
    run_id?: string;
    task_id?: string;
    path?: string;
    data_id?: string;
    data_type?: string;
  };
}

interface TraceEdge {
  id: string;
  source: string;
  target: string;
  type: 'read' | 'write' | 'modify';
}
```

### 4.2 图渲染

- [ ] 使用 React Flow 或类似库渲染图
- [ ] 节点类型区分：
  - Run 节点：圆角矩形，显示 run_id 简写
  - File 节点：矩形，显示文件名
  - User Input 节点：圆形
  - Model Output 节点：菱形
- [ ] 边类型区分：
  - read：虚线箭头
  - write：实线箭头
  - modify：加粗实线

### 4.3 图交互

- [ ] 单击节点：高亮 + 左侧详情切换
- [ ] 双击节点：展开一跳邻居
- [ ] 节点展开动画
- [ ] 图缩放、拖拽

---

## Phase 5: 详情面板实现

### 5.1 RunDetail 组件

显示 Run 的消息流形态执行过程：

```
┌─────────────────────────────────┐
│ Run: run_20260401_080552        │
│ Agent: 小蜗牛 | Task: 03-31-test │
│ Status: completed               │
│ Time: 2026-04-01 08:05:52       │
├─────────────────────────────────┤
│ [Copy ID] [Copy Summary]        │
│ [Expand Inputs] [Expand Outputs]│
├─────────────────────────────────┤
│ ┌─────────────────────────────┐ │
│ │ 🤖 Assistant                │ │
│ │ I'll help you write a...    │ │
│ │ [Copy]                      │ │
│ └─────────────────────────────┘ │
│ ┌─────────────────────────────┐ │
│ │ 🔧 Tool: write_file         │ │
│ │ Created: outputs/report.md  │ │
│ │ [Copy]                      │ │
│ └─────────────────────────────┘ │
│ ┌─────────────────────────────┐ │
│ │ 📝 Observation              │ │
│ │ File written successfully   │ │
│ │ [Copy]                      │ │
│ └─────────────────────────────┘ │
└─────────────────────────────────┘
```

- [ ] Header：run_id, agent, task, status, time
- [ ] Actions：Copy ID, Expand Inputs/Outputs
- [ ] 消息流：解析 trace.jsonl 显示执行过程
- [ ] 每条消息支持复制

### 5.2 FileDetail 组件

显示文件内容：

```
┌─────────────────────────────────┐
│ File: report.md                 │
│ Path: outputs/report.md         │
│ Type: markdown | Size: 2.3KB    │
├─────────────────────────────────┤
│ [Copy Path] [Copy Content]      │
│ [Open File] [Expand Runs]       │
├─────────────────────────────────┤
│ # Report                        │
│                                 │
│ This is the content of the      │
│ report file...                  │
│                                 │
│ [可滚动查看全文]                 │
└─────────────────────────────────┘
```

- [ ] Header：filename, path, type, size
- [ ] Actions：Copy Path, Copy Content, Open File
- [ ] 内容区：根据文件类型显示
  - 文本/Markdown：原文显示
  - JSON：格式化显示
  - 其他：基础预览或不支持提示

### 5.3 MessageDetail 组件

显示对话内容：

```
┌─────────────────────────────────┐
│ Model Output: model_2           │
│ Run: run_xxx | Step: step_2     │
├─────────────────────────────────┤
│ [Copy Message] [Copy Full]      │
│ [Expand Run]                    │
├─────────────────────────────────┤
│ ┌─────────────────────────────┐ │
│ │ 👤 User                     │ │
│ │ Please help me write...     │ │
│ └─────────────────────────────┘ │
│ ┌─────────────────────────────┐ │
│ │ 🤖 Assistant                │ │
│ │ Here's the response...      │ │
│ │ (当前选中，高亮)             │ │
│ └─────────────────────────────┘ │
└─────────────────────────────────┘
```

- [ ] Header：消息类型, run_id, step_id
- [ ] Actions：Copy Message, Expand Run
- [ ] 对话区：显示上下文对话

---

## Phase 6: Trace.jsonl 解析增强

### 6.1 解析消息流

需要从 trace.jsonl 中提取完整的消息流，用于 RunDetail 组件：

```rust
// 新增解析方法
pub fn parse_run_messages(trace_content: &str) -> Vec<RunMessage> {
    // 解析 trace.jsonl，提取：
    // - ModelCallStarted/Completed -> assistant message
    // - ToolCallStarted/Completed -> tool call
    // - 用户输入 (user_input)
}
```

### 6.2 数据结构

```rust
pub struct RunMessage {
    pub message_type: String,  // "user", "assistant", "tool_call", "observation"
    pub step_id: Option<String>,
    pub content: String,
    pub timestamp: i64,
    pub metadata: HashMap<String, String>,  // tool_name, file_path, etc.
}
```

---

## Phase 7: 复制功能

### 7.1 复制按钮设计

- [ ] Hover 显示复制图标
- [ ] 点击后 Toast 提示 "Copied to clipboard"
- [ ] 支持键盘快捷键 (Ctrl/Cmd + C)

### 7.2 可复制内容清单

| 节点类型 | 可复制内容 |
|---------|-----------|
| Run | ID, Summary, Current Message, All Messages |
| File | Name, Path, Content, Metadata |
| Message | Current Message, Full Conversation |

---

## 实现顺序

### Sprint 1: 基础框架
1. 后端 API: `trace.get_artifact_trace`
2. 前端路由: `/trace` 页面
3. 基础布局: 两栏结构
4. Artifacts 页面: 添加 Trace 按钮

### Sprint 2: 图可视化
5. TraceGraph 组件
6. 节点渲染
7. 边渲染
8. 基础交互 (单击、双击)

### Sprint 3: 详情面板
9. TraceDetailPanel 容器
10. RunDetail 组件
11. FileDetail 组件
12. MessageDetail 组件

### Sprint 4: 增强功能
13. trace.jsonl 消息流解析
14. 节点展开逻辑
15. 复制功能完善
16. 交互优化

---

## 文件清单

### 需要创建的文件

**Backend:**
- `crates/api/src/ws/methods/trace.rs`

**Frontend:**
- `frontend/src/pages/Trace.tsx`
- `frontend/src/components/TraceGraph.tsx`
- `frontend/src/components/TraceDetailPanel.tsx`
- `frontend/src/components/detail/RunDetail.tsx`
- `frontend/src/components/detail/FileDetail.tsx`
- `frontend/src/components/detail/MessageDetail.tsx`

### 需要修改的文件

- `crates/api/src/ws/message.rs` - 新增 MSG 常量
- `crates/api/src/ws/methods/mod.rs` - 导出 trace 模块
- `crates/api/src/ws/handler.rs` - 路由 trace 方法
- `crates/indexer/src/store.rs` - 新增查询方法
- `frontend/src/App.tsx` - 添加路由
- `frontend/src/services/api.ts` - 新增 trace API
- `frontend/src/components/ArtifactList.tsx` - 添加 Trace 按钮

---

## 验收标准

1. 从 Artifacts 页面点击 "Trace" 按钮，跳转到 `/trace#artifact_id`
2. Trace 页面显示该 artifact 的上下游 Run 关系图
3. 点击 Run 节点，左侧显示消息流形态执行过程
4. 点击 File 节点，左侧显示文件内容
5. 所有内容支持复制
6. 双击节点可展开邻居
7. 面板中可返回 Artifacts 列表