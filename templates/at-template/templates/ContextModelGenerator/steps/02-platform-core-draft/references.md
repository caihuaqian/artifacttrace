# References · 02-platform-core-draft

## 阅读顺序

### 1. 先读任务边界与上一步结果
- 根 `TASK.md`
  - 用于确认整条任务链中的总目标与步骤边界
- `steps/01-scope-and-inputs/result.md`
  - 用于读取本轮已确认的系统名称、入口链接、范围、排除项、登录策略与待确认项
- `steps/02-platform-core-draft/TASK.md`
  - 用于确认 Step 2 的正式目标、执行顺序、边界与交接要求

### 2. 再读 Platform Core 方法参考
- `references/platform-core-overview.md`
  - 用于确认 Platform Core 的角色，以及它与后续 Business Core 的分工
- `references/context-model-overview.md`
  - 用于回看整体 Context Model 结构，避免把 Step 2 写偏成完整业务建模
- `references/skill-mapping-notes.md`
  - 用于理解执行支撑层与正式产物层的关系，避免混淆 `skills/` 与 Platform Core 正文

### 3. 执行时再看 skills 支撑材料
- `skills/` 下与 capture / trace 相关的现行材料
  - 用于帮助完成 active page 识别、profile 执行与证据落盘
  - 这些内容属于执行支撑层，不等于最终 `Platform Core` 正文

## 本步骤的阅读重点
- 先证据、后提炼：先把 profile 证据规范落到 `platform-core/dev/`，再抽 `states / actions / state-machines`
- Step 2 的重点不是泛泛“平台观察”，而是建立“证据层 → 抽象层”的稳定路径
- 登录是否纳入范围，以 `steps/01-scope-and-inputs/result.md` 为准；不要在 Step 2 擅自扩大范围
- 若某些外部资料、历史设计稿或仓库外路径不可稳定访问，不要把它们继续写成当前仓库内的本地路径

## 交接给下一步时应保留
- 哪些 states 已较稳定
- 哪些 actions 已较稳定
- 哪些 state-machines 已初步成立
- 哪些命名、范围或异常仍需在 `steps/03-business-core-refinement/` 继续澄清
