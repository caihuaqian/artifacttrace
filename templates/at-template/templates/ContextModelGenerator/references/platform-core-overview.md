# Platform Core Overview

## 用途

为后续 `Platform Core` 草稿编写提供就近参考，帮助执行者先建立“平台语义与执行层”的骨架，再逐步补充状态、动作和绑定说明，避免一开始就陷入实现细节。

## 关键摘录

- `Platform Core` 负责把 `Business Core` 中的业务语义，落到具体平台上的可观测事实、上下文建立与执行方式。
- 它主要回答：
  - 平台上当前可观察到什么
  - 如何判断某个业务上下文是否已成立
  - 若尚未成立，应如何建立
  - 如何把业务能力落到具体执行
- 它的核心职责可概括为四类：
  1. 观测平台事实
  2. 建立业务上下文
  3. 承接具体执行
  4. 吸收平台差异
- 当前正式主骨架更接近：
  - `overview.md`
  - `state-machines.md`
  - `actions.md`
- 在概念上，`Platform Action` 又可继续分为：
  - `Context Action`
  - `Operation Action`

### 边界提醒

- `Platform Core` 负责落地，不主定义跨平台稳定业务语义。
- 不要在这里主定义业务对象含义、Use Case 业务目标、风险分级。
- 不要把 `Platform Core` 退化成脚本仓库或 selector 清单。
- 绑定说明应保持“最小必要”，不要让正文淹没在实现碎片里。

### 常见混淆点

- `State Machine` 关注的是平台状态演化，不是业务生命周期主定义。
- `Context Action` 用于建立或恢复上下文；`Operation Action` 用于读取对象或执行业务操作，两者不要混写。
- 源文档提到的 `state-machines/`、`actions/context/`、`actions/operation/` 目前更偏概念组织方式，不等于当前必须落地的物理目录结构。

### 待确认提醒

- 平台层文档的正式骨架与早期旧结构并不完全一致；后续模板化时应优先跟随当前 `overview.md / state-machines.md / actions.md` 的主骨架，不要自行扩大成过细目录。

## 本地使用建议

- `Step 3` 是这份参考的主要使用步骤。
- 写状态机时先抓关键状态与切换条件，不要先写检测脚本。
- 写 action 说明时先分清 `Context Action` 和 `Operation Action`。
- 写 bindings 说明时只保留后续执行所需的最小映射信息。
- `Step 4` 可用它检查 Platform Core 是否越界替代了 Business Core。

## 来源文档

- `design/ascm/context-model-design/platform-core/overview.md`
- `design/ascm/context-model-design/platform-core/state-machines.md`
- `design/ascm/context-model-design/platform-core/actions.md`
