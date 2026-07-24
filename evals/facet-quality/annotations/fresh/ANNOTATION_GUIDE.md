# Fresh 人工校准标注 SOP

本协议只用于 fresh-48-v1。48 个 slot 是预注册的分层采集位置（32 dev / 16 locked），不是 48 条答案；`pending` slot 在取得合法来源并物化 canonical case 与 frozen pre-emission base 前不可标注。严禁用 legacy 20 补齐、训练或调整 heldout/locked。

## 目录与身份

管理员为每轮建立独立目录：

```text
raw/
  phase-a/ann-XXXX.jsonl
  phase-a/ann-YYYY.jsonl
  phase-b/ann-XXXX.jsonl
  phase-b/ann-YYYY.jsonl
adjudication/
  phase-a.jsonl
  phase-b.jsonl
packets/                 # public blind packet
private/                 # blind_id ↔ slot_id，仅管理员
```

标注员仅使用随机匿名 ID `ann-[A-Z0-9]{4,12}`；文件和记录中不得出现姓名、MIS、邮箱。两名标注员独立完成，不查看彼此结果。原始 A/B 文件只追加或另存新版本，不以裁决结果覆盖。

## 生成材料

1. 管理员确认 slot 已由 `pending` 改为 `materialized`，canonical case 与 frozen base 都存在且一一对应。
2. 运行 `generate_packets.py`。脚本以语义字段白名单重建 packet，拒绝任何 label-like 字段。
3. packet 不含 slot、split、family 或来源 provenance；映射放在 private 目录。
4. locked 的 phase-B 默认硬封锁。仅在预注册的解锁时点，由管理员显式传 `--unlock-locked-phase-b`；不得因 dev 结果不理想提前解锁。

## Phase A：资格判定

按 `eligibility.schema.json`：检查快照可读、epoch 证据充分、primary 可唯一识别。三者均真才可 `eligible=true`。缺源码、epoch 对不上、primary 歧义、损坏或上下文不足时判不可用，并给出 exclusion reason 与证据引用。不要推测缺失事实，也不评价 producer 输出质量。

## Phase B：严格分离的 B1 gold 与 B2 output quality

仅对 A 裁决为 eligible 的 case 标注，且必须按以下两阶段执行，禁止在同一次标注中同时看 gold 输入和 producer 输出：

### B1：runtime-conditioned source-fact gold（先做并锁定）

管理员生成 **不含任何 producer emission** 的 gold-only packet，只含 snapshot、observation、frozen base summary、pre-emission existing facets 和盲化身份。标注员按 `phase-b1-gold.schema.json` 枚举 `source_candidate_facts`；每条事实独立填写 observation/snapshot support、primary attribution、durable/useful、`base_relation`、`existing_relation`、替代 `minimal_dependency_sets` 和逐字 `evidence_spans`。`runtime_eligibility` 与 `runtime_gold_emit` 必须按 runtime-conditioned 规则派生。B1 双人标注、裁决并冻结 hash 后，才允许生成 B2 packet；冻结后不得因看到 producer 结果修改 B1。

### B2：0–3 facets 输出质量（后做）

B2 packet 才展示 producer 的权威 `facets` 数组（0–3 条），但不得向标注员展示另一 variant、B1 标注者身份或其他来源信息。按 `phase-b2-output-quality.schema.json` 逐条审查全部 facets；任一 facet 对应 hard gate 失败则 case 该 gate 为 false，`dependencies_minimal` 逐 facet判断，quality 各维度取 facets 中最差值。0 facet 按 skip 协议评 emit decision 与 skip quality。B2 不重新制作或修改 source facts、base/existing relation 或 runtime gold。下游事件不可倒灌为 epoch 当时证据。旧 `phase-b.template.json` / `output-quality.schema.json` 仅为 v1 历史格式，不用于新标注。二阶段分别使用 `phase-b1.template.json` 和 `phase-b2.template.json`。


一致性门也分开报告：B1 报 source fact、relation、runtime eligibility/emit 一致性；B2 报九项 hard-gate κ 与六项 quality 线性加权 κ。不得用 B2 分歧反向重开 B1 gold。

## 一致性门与第三人裁决

- A 门：两人对 `eligible` 的原始一致率至少 0.90，且 Cohen's κ 至少 0.80。
- B 门：`gold_emit` Cohen's κ 至少 0.80；九项 hard-gate 的逐项 κ 均至少 0.70；六项 quality 的线性加权 κ 均至少 0.60。
- 任何门未达到：暂停 locked 解锁；先对 dev 分歧复训并重新做一轮独立 canary，不得改阈值追结果。
- 两人逐条不一致均交第三名匿名标注员。第三人只能看 blind packet、两份原始答案及指南，记录最终值、采用/重写理由和证据；不得删除原始记录。事实无法由 epoch 证据解决时，A 最终判不可用，而不是多数猜测。

## 禁止事项

不联网下载仓库或文献，不调用 API，不从 legacy 20 调参或填补 fresh slots，不把 locked 标注放入公开 packet，不在 materialization 前编写源码事实或 gold。运行 `validate_split.py` 后才能分发 packet。
