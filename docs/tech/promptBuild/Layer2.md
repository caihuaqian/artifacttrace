# Layer2 - History Summary

## 📌 概述

Layer 2 提供**历史上下文**，帮助 Agent 理解之前的工作进展。它包含：
- **压缩摘要**（History Summary）：长期记忆的提炼
- **关键节点**：重要决策和产出物的记录

---

## 💡 核心逻辑

### 为什么要压缩？

对话历史会持续增长，如果不加控制：
- ❌ Token 消耗爆炸
- ❌ 无关信息稀释重点
- ❌ 推理速度下降

**解决方案**：定期将旧历史压缩为摘要，保留最近的关键消息。

---

## 🗂️ 数据结构

| 数据源 | 存储位置 | 用途 |
|--------|---------|------|
| `history_summary.json` | Task 目录 | 压缩后的长期记忆 |
| `trace.jsonl` | Run 目录 | 原始消息流（用于提取最近消息） |

---

## 🏗️ 输出结构

```markdown
# History Context

## History Summary
[压缩后的摘要内容]

## Recent Messages
| 时间 | Agent | 内容摘要 |
|------|-------|----------|
| 10:00 | 小蜗牛 | 完成了 API 分析... |
| 10:30 | 小蜗牛 | 生成了文档草稿... |
```

---

## 🔄 压缩机制

### 触发条件

当满足以下条件时触发压缩：
- 历史 Token 超过阈值（默认 10,000 tokens）
- 当前 Run 结束，需要归档
- 用户手动触发"总结进度"

### 压缩策略

1. **保留最近 N 条消息**（默认 5-10 条）
2. **调用 LLM 生成摘要** — 提炼关键信息和成果
3. **更新 history_summary.json** — 替换旧摘要
4. **清空旧消息缓存** — 释放内存

---

## 📊 Token 占比

- **动态变化**：随任务进度增长
- **典型范围**：10-30% 总 Token
- **优化手段**：通过压缩保持可控

---

## 🔍 相关源码

| 功能 | 源码位置 |
|------|---------|
| build_layer2() | `crates/executor/src/runner/prompt/layers.rs` :: `build_layer2()` |
| 压缩判断 | `crates/executor/src/runner/prompt/layers.rs` :: `should_compact()` |
| 摘要加载 | `crates/workspace/src/task/history.rs` :: `load_history_summary()` |
| 最近消息选择 | `crates/workspace/src/task/history.rs` :: `select_recent_messages()` |

---

## ⚠️ 注意事项

1. **摘要时效性** — 摘要可能滞后，需定期更新
2. **保留数量平衡** — 太多浪费 Token，太少丢失上下文
3. **压缩时机** — 建议在 Run 结束时检查而非实时
4. **版本管理** — 历史摘要应支持版本回溯（未来规划）

---

## 🧭 与其他 Layer 的关系

| Layer | 作用 | 时间维度 |
|-------|------|---------|
| Layer 2 | 过去发生了什么 | 长期记忆（压缩后） |
| Layer 3 | 当前对话窗口 | 短期记忆（最近 N 轮） |
| Layer 4 | 这次要做什么 | 任务定义（静态） |

**本质**：Layer 2 是将无限增长的对话历史，转化为有限 Token 成本下的可检索知识。
