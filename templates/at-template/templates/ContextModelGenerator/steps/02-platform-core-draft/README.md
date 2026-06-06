# Step 2 · 02-platform-core-draft

## 一句话定位
这是“证据沉淀 + Platform Core 初步提炼”的步骤，不只是抽象分析。

## 本步骤做什么
本步骤位于 Step 1（范围与输入确认）之后、Step 3（Business Core refinement）之前。

先把 profile 原始证据规范落到 `platform-core/dev/`，再基于这些证据提炼一版 `Platform Core` 草稿，重点整理：
- states
- actions
- state-machines

## 先读什么输入
优先读取 `steps/01-scope-and-inputs/result.md`，从中确认本轮最小上下文：
- 系统名称
- 目标网址 / 入口链接
- 本轮范围
- 排除项
- 登录策略
- 待确认项

如果 Step 1 已明确“由人手动登录后再继续”，本步骤应在该前提下开始，不额外扩写登录流程。

## 怎么推进
1. 先确认当前 active page，以及识别依据
2. 明确 `target-hint`、`output-dir`、`output-basename`
3. 执行 pre-profile capture，并在该动作发生时实时取当前时间生成 pre 目录
4. 启动 trace，并在 trace start 发生时再次实时取当前时间生成 trace 目录；随后由用户按真实路径操作页面
5. 停止 trace，执行 post-profile capture，并在该动作发生时再次实时取当前时间生成 post 目录
6. 将结果按目录规范落到 `platform-core/dev/`
7. 再从 dev 证据中提炼 `states / actions / state-machines`

补充约定：
- `{时间戳}` 统一使用 `yy_MM_dd_HH_mm_SS`
- pre / trace / post 三个目录的时间戳应分别在各自动作发生时通过 shell 获取当前时刻，不复用同一个 profile 起始时间戳
- 目录示例：
  - `platform-core/dev/{pre时刻时间戳}_capture_{页面语义名}_pre/`
  - `platform-core/dev/{trace-start时刻时间戳}_trace_{页面语义名}/`
  - `platform-core/dev/{post时刻时间戳}_capture_{页面语义名}_post/`

## 输出看哪里
本步骤的结果主要沉淀在两处：
- `platform-core/dev/`：profile 原始证据
- 基于 dev 证据形成的 `states / actions / state-machines` 草稿方向

本目录内的 `TASK.md`、`README.md`、`checklist.md`、`references.md` 负责说明做法与边界，不替代正式 Platform Core 正文。

## skills 的角色
`skills/` 是执行支撑层，用来帮助 capture / trace 与证据获取。

它很重要，但不等于最终 `Platform Core` 正文；不要把 skill 使用说明直接写成平台语义结论。

## 明确不做什么
- 不直接写完整 `Business Core`
- 不把文档退化成脚本操作说明
- 不堆 selector / locator 清单
- 不把内容写成 Playwright 教程

## 交接去向
完成后交给 `steps/03-business-core-refinement/`。

交接时至少要让下一步看明白：
- 哪些 states 已较稳定
- 哪些 actions 已较稳定
- 哪些 state-machines 已能成立
- 哪些命名或范围仍待确认
