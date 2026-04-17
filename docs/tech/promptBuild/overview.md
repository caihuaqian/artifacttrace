# Prompt Build 架构总览

## 📌 概述

Prompt Build 是 ArtifactTrace 的核心机制，用于构建发送给 LLM 的完整 prompt。采用 **7 层架构**，每层都有明确的作用和数据来源。

---

## 7 层架构图

```text
Layer 1: Identity           → AGENTS.md + TOOLS.md      (我是谁)
        │
        ▼
Layer 2: History Summary    → 压缩的历史摘要            (过去发生了什么)
        │
        ▼
Layer 3: Recent Conversation → 最近几轮完整对话          (刚才做了什么)
        │
        ▼
Layer 4: Task Context       → SKILLS + TASK.md         (这次要做什么)
        │
        ▼
Layer 5: Environment        → UI 状态 + 工作目录        (在哪做)
        │
        ▼
Layer 6: Working Set        → 打开的文件内容           (正在编辑什么)
        │
        ▼
Layer 7: User Request       → 用户输入 + 选中代码      (现在想要什么)
```

---

## 💡 设计原则

### 分层目的

| 原则 | 说明 |
|------|------|
| **单一职责** | 每一层只解决一个问题 |
| **优先级递增** | 从全局到局部、从历史到当前 |
| **动态可选** | 某些层可为空（如 Layer 2/4） |
| **Token 可控** | 通过截断和限制保持成本可预测 |

### 消息类型映射

| Layer | Message Type | 说明 |
|-------|-------------|------|
| Layer 1 | `system` | Agent 身份定义 |
| Layer 2 | `system` | 历史摘要（可选） |
| Layer 3 | `user/assistant/tool` | 最近对话记录 |
| Layer 4 | `system` | 任务上下文（可选） |
| Layer 5 | `system` | 环境元信息 |
| Layer 6 | `system` | 文件内容 |
| Layer 7 | `user` | 用户请求 |

---

## 🔍 源码映射关系

所有 Layer 的构建逻辑集中在同一个模块中：

| Layer | 构建函数 | 源码位置 |
|-------|---------|---------|
| **全部** | `build_all_layers()` | `crates/executor/src/runner/prompt/layers.rs` |
| Layer 1 | `build_layer1()` | 同上 |
| Layer 2 | `build_layer2()` | 同上 |
| Layer 3 | — | 由调用方传入（来自 `trace.jsonl`） |
| Layer 4 | `build_task_context_layer()` | 同上 |
| Layer 5 | `build_layer5()` | 同上 |
| Layer 6 | `build_layer6()` | 同上 |
| Layer 7 | `build_layer7()` | 同上 |

### 数据结构定义

| 类型 | 描述 | 源码位置 |
|------|------|---------|
| `PromptBuilder` | 核心构建器结构 | `crates/executor/src/runner/prompt/types.rs` |
| `UiContext` | UI 状态容器 | `crates/executor/src/runner/prompt/types.rs` |
| `RelatedFile` | 相关文件描述 | `crates/executor/src/runner/prompt/types.rs` |
| `TabAttentionSummary` | 标签页注意力统计 | `crates/executor/src/runner/prompt/types.rs` |

### 前端集成入口

| 功能 | 源码位置 |
|------|---------|
| 发送 RunStartContext | `frontend/src/components/runs/SharedInputBox.tsx` |
| TabAttentionStore | `frontend/src/stores/tabAttentionStore.ts` |
| editorStore 集成 | `frontend/src/stores/editorStore.ts` |

---

## 📊 Token 估算

各 Layer 的典型占比：

| Layer | 占比范围 | 可变性 | 说明 |
|-------|---------|--------|------|
| Layer 1 | 5-10% | 固定 | AGENTS.md + TOOLS.md 内容稳定 |
| Layer 2 | 1-5% | 低 | 仅在有历史摘要时出现 |
| Layer 3 | 30-50% | **高** | 随对话增长，需定期压缩 |
| Layer 4 | 5-15% | 中 | 取决于 Skills/TASK.md 复杂度 |
| Layer 5 | 1-3% | 低 | 元数据，内容紧凑 |
| Layer 6 | 10-20% | **高** | 取决于文件大小和数量 |
| Layer 7 | 5-10% | 低 | 用户输入，通常较短 |

> 💡 使用 `runs.estimate` API 可获取精确 token 预算。

---

## 🏗️ PromptBuilder 初始化流程

```rust
// 1. 创建构建器（指定数据来源目录）
let builder = PromptBuilder::new(agent_dir, task_dir);

// 2. 设置各层数据（链式调用）
builder
    .with_working_dir(...)       // Layer 5
    .with_history_summary(...)   // Layer 2
    .with_skills(...)            // Layer 4
    .with_task_definition(...)   // Layer 4
    .with_ui_context(...)        // Layer 5
    .with_related_files(...);    // Layer 6

// 3. 构建完整 messages 数组
let messages = builder.build_all_layers(user_input, recent_history);
```

---

## 🔄 Compact 机制

当 Layer 3 超过 Token 阈值时自动触发压缩：

### 触发条件

- 历史消息 Token 总数 > 10,000
- 或手动调用 `history.compact` 接口

### 执行步骤

1. **保留最近 N 条消息**（默认 5-10 条）
2. **调用 LLM 生成摘要** — 提炼关键决策和产物
3. **更新 history_summary.json** — 写入 Layer 2 数据源
4. **清空旧 Run 目录** — 释放磁盘空间

### 压缩结果示例

```json
{
  "summary_id": "sum_001",
  "compacted_runs": 10,
  "original_tokens": 50000,
  "summary_tokens": 1000,
  "saved_tokens": 49000
}
```

---

## ⚠️ 注意事项

1. **Layer 3 与 Layer 6 优先级** — Layer 6（当前文件）优先于 Layer 3（历史记录）
2. **Layer 2 可选性** — 若未压缩过历史，Layer 2 为空
3. **Layer 4 合并规则** — Subdir TASK.md 存在时，Root TASK.md 标题改为 "Task Overview"
4. **Tab Attention Store 必须初始化** — 否则 Layer 6 无法获取文件列表

---

## 🧭 相关文档索引

| 文档 | 说明 |
|------|------|
| [Layer1.md](Layer1.md) | Identity + Tooling 详解 |
| [Layer2.md](Layer2.md) | History Summary 构建与压缩 |
| [Layer3.md](Layer3.md) | Recent Conversation 窗口管理 |
| [Layer4.md](Layer4.md) | Task Context (Skills + TASK.md) |
| [Layer5.md](Layer5.md) | Current Environment / UI State |
| [Layer6.md](Layer6.md) | Working Set 文件选择策略 |
| [Layer7.md](Layer7.md) | User Request 解析与特殊指令 |

---

## 🎯 本质总结

**7-Layer 架构的核心思想**：

> 将无限复杂的信息流，按时间和重要性分层裁剪，让 Agent 在有限的 Token 预算下，既能理解全局背景，又能聚焦当前任务。

从 Layer 1 的「我是谁」到 Layer 7 的「现在做什么」，每一层都回答一个具体问题，组合起来形成完整的 Agent 决策上下文。
