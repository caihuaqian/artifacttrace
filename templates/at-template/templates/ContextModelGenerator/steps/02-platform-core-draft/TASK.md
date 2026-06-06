# TASK · 02-platform-core-draft

## 位置
这是 Context Model 生成总链路的第 2 步。

它位于范围确认之后、Business Core 提炼之前，负责先形成一版 `Platform Core` 草稿。

一句话定位：这是“证据沉淀 + Platform Core 初步提炼”的步骤，不只是抽象分析。

## 目标

### 目标 A：把 `platform-core/dev/` 的证据沉淀规则写清楚
让执行者能够按一致规则完成：
- active page 识别
- pre-profile capture
- trace start
- 用户人工操作
- trace stop
- post-profile capture
- 结果按目录规范落盘
- 执行记录补全

### 目标 B：从 `platform-core/dev/` 提炼第一版 Platform Core
基于 dev 中累积的 capture / trace 证据：
- 抽取页面状态（states）
- 抽取触发变化的动作（actions）
- 抽取状态迁移关系（state-machines）

## 主要输入
- 根 `TASK.md`
- `steps/01-scope-and-inputs/result.md`
- `platform-core/dev/` 下已有 capture / trace 证据（若已有历史样本）
- 页面流转、界面结构、截图、录屏等材料
- 与平台执行相关的人工说明、异常样例与运行约束
- `skills/` 目录中的执行支撑材料，尤其是用于 capture / trace 的 skill

Step 2 应优先从 `steps/01-scope-and-inputs/result.md` 读取本轮最小上下文，如系统名称、入口、范围、排除项、登录策略与待确认项。

## skills 在本步骤中的角色
- skills 是执行支撑，不是最终 `Platform Core` 正文
- 本步骤使用 skills 生成 capture / trace 证据
- 不把 skill 使用说明直接写成平台语义正文

## 预期产出
本步骤当前主要产出两类内容：

### 一类：步骤目录文档
- `TASK.md`
- `README.md`
- `checklist.md`
- `references.md`

### 二类：Step 2 的结果输出

#### A. 证据层输出
证据层固定落在：
- `platform-core/dev/`

这一层继续承载：
- pre / trace / post profile 结果
- 本轮执行记录
- 后续提炼 `states / actions / state-machines` 时所依赖的原始证据

#### B. 平台语义层输出
平台语义层落在 `platform-core/` 的正式区域，承载基于 dev 证据提炼出的 `state-machine` 与 `actions` 草稿。

目录设计总原则：简单时用单文件，复杂时升级为目录。

可接受的输出形态如下：

##### state-machine 的输出
- 简单结构：`platform-core/state-machine.md`
- 复杂结构：`platform-core/state-machines/{xxx}/state-machine.md`

##### actions 的输出
- 简单结构：`platform-core/actions.md`
- 复杂结构：`platform-core/actions/{action-name}/...`
- 如有必要，也可按动作族分组为：`platform-core/actions/{group-name}/...`

统一规则：
- action 与 state-machine 在正式输出层默认分离维护
- state-machine 负责状态、迁移、进入 / 退出条件，以及对 action 的引用
- action 的详细定义与实现附件统一落在 `platform-core/actions/` 体系下，不放在 `platform-core/state-machines/{xxx}/` 下面

##### action 的组成方式
- 简单 action 可先写在 `platform-core/actions.md`
- 复杂 action 可升级为 `platform-core/actions/{action-name}/` 或按动作族分组
- 必须保留 `md` 文件承载动作语义定义；脚本仅作为实现支撑，不替代动作语义定义

说明：本步骤先形成草稿即可，重点是建立“证据层 → 抽象层”的稳定施工路径。

## 执行顺序

### 1. 先读取 Step 1 结果并确认 active page
执行 profile 之前，先结合 `steps/01-scope-and-inputs/result.md` 明确：
- 当前系统名称、入口链接与本轮范围
- 登录是否属于本轮关注范围，或是否由人手动登录后再继续
- 当前前台 tab 是什么
- 用什么依据识别它
- 本次页面语义名是什么

如果这一步不明确，不进入后续执行。

### 2. 生成本次 profile 的目录与命名
每次 profile 至少要先想清楚三件事：
- `target-hint`
- `output-dir`
- `output-basename`

命名建议：
- `{时间戳}` 统一使用：`yy_MM_dd_HH_mm_SS`
- `{页面语义名}` 若能稳定预判，则直接使用稳定、可复用、便于后续归并的页面语义名
- `{页面语义名}` 若暂时无法稳定判断，可先使用中性、可追溯、不会误导语义的临时名落盘；后续结合 capture / trace 内容分析后，再统一重命名为最终页面语义名，注意各目录保留各自生成时的原始时间戳，不需要强行对齐成同一时刻。
- `basename` 默认与当前使用的 `{页面语义名}` 一致；若当前使用的是临时名，则后续重命名时应同步调整 basename
- 目录使用时间戳前缀
- pre-capture / trace / post-capture 的目录时间戳必须分别在各自动作真正发生时实时获取，不复用同一个 profile 起始时间戳
- 生成目录名时应通过 shell 获取当前时刻；不要在 profile 开始前一次性算好三个目录名后复用同一个时间戳

推荐目录模式：
- pre-capture：`platform-core/dev/{pre时刻时间戳}_capture_{页面语义名}_pre/`
- trace：`platform-core/dev/{trace-start时刻时间戳}_trace_{页面语义名}/`
- post-capture：`platform-core/dev/{post时刻时间戳}_capture_{页面语义名}_post/`

补充要求：
- pre / post capture 目录必须不同，避免覆盖
- trace 目录也必须单独存在
- pre / trace / post 三个目录不应共享同一个时间戳；应分别反映各自动作真实发生时刻
- 不允许直接平铺写到 `platform-core/dev/` 根目录
- 临时名应使用占位式命名，不要伪装成已确认页面语义
- 若采用临时名，后续执行记录中应能追溯“原临时名 → 最终页面语义名”的对应关系

### 3. 执行 start profile
`start profile` 的含义固定为：
1. 先执行一次 pre-profile capture
2. 再启动 tracing

要求：目标页与输出参数传递正确，且结果目录明确落在 `platform-core/dev/...`。

补充要求：
- 执行 pre-profile capture 时，实时获取当下时刻并生成 pre-capture 目录名
- 启动 tracing 时，再次实时获取当下时刻并生成 trace 目录名
- 不要沿用 pre-capture 时已经生成的时间戳作为 trace 目录时间戳

### 4. 用户手工操作页面
tracing 期间由用户按真实业务路径操作；若本轮操作目标或中途补充说明对后续命名有帮助，应写入执行记录。

### 5. 执行 stop profile
`stop profile` 的含义固定为：
1. 先停止 tracing 并完成 trace 落盘
2. 再执行一次 post-profile capture

停止后，应至少形成关键 trace 元数据与 capture 产物，并分别落在对应目录中。

补充要求：
- 执行 post-profile capture 时，应实时获取当下时刻并生成 post-capture 目录名
- 不要沿用 start profile 早先生成的 pre 或 trace 时间戳作为 post-capture 目录时间戳

### 6. 补全本次执行记录
每次 profile 结束后，应记录至少这些信息：
- active page 名称
- 匹配依据
- pre-capture 目录
- trace 目录
- post-capture 目录
- basename
- 若本轮先使用临时页面名落盘，需记录“原临时名 → 最终页面语义名”的映射关系
- 本轮用户大致做了什么
- 如有异常，异常是什么

### 7. 从 dev 提炼 states / actions / state-machines
当 `platform-core/dev/` 中已有一轮或多轮证据后，开始提炼：
- 先识别 states：体现页面或流程所处的稳定业务状态
- 再识别 actions：体现触发变化的用户动作或系统动作
- 再组织 state-machines：表达状态之间的迁移关系

提炼后，需进一步决定输出格式：
- state-machine：简单时用 `platform-core/state-machine.md`，复杂时升级为 `platform-core/state-machines/{xxx}/state-machine.md`
- actions：简单时用 `platform-core/actions.md`，复杂时升级为 `platform-core/actions/{action-name}/...`，必要时可按动作族分组

关系要求：
- state-machine 文档负责描述状态、迁移、进入 / 退出条件，以及引用了哪些 action
- action 的详细说明、脚本样例与辅助文件统一沉淀在 `platform-core/actions/` 体系下
- 若某个 action 需要脚本与说明共同沉淀，至少保留一个 `md` 文件表达动作语义

要求：
- state 要尽量体现业务语义
- action 要尽量体现用户意图
- 若同一动作依赖上下文条件，应记录条件

## 明确不做什么
- 不把本步骤退化为只会跑脚本、不做提炼
- 不把内容写成 selector 清单、locator 清单或 Playwright 教程
- 不直接越界写完整 Business Core
- 不把脚本实现细节当成平台语义本体

## 完成判定
满足以下条件即可视为本步骤完成：

### 证据层完成
- 执行者知道如何按统一规则把 profile 结果落到 `platform-core/dev/`
- active page、target-hint、output-dir、output-basename 的要求清楚
- pre / trace / post 结果已分目录落盘
- 执行记录已补全

### 抽象层完成
- 已基于 dev 证据提炼出至少一版候选 states
- 已提炼出至少一版候选 actions
- 已形成至少一版 state-machine 草稿或迁移说明
- 已根据复杂度选择合适的正式输出形态
- 若 state-machine 采用目录模式，目录职责清晰，且 `{xxx}` 使用稳定语义名
- state-machine 与 action 在正式输出层已保持分离
- 若 actions 采用目录模式，目录组织方式清晰，且 action-name 或 group-name 使用稳定语义名
- 若某个 action 附带脚本实现，仍保留 `md` 语义说明文件

## 交接去向
完成后进入：
- `steps/03-business-core-refinement/`

交接重点：
- 哪些 state 最关键
- 哪些 action 最稳定
- 哪些迁移关系已经较明确
- 哪些命名仍需结合后续业务语义继续修订
- 哪些待确认项仍需在下一步继续澄清
