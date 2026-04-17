# Layer5 - Current Environment / UI State

## 📌 概述

Layer 5 提供**执行环境的元信息**，告诉 Agent 当前的上下文状态：
- **在哪工作**（工作目录、时间）
- **用户在操作什么**（焦点文件、选中范围）
- **环境状态**（Git 分支、错误诊断）

---

## 💡 核心逻辑

### 为什么需要 Layer 5？

Agent 不仅是被动响应指令，更需要感知环境：
- 用户打开了哪个文件？
- 光标在第几行？
- 是否有编译错误？
- 当前是什么 Git 分支？

这些信息帮助 Agent 做出**更精准的判断**。

---

## 🗂️ 数据组成

| 类别 | 内容 | 来源 |
|------|------|------|
| **Workspace** | 工作目录、当前时间、关键路径列表 | 文件系统 + 系统时钟 |
| **UI State** | 焦点文件、选中范围、打开的标签页 | 前端传递（`RunStartContext`） |
| **Diagnostics** | LSP 错误/警告信息 | Language Server Protocol |
| **Session State** | Git 分支、运行模式 | 项目配置 |

---

## 🏗️ 输出结构

```markdown
# Current Environment

## Workspace
- **Working directory**: `/workspace/tasks/04-17-mytask`
- **Current time**: 2026-04-17 10:30:00 CST (Fri)
- **Relevant paths**: `inputs/`, `outputs/`, `src/`

## UI State
- **Active file**: `src/main.ts`
- **Cursor**: line 15
- **Selection**: lines 10-20

## Diagnostics
- Error: src/main.ts:10 - Undefined variable 'x'

## Session State
- **Git branch**: `main`
- **Mode**: `task`
```

---

## 🔄 前端集成方式

前端通过 `RunStartContext` 传递 UI 状态：

```typescript
// SharedInputBox.tsx
const context = {
  focused_file: activeTab?.filePath,
  selection: { text, startLine, endLine },
  tab_attention: tabs.map(...) // 标签页注意力统计
};
```

后端接收后将其整合到 Layer 5。

---

## 📊 Token 占比

- **典型范围**：1-3% 总 Token
- **特点**：内容小但信息密度高
- **更新频率**：每次 Run 开始时刷新

---

## 🔍 相关源码

| 功能 | 源码位置 |
|------|---------|
| build_layer5() | `crates/executor/src/runner/prompt/layers.rs` :: `build_current_environment()` |
| UiContext 结构定义 | `crates/executor/src/runner/prompt/types.rs` :: `UiContext` / `TextSelection` |
| TabAttentionSummary | `crates/executor/src/runner/prompt/types.rs` :: `TabAttentionSummary` |
| 前端传递逻辑 | `crates/api/src/ws/methods/run/handlers.rs` :: 接收 `RunStartContext` |
| 前端采集逻辑 | `frontend/src/stores/tabAttentionStore.ts` |

---

## ⚠️ 注意事项

1. **仅当前打开的文件** —— Agent 只能看到当前激活的 1 个文件（Layer 6 提供内容）
2. **选中范围精确性** —— 行号和字节偏移需与实际编辑器状态一致
3. **Diagnostics 实时性** — LSP 错误应在保存时同步
4. **隐私保护** —— 不泄露敏感路径或配置信息

---

## 🧭 与其他 Layer 的关系

| Layer | 提供内容 | 关系 |
|-------|---------|------|
| Layer 5 | **文件名 + 行号**（元信息） | "用户在看哪里" |
| Layer 6 | **文件实际内容** | "文件里有什么" |

**本质**：Layer 5 是**环境感知层**——让 Agent 从"被动执行者"变成"情境理解者"。它知道你在做什么、在哪做、周围发生了什么，从而给出更有针对性的建议。
