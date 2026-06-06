# Context Model Overview

## 用途

为后续步骤提供一张“总览参考卡片”，帮助执行者先分清 Context Model 的定位、两层结构和主要边界，避免一开始就把 Skill、运行时、平台细节混在一起。

## 关键摘录

- Context Model 是 AppWeave 中连接 App 与 Skill 的**中间语义层**。
- 它主要回答三类问题：
  1. App 有哪些核心业务对象与关系
  2. 系统能提供哪些业务能力，以及依赖什么业务上下文
  3. 在具体平台上如何观测、建立并执行这些语义
- 当前主结构分为两层：
  - `Business Core`：跨平台稳定的业务语义
  - `Platform Core`：平台相关的状态观测、上下文建立与执行落地
- 可用一句话区分：
  - `Business Core` 回答“业务上是什么、何时成立”
  - `Platform Core` 回答“平台上如何观测、如何建立、如何执行”
- Context Model 不是直接暴露给智能体的最终产物；它首先服务于 AppWeave 内部建模与后续 Skill 生成。

### 边界提醒

- 不要把 `Skill` 当成 Context Model 本体。
- 不要把运行时代码、脚本、selector 仓库直接塞进 Context Model 主文档。
- 不要把平台差异写回 `Business Core`。

### 常见混淆点

- `Business Context` 是业务条件与抽象前置条件，不等同于平台状态。
- `Bindings` 属于 Platform Core 的落地层，不是独立于 Context Model 之外的另一套主结构。
- 源文档中仍可见旧目录命名口径（如 `capabilities / contexts / states / bindings`），但当前更稳定的语义组织应优先理解为：
  - `Object Model / Use Case / Business Context`
  - `State Machine / Actions / Bindings`

### 待确认提醒

- 源文档里仍保留部分旧命名与旧目录说明；后续步骤引用时，应优先按“当前语义口径”理解，不要直接照抄旧文件名当作最终模板结构。

## 本地使用建议

- `Step 1` 会优先用到它，用于界定“本轮到底在建什么”。
- `Step 2` 和 `Step 3` 在写 Business / Platform 两层草稿前，也应先回看这一页，避免分层混淆。
- `Step 4` 可用它做总体验收：检查最终产物是否还保持“两层分工清楚”。

## 来源文档

- `design/ascm/context-model-design/overview.md`
- `design/ascm/context-model-design/README.md`
