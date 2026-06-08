# TASK · 01-scope-and-inputs

## 位置
这是 Context Model 建立总链路的第 1 步。

它位于正式建模之前，负责先完成 scope alignment，并为下一步提供可进入的最小上下文。

## 目标
- 阅读参考材料，先对齐 Context Model 分层与任务链
- 与用户确认当前建模对象、范围、目标与排除项
- 整理进入 `steps/02-platform-core-draft/` 所需的最小输入上下文

## 主要输入
优先参考以下材料：

### 本步骤目录内
- `steps/01-scope-and-inputs/references.md`
- `steps/01-scope-and-inputs/checklist.md`

### 根目录与总体参考
- `TASK.md`
- `TODO.md`
- `references/context-model-overview.md`
- `references/platform-core-overview.md`
- `references/business-core-overview.md`
- `references/skill-mapping-notes.md`

### 用户与当前任务输入
- 用户给出的目标应用范围、目标页面与限制条件
- 已知说明文档、术语、背景材料
- 当前已知但尚未系统整理的输入线索

## 预期产出
本步骤的产出应保持轻量，重点是为下一步建立共同入口。

### 本步骤目录内文档
- `steps/01-scope-and-inputs/README.md`
- `steps/01-scope-and-inputs/TASK.md`
- `steps/01-scope-and-inputs/checklist.md`
- `steps/01-scope-and-inputs/references.md`
- `steps/01-scope-and-inputs/result.md`

### `result.md` 的职责
用户交互过程中提取并确认下来的关键信息，应统一整理到 `steps/01-scope-and-inputs/result.md`。

建议至少记录：
- 系统名称
- 目标网址 / 入口链接
- 本轮建模目标
- 本轮覆盖范围
- 本轮排除项
- 登录相关策略（是否关注登录、是否由人手动登录、是否纳入本轮范围）
- 已知输入入口
- 待确认项或边界提醒
- 进入 `steps/02-platform-core-draft/` 所需的最小上下文

### 对下一步的交接内容
- 以 `steps/01-scope-and-inputs/result.md` 作为本轮 scope alignment 的主要结果输出
- 后续步骤优先从 `result.md` 读取已确认范围、入口、登录策略与待确认项

## 边界说明
Step 1 更像“scope alignment + handoff preparation”，而不是证据设计步骤。

因此本步骤：
- 不直接编写 `Platform Core` 正文
- 不直接编写 `Business Core` 正文
- 不详细展开截图、录屏、trace、capture 的沉淀方式
- 不详细规定证据命名、分类、编号等规则
- 不提前写 Step 2 的具体落盘细节

补充说明：
- 实际证据沉淀主要在 Step 2 中处理，并落到 `platform-core/dev/`
- Step 1 只需要把“下一步从哪里开始”说明清楚

## 完成判定
满足以下条件即可视为本步骤完成：
- 已完成参考材料的基本对齐
- 当前范围、目标、排除项清楚
- 用户与执行者对本轮边界已有共同理解
- 已知输入入口与待确认项可交接
- 下一步知道应进入 `steps/02-platform-core-draft/`

## 交接去向
完成后进入：
- `steps/02-platform-core-draft/`

交接时重点说明：
- 本轮只覆盖什么
- 暂不覆盖什么
- 当前有哪些已知输入入口
- 哪些问题仍待在后续步骤中继续澄清