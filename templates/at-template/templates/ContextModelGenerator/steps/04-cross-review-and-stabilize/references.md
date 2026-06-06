# References · 04-cross-review-and-stabilize

## 本步骤最相关的本地参考

- `ContextModelGenerator/steps/01-scope-and-inputs/README.md`
  - 用于确认本轮范围、排除项与 evidence 入口
- `ContextModelGenerator/steps/02-platform-core-draft/README.md`
  - 用于回看平台层草稿的目标、边界与交接提醒
- `ContextModelGenerator/steps/03-business-core-refinement/README.md`
  - 用于回看业务层提炼方法与去平台化要求
- `ContextModelGenerator/references/context-model-overview.md`
  - 用于检查 Context Model 两层结构是否仍清楚
- `ContextModelGenerator/references/platform-core-overview.md`
  - 用于检查状态 / 动作 / 绑定是否仍留在平台层
- `ContextModelGenerator/references/business-core-overview.md`
  - 用于检查对象 / 用例 / 业务上下文是否仍留在业务层
- `ContextModelGenerator/references/skill-mapping-notes.md`
  - 用于反查当前结果是否足以支撑后续 Skill 生成

## 使用方式

### 1. 先按步骤文档回看施工意图

先回看 Step 1~3 的步骤目录文档，确认各步原本的目标、输入与边界，避免在交叉校验时重新发明流程。

### 2. 再按参考卡片检查两层边界

用 `context-model-overview`、`platform-core-overview`、`business-core-overview` 交叉检查：

- 哪些内容应留在业务层
- 哪些内容应留在平台层
- 哪些内容只是支撑后续 Skill，而不应直接暴露为正文

### 3. 最后用 Skill Mapping 做反向压力测试

不是让本步骤去写 Skill，而是反问：

- 当前对象、用例、上下文是否足够清晰
- 当前平台状态与动作是否足够支撑执行
- 命名与边界是否稳定到可以进入后续正式正文

## 本步骤提醒

- 如果 `Platform Core` 退化成页面操作清单，需在本步骤明确指出，不应直接带入正式正文。
- 如果 `Business Core` 仍大量使用页面词汇，应继续收敛，不应直接视为稳定业务语义。
- 如果证据不足，应留下待确认项，而不是在本步骤补写成定论。