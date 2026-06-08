# references

## 本步骤最相关的本地参考

### 1. 上游范围与约束入口

来源：`steps/01-scope-and-inputs/result.md`

本步骤重点使用：

- 本轮系统名称、入口与范围
- 排除项、登录策略与待确认项
- 需要带入业务语义提炼的上下文边界

关键提醒：

- Step 3 应先确认本轮范围，再向上提炼业务语义
- 不要脱离 Step 1 已确认边界，擅自扩大业务解释范围

### 2. Platform Core Overview

来源：`references/platform-core-overview.md`

本步骤重点使用：

- 平台层负责说明“平台上如何观测、如何建立、如何执行”
- 状态、动作、绑定是平台落地语义，不应直接替代业务层定义
- `Context Action` 与 `Operation Action` 的区分，有助于判断哪些动作只是平台准备，哪些动作可能支撑业务能力

关键提醒：

- 不要把平台状态机直接改写成业务生命周期
- 不要把页面操作清单直接上升为 Use Case 清单

### 3. Business Core Overview

来源：`references/business-core-overview.md`

本步骤重点使用：

- `Business Core` 由 `Object Model / Use Case / Business Context` 组成
- 它回答的是业务对象、业务能力、能力成立条件
- 它不包含 DOM、selector、Session State、执行脚本与调度细节

关键提醒：

- 业务层应写稳定语义，不写页面实现
- `Business Context` 表达的是业务条件，不是平台检测方式

### 4. Skill Mapping Notes

来源：`references/skill-mapping-notes.md`

本步骤重点使用：

- 后续 Skill 需要承接 `What / When / Allowed / How`
- 本步骤提炼出的对象、用例、上下文，会直接影响后续 Skill 的可读性与稳定性

关键提醒：

- 不要为了后续 Skill 生成，就提前把业务层写成技能调用说明
- 要先把业务语义提纯，再考虑后续映射

### 5. Platform Core 正式层与 Step 2 材料

来源：

- `platform-core/` 下的正式平台语义草稿
- `steps/02-platform-core-draft/` 下的施工材料

本步骤重点使用：

- 页面/界面流转
- 平台状态
- 动作分类
- 平台观察证据

关键提醒：

- `steps/02-platform-core-draft/` 是施工指引层，`platform-core/` 才是正式平台语义层
- 平台观察结果是本步骤的重要输入，不是最终业务语义本体
- 必须经过抽象、合并、去平台化，才能进入 Business Core

## 本步骤使用这些参考的方式

- 先读 `steps/01-scope-and-inputs/result.md` 确认本轮范围与约束
- 再用 Platform Core 相关材料确认“看到了什么、做了什么”
- 再用 Business Core 参考判断“这些现象在业务上意味着什么”
- 最后用 Skill Mapping Notes 反查：当前提炼结果是否足够稳定、清晰、可继承
