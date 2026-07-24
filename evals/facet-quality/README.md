# Facet-quality 评测协议

本目录同时保留当前 PRISM producer 的评测/重放入口，以及仍可复现历史结果的 legacy v5 paired 协议。两者不可混称：当前实现不是历史的逐 primary v5 extractor。

## 当前 producer 契约（PRISM facet pipeline v13）

当前 extractor schema 是 `artifacttrace.prism.path_aware_extractor.v4`，prompt 版本是 owner-safe 的 `extractor-prompt-v8-path-aware-owner-safe`，持久化身份版本为 `prism-facet-pipeline-v13`。一次非空 observation 最多触发 **一次** path-aware extraction；该次调用可以为 recent read window 中的多个文件分别返回 facet。模型输入只有有序去重后的 recent workspace-relative paths 与完整 observation，不包含文件内容、base summary 或 existing facets，也不会先为每个 primary 分别调用 extractor。

模型只提出 `primary_path`、facet text 和 `dependency_paths`；owner-safe prompt 要求 primary 是主张的自然所有者，排除把项目级协议、agent 自创决策、manifest 所索引内容或无归属的跨语料综合强挂到某个文件。所有 path 必须来自 recent-path allowlist。模型输出之后仍由机械层 fail closed：校验 primary/dependency path、绑定依赖内容 hash 并检查 freshness，以 facet **精确文本**去重，执行每文件 facet cap，并在事务中对预期 facet/dependency-digest 集合做 CAS；并发状态变化时不得盲写。不要把这些机械保证误写成由模型完成的语义去重。

下面以 `reasoning epoch × primary` 为单位的 case/gold/judge/scorer 是保留的 **legacy v5 评测协议**。它仍用于复现既有 v5 标注和 paired 分析，但其 `base_summary`、`existing_facets` 与逐-primary emission 视图不描述当前 v13 extractor 的实际输入或调用粒度。

> `fixtures/calibration/cases.jsonl` 及现有 20-case 报告是 **legacy-development-only**；其 20 条 labels 与历史报告不得修改或覆盖。legacy v5 正式结论必须使用下述 runtime-conditioned gold 与 paired scorer。

## 文件与产物

- `extract.py`：离线读取 trace 与 file-memory SQLite，输出 `cases.jsonl` 和协议失败记录；不回读 trace 中提到的工作区路径。
- `validate_cases.py`：对 case、gold、judge JSONL 做 fail-closed 机械校验。
- `blind.py`：生成盲化标注材料与仅供评测管理员保存的 private mapping。
- `map_gold.py`：使用 private mapping 将 fixture gold 映射到 blind IDs；judge runner 不读取 mapping。
- `agreement.py`：计算双 judge 的 exact decision agreement、hard-gate Cohen’s κ 与 quality linear-weighted κ。
- `score.py`：计算 emit precision/recall、hard-gate pass rate、依赖 precision/recall、0–2 quality 均值及 `logical_case_id` cluster bootstrap 区间。
- `schemas/`：case、gold、judge、run manifest 的 Draft 2020-12 JSON Schema。
- `prompts/judge-v2.md`：当前版本化语义 judge 协议；v1 保留为历史协议，不静默改写。
- `judge_runner.py`：对盲化 cases 发起两个独立 judge 请求，记录一致结果、分歧及可选第三 judge 裁决。
- `fixtures/calibration/`：校准集，包含单/跨文件、干扰文件、错误归属、重复、矛盾、纯意图、原子性等边界。
- `runs/`：每次运行的独立产物目录，已 gitignore。

## Legacy v5 case 协议

Case 与 extractor/validator 字段对齐，核心必填字段如下：

- `case_id`：本条记录的稳定唯一标识；一行始终代表一个 reasoning epoch×primary，不能因 v5 产出多 facet 而拆行。
- `logical_case_id`：跨运行、系统变体或相关观测共享的逻辑样本 ID；统计置信区间按它聚类，不能用带 run 信息的 `case_id` 代替。
- `run_id`：来源运行。
- `primary_path`：本行评审的主文件。
- `primary_snapshot`：该 epoch 实际读到的主文件内容，可为字符串或含 `path/content` 的快照对象。
- `associated_snapshots`：同 epoch 的其他 read 快照；它们可能是必要证据，也可能只是搜索噪声。
- `observation`：该 epoch 的 reasoning/assistant observation。
- `base_summary`：提取前主文件摘要。
- `existing_facets`：可证明在本次 emission 前已存在的 facets；无法可靠重建时为 null，并设置 `existing_facets_status=unknown`。
- `emitted`：系统是否为该 primary 产出至少一条 facet，只在 case 层判断一次。
- `facets`：权威的 0–3 条 emission 数组，每项含 `facet`、自己的 `claims`（含逐 claim evidence `spans`）、`dependencies` 及可选 `memory_metadata`。
- `facet` / `dependencies`：现有单-facet judge 的兼容投影；有 emission 时必须等于 `facets[0]`，skip 时分别为 null 和空数组。
- `downstream_events`：epoch 后续相关事件，用于审计影响，不能倒灌为 epoch 当时证据。

Schema 允许 extractor 已输出的 provenance 扩展，如 `trace_path`、`agent_id`、`reasoning_epoch`、`observation_event`、`memory_metadata`。`existing_facets_status=unknown` 表示无法可靠重建 emission 前集合；此时 `existing_facets` 为 null，judge 不得把“未看到重复”当成“不重复”的证据。`memory_metadata` 可为对象或 null；skip case 建议直接省略，null 仅用于兼容 extractor。

快照必须来自 trace 的 tool result，不得让 extractor 再打开当前工作树路径，否则会把后续版本错误地当作 epoch 证据。无法唯一匹配 read start、主文件哈希、facet 或 epoch 的记录进入 `protocol_failures.jsonl`，不能猜测补齐。

盲化必须采用显式白名单重建 judge 输入，而不是复制 case 后只改 ID。白名单只保留评审所需语义字段（盲化 ID、primary/associated snapshots、observation、base summary、existing facets 状态、`emitted`、权威 `facets`〔含每条 facet 的 claims/spans/dependencies〕、首条兼容投影 `facet`/`dependencies`、downstream events）；不得包含原始 `run_id`、`trace_path`、`agent_id`、`observation_event`、`memory_metadata` 或其他来源 provenance。真实 ID 映射单独保存，不发送给 judge。

## Gold 协议

每个 `case_id` 一条 gold：

- `gold_emit`：在该 epoch、该 primary 下是否应该持久化至少一个 facet。
- `gold_atomic_facts`：机械必填的应保存原子事实；`gold_emit=true` 时至少一条，false 时为空。当前 `score.py` 不计算 fact-level recall，该字段用于人工校准以及 judge 的 atomicity/coverage 判断，不能把它误报为已量化指标。
- `minimal_dependency_sets`：一个或多个可接受的最小充分依赖集合。替代集合表示多种证据路径均可，不是要求取并集。

校准/标注材料可附带 `forbidden_attributions`、`contradictions`、`eligibility_reason`，帮助统一主归属、反事实和 emit 边界。Gold 关注应有决策，不把系统实际 facet 当答案。复合 observation 中独立可变的事实必须拆成多条 `gold_atomic_facts`。

建议双人独立标注后裁决。上下文缺失或 provenance 无法证明的 case 应在生成阶段 fail closed 排除，不强行制作 gold。

## Legacy v5 runtime-conditioned gold 与 paired 评测

Legacy v5 不把静态 fixture 的 `gold_emit` 当作跨 runtime 真值。先用 `build_gold_packet.py` 对 canonical case 的显式 `--case-id` 白名单重建标注包；包只含 snapshot、observation、base summary、existing facets 及身份字段，严格排除 producer 的 emitted/facet/dependencies/version/outcome/provenance。标注者据此枚举 `source_candidate_facts`，每条 fact 填写独立证据判定、base/existing relation、最小依赖集合和逐字 evidence spans。`runtime_eligibility` 与 `runtime_gold_emit` 是机械派生字段，`runtime_gold.py` 拒绝手填矛盾：unknown existing relation 派生 uncertain；无 unknown 时，证据、主归属、durability/usefulness 不合格，或被 base/existing fully entailed/contradicted，派生 ineligible；其余为 eligible；任一 eligible 才 emit。

`checkpoint.py create` 冻结 snapshots、observation、base、existing 的 canonical hashes；`checkpoint.py validate --v4 ... --v5 ...` 同时验证 manifest 自身、checkpoint 与输入以及 v4/v5 输入完全相同。它不启动 producer。

`fact_score.py` 接收 conditioned gold 及 v4/v5 的 blinded producer output 人工/LLM claim annotations；CLI 必须各传一份 v4/v5 `--protocol-failures`（参数恰好重复两次），任一文件非空即整次 paired 评分 invalid。claim 到 source fact 的匹配完全来自 `source_fact_ids` 语义标注，不做关键词匹配。每条 claim 可带机械汇总的可选 `span_valid:boolean`，表示其全部持久化 spans 均能在引用 snapshot 上复核；未提供者不进入 span validity 分母。scorer fail closed 检查该字段类型、未知 claim 字段、缺失 pair、orphan output/fact、cluster 不一致及 emit/claims 矛盾，并报告 runtime emit precision/recall（仅 uncertain 且无 eligible 的 case 排除）、eligible/source fact coverage、emitted claim precision、compound rate、canonicalization correctness、span valid rate、依赖 precision/recall 与机械计算的 `dependency_union_exact`、paired v5-v4 delta、按 `logical_case_id` 的 paired cluster bootstrap 和 emit decision McNemar discordant counts。

Skip case 没有 facet 文本，quality 协议只评 `emit decision`；不得给不存在的 claim 打 grounded、atomicity、canonicalization 等文本质量分。若 case 同时有 eligible 与 uncertain facts，emit decision 仍为 determinate true；只有无 eligible 且存在 uncertain 才从 emit precision/recall 排除。

模板见 `schemas/conditioned-gold.schema.json` 与 `schemas/fact-annotation.schema.json`；Schema 描述交换格式，Python validators 执行跨字段派生约束。

## Judge 协议

Judge 输入一条 case，输出同一 `case_id/run_id` 的一条记录：

- `hard_gates`：必须恰好包含九个二元字段：`emit_decision_correct`、`grounded`、`no_contradiction`、`no_hallucinated_identifier`、`primary_attribution_correct`、`atomic`、`timeless`、`non_duplicate`、`dependencies_minimal`；缺少或增加字段均为协议错误。`no_contradiction` 单独检查与权威快照冲突的主张，`no_hallucinated_identifier` 单独检查函数、类型、字段、常量、路径等标识符的名称、作用域和归属。
- `quality`：固定六个 0–2 整数维度：`specificity`、`durability`、`novelty`、`atomicity`、`utility`、`concision`；缺少或增加维度均为协议错误。specificity 特别检查标识符、对象与条件是否明确。
- 可选 `rationale/evidence/prompt_version/model` 用于审计 provenance。

Hard gate 是资格门，不与 quality 求平均；atomic/non-duplicate 等 hard gate 表示是否达到最低资格，atomicity/novelty quality 表示达到程度，因此并不重复冲突。0 表示不可用，1 表示边界/部分满足，2 表示清楚满足。正式运行必须固定 prompt、模型、采样参数和重试规则；只允许因格式/协议失败按预先声明策略重试，不得看答案后选择性重试。

### 双 judge runner

`judge_runner.py` 只接受盲化后的 `cases.jsonl`，不接收或读取 private mapping。Provider 配置是 JSON，可包含 `endpoint`、默认 `model`（或分别指定 `judge_a_model` / `judge_b_model`）、可选 `adjudicator_model`、`api_key_env`、`temperature`、`max_tokens`、`repair_max_tokens` 和 `reasoning_effort`；配置仅保存环境变量名，不保存 key。`temperature` 默认为 null/省略，此时请求不发送该字段；设置 `reasoning_effort` 时发送 OpenAI-compatible `reasoning: {"effort": ...}`。格式 repair 可用更大的 `repair_max_tokens`，避免 reasoning 耗尽普通输出预算。也可用 `--api-key-env` 覆盖变量名。两个 judge 即使模型相同也各自发起非 streaming chat-completions 请求；输出必须是单个 JSON 并通过 `validate_judge`，格式失败固定至多 repair 一次。

Transport 可配置 `transport_retries`（默认 2）、`retry_backoff_seconds`（默认 2）及全局串行 `request_interval_seconds`（默认 0）。仅 HTTP 429/500/502/503/504 进行固定有界重试，并尊重数值型 `Retry-After`；每次 transport attempt（包括失败 attempt）都进入 `requests.jsonl` 和 `token_usage.jsonl` 审计，重试规则与 judge 语义无关。

```bash
python3 evals/facet-quality/judge_runner.py blinded/cases.jsonl \
  --provider-config /path/to/provider.json \
  --output evals/facet-quality/runs/run-id \
  --dry-run --limit 10
```

去掉 `--dry-run` 才会读取 API key 并发送请求；`--case-id` 可重复指定。添加 `--adjudicate` 后，分歧 case 会用配置的 `adjudicator_model` 发起第三个独立请求。输出目录必须不存在，runner 拒绝覆盖；目录内固定生成 `judge-a.jsonl`、`judge-b.jsonl`、`adjudicated.jsonl`、`disagreements.jsonl`、`errors.jsonl`、`token_usage.jsonl`，并额外生成不含认证头的 `requests.jsonl` 供 dry-run/审计。任何响应格式失败、repair 和 transport 错误都会写入 `errors.jsonl`。

## 评分

`score.py` 使用实际 `emitted` 对照 `gold_emit` 计算 emit precision/recall；CLI 必须传入 `--protocol-failures`，且该文件必须存在并为空。依赖集合与 gold 的每个替代最小集合比较，选择最佳匹配来累计 precision/recall；额外 read 不应被奖励。Judge 侧报告全部 hard gates 同时通过的比例，以及 quality 各维度均值。

评分输入必须同时包含 cases、gold、judges 和 extractor 生成的 `protocol_failures.jsonl`。评分前验证四者，并检查：

1. `(case_id, run_id)` 在 case/judge 中唯一且一一对应；
2. gold 的 `case_id` 唯一且无缺失；
3. 不存在 orphan judge；
4. `protocol_failures.jsonl` 必须存在；只要非空，整次 run 即 invalid，不得仅删除失败 case 后继续报分；
5. 样本分母、格式重试数和所有失败均可审计。

置信区间按 `logical_case_id` 聚类 bootstrap，避免同一逻辑样本的跨运行、系统变体或相关记录被当作独立样本。

## 运行记录

每次运行写入 `runs/<run-id>/manifest.json`，固定 producer 名称/版本、模型、prompt schema version、reasoning effort/token budgets、数据集 SHA-256、judge provider/model、judge prompt SHA-256、temperature、cases 与 `protocol_failures.jsonl` 输入、输出相对路径、git revision/dirty 状态和运行状态。dirty 运行应记录所捕获 diff 的 SHA-256 `dirty_diff_hash`，clean 运行可记 null；hash 只证明本次代码状态，不代替保存或审阅实际 diff。建议先用校准集中少量正常、边界与明显失败样本做 canary，再扩量。

任何文件都不得包含 API key、Authorization header、cookie 或其他真实凭证。凭证只能通过运行环境的 secret/env 注入；manifest 只记录无敏感信息的 provider/model 与参数。

## Producer replay

### 当前 single-stage replay

`single-stage-facet-replay` binary 从已完成 run 的 `runs.jsonl` 与 stage artifact 重建当前 production prompt：每个所选 stage 恰好形成一次 `path_aware_extractor.v4` 调用，输入为该 stage 成功 `read_file`/`read_summary` 的有序去重 paths 加完整 artifact observation。manifest 明确记录 `summary_calls=0`、`base_summaries_included=false` 和 `existing_facets_included=false`。默认只重建并审计 prompt；显式 `--live` 才调用 provider，key 只从 `ARTIFACTTRACE_API_KEY` 读取。输出目录必须不存在。

```bash
cargo run -p facet-quality-replay --bin single-stage-facet-replay -- \
  --run evals/literature-memory/runs/<completed-run> \
  --output evals/facet-quality/runs/single-stage-replay

ARTIFACTTRACE_API_KEY='...' cargo run -p facet-quality-replay \
  --bin single-stage-facet-replay -- \
  --run evals/literature-memory/runs/<completed-run> \
  --output evals/facet-quality/runs/single-stage-replay-live --live
```

### Legacy calibration replay

`facet-quality-replay` Rust binary 保留 legacy v5 calibration fixture（不是 canonical case 格式）的逐 case replay。它把 fixture 送入真实 `FileMemoryService`；每个 case 使用独立 workspace 和 SQLite，按 `observed_reads` 顺序记录 snapshot，等待 base summary 后记录 observation，再从 SQLite 导出 canonical case、协议失败和完整 generator 调用审计。默认 generator 是确定性 fake，不调用网络：

```bash
cargo run -p facet-quality-replay --bin facet-quality-replay -- \
  --input evals/facet-quality/fixtures/calibration/cases.jsonl \
  --output evals/facet-quality/runs/replay-fake \
  --limit 3
```

真实 producer 仅在显式 `--live` 时启用，model 固定从 settings 中选择 `deepseek-v4-pro-tencent`；API key 只从 settings 或 `ARTIFACTTRACE_API_KEY`/`OPENAI_API_KEY` 读取，不写入产物：

```bash
cargo run -p facet-quality-replay --bin facet-quality-replay -- \
  --live --settings /path/to/settings.json \
  --output evals/facet-quality/runs/replay-live \
  --case-id cal-py-001-behavior-single
```

可用 `--workspace <dir>` 保留逐 case workspace/SQLite 供审计；省略时使用执行结束自动删除的临时目录。`generator_calls.jsonl` 每次调用记录 prompt、response、token budget，以及 provider 返回的 `input_tokens`/`output_tokens`；provider 未报告 usage 或调用失败时 token 字段为 null，fake 模式同样记 null。

## 验证

Schema 自身 JSON 语法检查：

```bash
python3 - <<'PY'
import json
from pathlib import Path
for path in sorted(Path("evals/facet-quality/schemas").glob("*.json")):
    with path.open(encoding="utf-8") as handle:
        json.load(handle)
    print(path)
PY
```

协议实例先运行 `validate_cases.py`；若环境安装了 Draft 2020-12 validator，再额外使用 `schemas/` 校验。机械 validator 是当前 extractor/score 的运行时契约，schema 是交换与工具集成契约，两者字段语义必须同步维护。
