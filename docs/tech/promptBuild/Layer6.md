# Layer6 - Current Working Set / Relevant Files

## 📌 概述

Layer 6 是 Prompt 的**工作集层**，包含用户当前正在关注的文件内容。它是整个架构中**最动态的一层**，直接反映用户的实时工作状态。

---

## 💡 核心逻辑

### 为什么需要 Layer 6？

Agent 不仅要理解指令，还要理解：
- **用户在编辑什么文件？**
- **哪些文件最近被打开过？**
- **有没有选中的代码片段？**

这些信息决定了 Agent 该读什么、改什么、参考什么。

---

## 🗂️ 数据来源

前端通过 `tab_attention` 传递用户的**标签页注意力统计**：

| 字段 | 含义 |
|------|------|
| `path` | 文件路径 |
| `focus_time_ms` | 累计焦点时间（越长越重要） |
| `last_activated_at` | 最后激活时间（0 = 当前 Active Tab） |
| `was_edited` | 是否被编辑过 |

---

## 🎯 文件选择规则

### 优先级排序

| 优先级 | 条件 | 说明 |
|--------|------|------|
| 1 | `last_activated_at = 0` | 当前 Active Tab（最高优先） |
| 2 | `was_edited = true` | 最近编辑过的文件 |
| 3 | `focus_time_ms > 0` | 有焦点时间的文件 |
| 4 | `selection` 存在 | 用户正在选择的文本 |

### 限制约束

| 限制 | 值 | 说明 |
|------|-----|------|
| 总字符上限 | 50,000 chars | 防止 Token 爆炸 |
| 文件数上限 | 4 个文件 | 保证相关性 |
| Active 文件截断 | 50,000 chars | 完整内容 |
| Related 文件截断 | 10,000 chars | 摘要内容 |

---

## 🏗️ 输出结构

### Active File（当前编辑的文件）

```markdown
## Active File: `src/main.ts`

- **Path**: `src/main.ts`
- **Source**: editor buffer
- **Type**: typescript
- **Relevance**: user is currently editing this file
- **Size**: 15000 bytes
- **Content status**: full

[文件完整内容]
```

### Selection（如果有选中）

```markdown
## Active File: `src/main.ts`

- **Content status**: excerpt (selection)

### Selection (lines 10-20)

[选中的代码片段]
```

### Related File（相关文件）

```markdown
## Related File: `src/utils.ts`

- **Path**: `src/utils.ts`
- **Source**: tab_attention
- **Relevance**: user viewed 30 seconds ago
- **Content status**: excerpt

[文件内容（最多 10KB）]
```

---

## 🔄 前端集成机制

### TabAttentionStore

前端维护一个专门的 Store 来追踪用户的标签页行为：

- `openTab(path)` — 打开新标签
- `activateTab(path)` — 切换活动标签
- `closeTab(path)` — 关闭标签
- `markEdited(path)` — 标记为已编辑
- `tickFocus()` — 每秒更新焦点时间

### 实时更新

每秒钟调用 `tickFocus()`，增加 Active Tab 的 `focus_time_ms`，让系统知道用户真正在看哪个文件。

---

## ⚠️ 常见问题

### 问题：tabs 数组为空 → Layer 6 不显示

**原因**：Task 初始化时没有恢复标签页到 `tabAttentionStore`

**解决**：在 `initTask` 时遍历保存的 tabs，逐个调用 `openTab()` 并激活最后一个。

---

## 📊 Token 占比

- **典型范围**：20-50% 总 Token（取决于文件大小和数量）
- **特点**：占比最大，但信息价值最高
- **优化手段**：截断大文件、限制文件数量、优先 Active File

---

## 🔍 相关源码

| 功能 | 源码位置 |
|------|---------|
| build_layer6() | `crates/executor/src/runner/prompt/layers.rs` :: `build_working_set()` |
| 文件选择逻辑 | `crates/executor/src/runner/prompt/workingSet.rs` :: `select_files_by_attention()` |
| TabAttentionStore | `frontend/src/stores/tabAttentionStore.ts` |
| 限制常量定义 | `crates/executor/src/runner/prompt/constants.rs` |
| editorStore 集成 | `frontend/src/stores/editorStore.ts` :: `initTask` |

---

## ⚠️ 注意事项

1. **Active File 优先** — 始终保证当前编辑文件被包含
2. **截断策略** — 大文件只显示开头部分，避免 Token 爆炸
3. **与 Layer 3 冲突** — Layer 6 的内容优先级更高，覆盖历史版本
4. **空状态处理** — 如果没有任何文件打开，返回 `None` 不生成此层

---

## 🧭 与其他 Layer 的关系

| Layer | 提供内容 | 关系 |
|-------|---------|------|
| Layer 5 | **文件名 + 行号**（元信息） | "用户在看哪里" |
| Layer 6 | **文件实际内容** | "文件里有什么" |
| Layer 3 | 历史文件版本 | Layer 6 优先级更高（最新状态） |

**本质**：Layer 6 是**上下文感知层**——它让 Agent 从"不知道你在做什么"变成"知道你的工作集是什么"。这是实现精准代码建议和自动补全的关键。
