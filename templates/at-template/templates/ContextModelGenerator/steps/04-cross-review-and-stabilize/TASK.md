# TASK · 04-cross-review-and-stabilize

## 位置

这是 Context Model 生成总链路的第 4 步，也是当前步骤链的收口步骤。

它位于 `Platform Core` 与 `Business Core` 初步成形之后，负责交叉校验、人工 Review 与稳定化输出口径。

## 目标

- 检查 `Business Core` 与 `Platform Core` 分层是否清楚
- 检查业务语义与平台语义能否彼此承接
- 检查关键结论是否有 evidence 或人工确认支撑
- 收敛命名、术语、边界与待确认项
- 为正式正文与 `review-notes.md` 准备稳定口径

## 主要输入

- `ContextModelGenerator/TASK.md`
- Step 1 的范围说明与 evidence 入口
- Step 2 的 `Platform Core` 草稿
- Step 3 的 `Business Core` 提炼结果
- 相关参考卡片、源设计文档与人工审阅意见
- `references/context-model-overview.md`
- `references/platform-core-overview.md`
- `references/business-core-overview.md`
- `references/skill-mapping-notes.md`

## 本步骤的校验重点
本步骤除了一般性的交叉 review，还应显式检查以下问题：
- `Platform Core` 与 `Business Core` 是否仍保持分层清楚
- Step 2 是否正确使用了 skills 作为执行支撑，而没有把 skill 文档直接当成 `Platform Core` 正文
- Step 3 是否已经把平台观察结果向上提炼为业务语义，而没有把平台状态、点击路径或脚本参数直接抬升到业务层
- 当前 Context Model 是否已经具备后续稳定提炼 Skill 的信息基础

## 预期产出

本步骤当前只产出**步骤目录文档**，用于指导交叉校验与稳定化：

- `README.md`
- `checklist.md`
- `references.md`
- `TASK.md`

本步骤后续支撑的正式产物方向：

- `ContextModelGenerator/business-core/`
- `ContextModelGenerator/platform-core/`
- `ContextModelGenerator/review-notes.md`
- `ContextModelGenerator/README.md`

## 明确不做什么

- 不新建一套额外方法论分支
- 不直接扩写正式 `business-core/` / `platform-core/` 正文
- 不把证据不足的结论写成既定事实
- 不把本步骤扩写成完整评审模板大全

## 完成判定

满足以下条件即可视为本步骤完成：

- Business / Platform 两层边界清楚
- 两层内容可相互承接，而不是各写各的
- 关键结论具备 evidence 或人工确认依据
- 命名、术语、边界的主要问题已被识别
- 已为正式正文与 `review-notes` 形成稳定输出口径

## 交接去向

完成后可进入正式正文编写与审阅沉淀，例如：

- `ContextModelGenerator/business-core/`
- `ContextModelGenerator/platform-core/`
- `ContextModelGenerator/review-notes.md`
- `ContextModelGenerator/README.md`

交接重点：

- 哪些内容可直接落入正式正文
- 哪些内容应进入 `review-notes.md`
- 哪些内容仍需人工确认后再落文