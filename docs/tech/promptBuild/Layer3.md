# Layer3 - Recent Conversation Window

## 📌 概述

Layer 3 提供**当前对话窗口**的完整上下文，包含最近 N 轮交互的详细信息。它让 Agent 知道：
- **刚才发生了什么**（最近几轮对话）
- **正在做什么**（当前 Run 状态）
- **工具调用了什么**（Tool Calls 记录）

---

## 💡 核心逻辑

### 为什么需要独立的 Layer？

- Layer 2 是**压缩的历史** → 失去细节
- Layer 3 是**完整的近期** → 保留所有操作痕迹

两者配合实现：**长短期记忆分离**。

---

## 🗂️ 消息选择策略

### 优先保留

1. **时间最近的 N 条**（默认 5 条）
2. **包含关键决策的消息**（分支判断、方案选择）
3. **有产物输出的消息**（创建了 Artifact）

### 过滤规则

- ❌ 排除纯确认类消息（"好的""收到"）
- ✅ 保留包含 Tool Call 的消息
- ✅ 保留包含 Error/Warning 的消息

---

## 🏗️ 输出结构

```markdown
# Recent Conversation

## Current Run Context
- **Run ID**: `run_005`
- **Agent**: 小蜗牛
- **Started**: 2026-04-17 10:30:00

## Conversation History

### Message 1
**User**: 请继续分析  
**Assistant**: 我正在读取文件...  
**Tool Calls**: `read_file(path="src/main.rs")`

### Message 2
**User**: 生成文档  
**Assistant**: 文档已生成...  
**Artifacts Created**: `outputs/api.md`
```

---

## 🔄 动态窗口调整

根据 Token 预算自动调整窗口大小：

| 场景 | 保留数量 | 说明 |
|------|---------|------|
| Token 充足 | 8-10 条 | 完整上下文 |
| Token 紧张 | 3-5 条 | 仅保留关键 |
| 超长对话 | 触发 Layer 2 压缩 | 归档旧历史 |

---

## 📊 Token 占比

- **典型范围**：5-15% 总 Token
- **变化因素**：窗口大小、Tool Call 数量、Artifact 详情
- **优化手段**：简化 Tool Call 结果展示（只保留摘要）

---

## 🔍 相关源码

| 功能 | 源码位置 |
|------|---------|
| build_layer3() | `crates/executor/src/runner/prompt/layers.rs` :: `build_layer3()` |
| 消息选择 | `crates/workspace/src/task/history.rs` :: `filter_messages()` |
| 窗口调整 | `crates/executor/src/runner/prompt/utils.rs` :: `adjust_window_size()` |
| 消息结构定义 | `crates/core/src/models/message.rs` :: `Message` / `ToolCallInfo` |

---

## ⚠️ 注意事项

1. **窗口大小动态调整** —— 根据 Token 预算实时计算
2. **Tool Call 结果简化** —— 只显示调用参数，不展开完整返回值
3. **Artifact 追踪** —— 明确标记每个产物的创建来源
4. **与 Layer 2 边界清晰** —— 避免消息重复出现在两层中

---

## 🧭 与其他 Layer 的关系

| Layer | 内容粒度 | 时间跨度 |
|-------|---------|---------|
| Layer 2 | 摘要级 | 长期（数小时/数天） |
| Layer 3 | 消息级 | 短期（当前会话 5-10 分钟） |
| Layer 7 | 用户指令 | 即时（当前请求） |

**本质**：Layer 3 是让 Agent 在"忘记过去"和"记住一切"之间找到平衡——保留足够近的完整上下文，但不被无限增长的历史拖慢。
