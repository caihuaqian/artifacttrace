# GlobalVariables.md - 全局变量与运行时变量

## 概述

ArtifactTrace 支持在运行时注入全局变量和 Task 级别变量，供 Agent 执行时使用。变量通过 DPML `tail.inputs` 传递。

---

## 变量类型

### 1. 系统内置变量

| 变量名 | 来源 | 说明 |
|--------|------|------|
| `TASK_ID` | Run context | 当前 Task ID |
| `RUN_ID` | Run context | 当前 Run ID |
| `AGENT_ID` | Run context | 当前 Agent ID |
| `STEP_ID` | Agentic Loop | 当前 Step ID |
| `WORKING_DIR` | Task 目录 | 工作目录路径 |
| `TIMESTAMP` | Run 启动时间 | 当前时间戳 |

### 2. Task 配置变量

在 `task.yaml` 中定义：

```yaml
variables:
  API_KEY: "sk-xxx"
  MODEL_VERSION: "gpt-4"
  MAX_ITERATIONS: 20
```

### 3. Agent 配置变量

在 `agent.yaml` 中定义：

```yaml
variables:
  DEFAULT_TIMEOUT: 60
  OUTPUT_FORMAT: "markdown"
```

### 4. UI 上下文变量

通过 `RunStartContext` 传递：

```typescript
context: {
  selection: { text: "...", start_line: 10, end_line: 20 },
  focused_file: "src/main.ts",
  expanded_dirs: ["src", "lib"]
}
```

---

## 变量注入方式

### Layer 5: Current Environment

全局变量在 Layer 5 中以 Markdown 格式注入：

```markdown
## Session State

- **TASK_ID**: `04-17-mytask`
- **RUN_ID**: `run_20260417_xxx`
- **AGENT_ID**: `小蜗牛`
- **WORKING_DIR**: `/workspace/tasks/04-17-mytask`
- **API_KEY**: `sk-xxx`（来自 task.yaml）

## Environment

- **MODEL_VERSION**: `gpt-4`
- **MAX_ITERATIONS**: `20`
```

---

## DpmlDataRef 传递

变量作为 `tail.inputs` 的 `environment` 类型传递：

```json
{
  "tail": {
    "inputs": [
      {
        "data_type": "environment",
        "data_id": "TASK_ID",
        "ref_type": "context_pass",
        "content": "04-17-mytask"
      },
      {
        "data_type": "environment",
        "data_id": "API_KEY",
        "ref_type": "context_pass",
        "content": "sk-xxx"
      }
    ]
  }
}
```

---

## RunnerContext 结构

```rust
pub struct RunnerContext {
    pub run_id: String,
    pub task_id: Option<String>,
    pub agent_id: String,
    pub working_dir: PathBuf,
    
    // Task/Agent 配置变量
    pub task_variables: HashMap<String, String>,
    pub agent_variables: HashMap<String, String>,
    
    // UI 上下文
    pub ui_context: Option<RunStartContext>,
    
    // 其他运行时参数
    pub depth: u32,
    pub max_agent_depth: u32,
    pub history_mode: Option<String>,
}
```

---

## 前端传递方式

### SharedInputBox.tsx

```typescript
// 构建 context
const context: RunStartContext = {
  focused_file: editorStore.getActiveTab()?.filePath,
  selection: selection ? {
    text: selection.text,
    start_line: selection.startLine,
    end_line: selection.endLine,
    byte_offset: 0,
    byte_count: selection.text.length
  } : undefined,
  expanded_dirs: folderStatusStore.getExpandedDirs(),
  tab_attention: {
    tabs: tabAttentionStore.getTabs()
  }
};

// 发送 runs.start
await runsStart({
  task_id: taskId,
  agent_id: agentId,
  inputs: { prompt: userInput },
  context
});
```

---

## 工具访问变量

工具执行时可访问 RunnerContext 中的变量：

```rust
impl Tool for SomeTool {
    async fn execute(&self, params: Value, ctx: &RunnerContext) -> Result<ToolOutput, ToolError> {
        // 获取 TASK_ID
        let task_id = ctx.task_id.clone().unwrap_or_default();
        
        // 获取配置变量
        let api_key = ctx.task_variables.get("API_KEY")
            .or_else(|| ctx.agent_variables.get("API_KEY"))
            .cloned()
            .unwrap_or_default();
        
        // 使用变量执行操作...
    }
}
```

---

## 变量优先级

当同名变量存在时，优先级：

1. **UI Context 变量**（最高优先级）
2. **Task 配置变量**
3. **Agent 配置变量**
4. **系统内置变量**（最低优先级）

---

## 注意事项

1. **敏感信息**：`API_KEY` 等敏感变量不写入 trace.jsonl（仅在 prompt 中使用）
2. **变量覆盖**：UI Context 可覆盖配置变量
3. **传递限制**：变量仅传递给当前 Run，不传递给子 Agent（除非显式设置）