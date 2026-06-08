# TASK · 03-business-core-refinement

## 位置

这是 Context Model 生成总链路的第 3 步。

它位于 `Platform Core` 草稿之后，负责把平台观察结果向上提炼为稳定业务语义。

## 目标

- 基于 `Platform Core` 草稿、页面流、平台状态、动作、术语与人工理解
- 向上抽象出第一版 `Business Core`
- 收束为业务对象、业务用例、业务上下文三部分

## 主要输入

- 根 `TASK.md`
- `steps/01-scope-and-inputs/result.md`
- `platform-core/` 下的 `Platform Core` 正式草稿
- `steps/02-platform-core-draft/` 下的施工材料与执行记录
- 页面流、界面截图、状态切换说明、动作说明
- 菜单命名、表单字段、提示文案、术语说明
- 人工解释、领域知识与必要的业务确认
- `references/business-core-overview.md`
- `references/skill-mapping-notes.md`

Step 3 应优先读取 `steps/01-scope-and-inputs/result.md` 获取本轮范围、排除项、登录策略与待确认项；再结合 `platform-core/` 的正式平台语义草稿与 Step 2 施工材料，向上提炼业务语义。

## 与 Skill 的关系
本步骤不直接编写 `skill.md`，但应意识到 `Business Core` 的组织方式会直接影响后续 Skill 是否能被稳定提炼出来。

可把本步骤的抽象结果理解为后续 Skill 的上层语义来源之一，例如：
- `Object Model` 更接近 Skill 中的 `What`
- `Business Context` 更接近 Skill 中的 `When`
- 风险、限制、确认要求会影响 Skill 中的 `Allowed`
- `Use Case` 更接近 Skill 中的 `How`

因此本步骤要注意：
- 写业务语义，而不是写页面按钮步骤
- 写业务成立条件，而不是写平台检测逻辑
- 不要把 DOM、selector、Playwright、脚本参数直接暴露为业务层产物

## 预期产出

本步骤当前只产出**步骤目录文档**，用于指导 `Business Core` 提炼：

- `README.md`
- `checklist.md`
- `references.md`
- `TASK.md`

本步骤后续支撑的正式产物方向：

- `business-core/object-model.md`
- `business-core/use-case.md`
- `business-core/business-context.md`

## 明确不做什么

- 不直接创建正式 `business-core/` 正文
- 不脱离 Platform Core 与证据材料主观定义业务模型
- 不把页面名、按钮名、跳转路径直接当成业务语义
- 不把 selector、URL、view 布局、等待条件带入业务层正文

## 完成判定

满足以下条件即可视为本步骤完成：

- 对象、用例、业务上下文三部分边界清楚
- 能说明这些语义如何从平台观察结果中抽象而来
- 内容表达的是业务语义，而不是页面实现
- 未把平台状态或点击路径直接抬升成 Business Core
- 结果可供后续正式正文直接承接

## 交接去向

完成后进入：

- `steps/04-cross-review-and-stabilize/`

交接重点：

- 哪些业务语义已经稳定
- 哪些内容仍停留在平台观察层
- 哪些命名、边界或术语仍需交叉校验