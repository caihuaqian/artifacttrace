# Business Core Overview

## 用途

为后续 `Business Core` 草稿编写提供就近参考，帮助执行者抓住业务语义主线，避免把页面结构、平台状态、执行脚本误写进业务层。

## 关键摘录

- `Business Core` 是 Context Model 的**业务分析语义层**。
- 它聚焦三类稳定语义：
  - `Object Model`：核心业务对象及关系
  - `Use Case`：系统在业务上提供的能力
  - `Business Context`：能力成立所依赖的业务上下文
- 它主要回答：
  - 这个 App 里有什么核心业务对象
  - 对象之间是什么关系
  - 系统能提供哪些业务能力
  - 这些能力在什么业务上下文下成立
  - 这些能力有哪些风险与前置条件

### 边界提醒

- `Business Core` 应包含：
  - 业务对象与关系
  - 业务能力定义
  - 风险等级、确认要求等业务层表达
  - 能力成立所需的业务上下文
- `Business Core` 不应包含：
  - DOM / Selector / View 细节
  - Session State
  - 平台状态检测逻辑
  - 执行脚本、参数映射、调度细节

### 常见混淆点

- `Business State` 不再建议单独做一级主结构；相关语义应收敛到 `Business Context`。
- `Use Case` 描述的是业务能力，不应退化成按钮动作列表。
- `requiresContext` 指向的是业务上下文，不是具体平台操作步骤。
- 如果某个条件在回答“业务上何时成立”，它更像 `Business Context`；如果它在回答“平台上如何判断”，应进入 `Platform Core`。

### 待确认提醒

- 源文档的目录口径已较稳定，但与更早旧版本仍可能存在命名残留；后续写模板时应优先保留现在的三分结构，不要反向恢复成旧目录树。

## 本地使用建议

- `Step 2` 是这份参考的主要使用步骤。
- 写 `object-model.md` 时，用它提醒自己先抓核心对象，不要铺满字段。
- 写 `use-case.md` 时，用它提醒自己按业务目标命名，而不是按 UI 操作命名。
- 写 `business-context.md` 时，用它提醒自己写“成立条件”和“抽象前置条件”，不要写平台检测方式。
- `Step 4` 做交叉校验时，也可用它检查 Business Core 是否被平台细节污染。

## 来源文档

- `design/ascm/context-model-design/business-core/overview.md`
- `design/ascm/context-model-design/business-core/object-model.md`
- `design/ascm/context-model-design/business-core/use-case.md`
- `design/ascm/context-model-design/business-core/business-context.md`
