# TASK

## 任务名称
面向单个 Web 应用的 Context Model 建立

## 任务定位
本目录用于围绕某个具体 Web 应用，逐步建立完整的 Context Model。

这里的重点不是一次性写出最终正文，而是按步骤推进：
- 先明确范围与输入
- 再建立 Platform Core
- 再提炼 Business Core
- 最后做交叉校验与稳定化

本文件是**总览型任务定义**，负责说明整条任务链在做什么、为什么这样分步，以及各步骤之间如何衔接。

## 与 steps 的关系
- 根 `TASK.md` 负责总目标、总流程、总体角色分工、总体边界与总体验收口径
- `steps/{step_n}/TASK.md` 负责各自步骤的详细施工说明
- 更细的输入输出目录约定、执行顺序、局部命名规则，应优先写在对应步骤的 `TASK.md` 中，而不是全部堆在根 `TASK.md`

换句话说：
- 根 `TASK.md` 回答“整件事是什么”
- `steps/.../TASK.md` 回答“这一步具体怎么做”

## 总体目标
针对某个 Web 应用，形成一套可追溯、可迭代、可供后续 Skill 生成与进一步理解使用的 Context Model。

该 Context Model 当前按两层理解：
- `Platform Core`：平台上如何观测、如何建立上下文、如何执行
- `Business Core`：业务上是什么、何时成立、系统提供什么能力

在实际推进中，证据会先沉淀，再逐步抽象：
- 原始证据先进入 `platform-core/dev/`
- 再从这些证据提炼 `states / actions / state-machines`
- 再继续向上形成 `Business Core`

## 总体步骤链
当前任务按以下 4 步推进：

1. `steps/01-scope-and-inputs/`
   - 明确当前建模范围、输入材料、排除项与 evidence 入口
2. `steps/02-platform-core-draft/`
   - 基于技能与观察结果形成 Platform Core 草稿
   - 包含 `platform-core/dev/` 的原始证据沉淀与初步 state / action / state-machine 提炼
3. `steps/03-business-core-refinement/`
   - 基于 Platform Core 继续向上提炼 Business Core
4. `steps/04-cross-review-and-stabilize/`
   - 交叉校验、收敛术语、稳定输出口径

## 顶层产物目录约定
根 `TASK.md` 适合补充**总览级目录约定**，用于说明最终主要产物会落在哪些子目录；
更细的目录命名、单步输入输出路径、一次执行的落盘规则，则继续放在各步骤的 `TASK.md` 中。

当前建议按以下顶层结构理解：

- `platform-core/`
  - 平台层语义与执行支撑层产物
  - 包括原始证据沉淀区 `platform-core/dev/`
  - 以及后续逐步提炼的 `states/`、`actions/`、`state-machines/` 等内容
- `business-core/`
  - 业务层语义产物
  - 后续主要承接 `object-model.md`、`use-case.md`、`business-context.md`
- `steps/`
  - 任务分步施工说明
  - 每一步的详细输入、输出、目录约定与执行细节，应优先写在这里
- `references/`
  - 方法参考、边界说明与设计口径摘录
- `skills/`
  - 支撑 `Platform Core` 建立的执行能力，不是最终 Context Model 正文

补充说明：
- `platform-core/` 与 `business-core/` 属于最终正式产物的两大主目录
- `platform-core/dev/` 属于证据层，不等同于正式正文
- 根 `TASK.md` 只说明这些目录各自承担什么角色，不展开到某一步的具体落盘细节

## 协作角色
当前主协作链以三方为主：
- 用户：提供目标应用、手工执行页面操作、补充业务语义与人工判断
- 阿工：执行本地脚本、整理本地产物、按步骤要求落盘与形成结构化结果
- 阿排：维护任务文档、划分步骤边界、澄清约束与验收标准

说明：
- 当前流程不默认依赖阿器
- 如后续确有额外在线取证或复杂浏览器外部操作需求，再单独引入

## 总体边界
- 不把根 `TASK.md` 写成某一步的详细操作手册
- 不把步骤级的输入输出目录细节全部堆在总览层
- 不把 skill 使用说明直接等同于 Context Model
- 不把平台细节直接写回 Business Core
- 不要求一次性把整个应用全部建模完，允许按证据逐轮迭代
