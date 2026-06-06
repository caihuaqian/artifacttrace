# Checklist · 02-platform-core-draft

- [ ] 已优先阅读 `steps/01-scope-and-inputs/result.md`，确认系统名称、入口链接、范围、排除项、登录策略与待确认项
- [ ] 已确认当前 active page、页面语义名，以及其匹配依据
- [ ] 已明确本次 profile 的 `target-hint`、`output-dir`、`output-basename`
- [ ] 已按顺序完成 pre-profile capture、trace start、用户操作、trace stop、post-profile capture
- [ ] pre / trace / post 结果已分别落到 `platform-core/dev/` 下独立目录，没有平铺到根目录
- [ ] pre / trace / post 目录时间戳均使用 `yy_MM_dd_HH_mm_SS`，且是在各自动作发生时通过 shell 实时获取，不复用同一个 profile 起始时间戳
- [ ] 已补全本次执行记录，包括 active page、匹配依据、各输出目录、basename、用户操作概况与异常情况
- [ ] 已开始基于 dev 证据提炼候选 `states / actions / state-machines`
- [ ] 已控制边界：不直接写完整 `Business Core`，不退化成脚本操作说明、selector 清单或 Playwright 教程
- [ ] 已整理好交给 `steps/03-business-core-refinement/` 的关键状态、动作、迁移关系与待确认项
