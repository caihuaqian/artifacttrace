# TODO: Codex External Agent 对齐执行清单

本文件面向后续 Codex 实施。协议确认来源见 `TODO.prune.md`；本文件只列需要保持/执行的工程事项。

## 1. 已确认协议

### `return.json`

- 所有 runner 命令都写 `$OUTPUT_DIR/return.json`。
- 基础字段使用现有 runner 风格：
  - `runId`
  - `sessionId`
  - `status`
  - `message`
  - `duration_ms`
  - `modelCallId`（send/update-context）
  - `replyContent`（可选冗余字段）
  - `error`（失败时）
- `status` 只允许：
  - `completed`
  - `failed`
  - `takeover_ready`
- 超时、阻塞、上下文满、页面异常等都统一写 `failed`，原因写入 `message` / `error`。
- 不使用 `summary`、`fullMessagePath`、`fileUpdatesPath`、`artifactsDir`、`nextActionHint` 作为基础字段。

### `custom_env_vars.sh`

- 只由 `runner.sh init` 输出。
- 路径保持 `$OUTPUT_DIR/custom_env_vars.sh`。
- Rust create/init 逻辑读取 `.at/run/{init_run_id}/output/custom_env_vars.sh`。
- 不改为 `$RUN_DIR/custom_env_vars.sh`。

### `trace.jsonl`

- `init`、`takeover`、`status` 不写 trace。
- `send`、`update-context` 必须写 `$RUN_DIR/trace.jsonl`。
- 最终回复以 `trace.jsonl` 为权威来源，不以 `return.json.replyContent` 为准。
- trace schema 以 Rust `crates/core/src/trace_event` 为准。
- 顶层必需字段：
  - `event_id`
  - `event_type`
  - `timestamp`
  - `run_id`
  - `agent_id`
  - `model_call_id`
- model_call 事件要求：
  - `model_call_started`: 有 `tail`，无 `head`
  - `model_call_completed`: 有 `tail` 和 `head`
  - `model_call_failed`: 有 `tail` 和 `head`
- `tail.algorithm` 必须存在。
- `tail.configuration` 可为空对象，建议包含 `session_id`。
- `tail.inputs` 可为空数组。
- `head.outputs[]` 如存在，必须包含 `data_type`、`data_id`、`ref_type`。
- `head.outputs[].data_type` 必须使用 Rust `DataType` 枚举值。
- 当前不要使用 `thinking_chain`、`references`、`context_update` 作为 `data_type`。

### `update-context`

- `update-context` 是需要的。
- 输入以这两个文件为准：
  - `$HISTORY_SUMMARY_FILE`
  - `$RECENT_CONVERSATION_FILE`
- 不使用 `$CONTEXT_UPDATE_FILE` 作为协议输入。
- 输出 `$RUN_DIR/trace.jsonl` 和 `$OUTPUT_DIR/return.json`。
- 图片/附件产物先不纳入本项。

## 2. 已对齐文件

- `README.runner_interface.md`
- `README.runtime.md`
- `README.external_agent_tool.md`
- `ref-scripts/README.md`
- `ref-scripts/write_return_json.py`
- `ref-scripts/write_trace_events.py`
- `claude_code_local/runner.sh`
- `kimi-chat/runner.sh`
- `qwen-chat/runner.sh`
- `gpt-chat/runner.sh`
- `opl-chat/runner.sh`

## 3. 后续校验任务

- 为 `return.json` 增加 schema 校验脚本，至少检查字段和 `status` 枚举。
- 为 `trace.jsonl` 增加 schema 校验脚本，至少检查 Rust `TraceEvent` 可反序列化所需字段。
- 扫描所有 runner，禁止输出非法 trace `data_type`：
  - `thinking_chain`
  - `references`
  - `context_update`
- 校验 `init` 不创建 `$RUN_DIR/trace.jsonl`。
- 校验 `takeover` / `status` 不创建 `$RUN_DIR/trace.jsonl`。
- 校验 `send` / `update-context` 的 `modelCallId` 与 trace 中 `model_call_id` 一致。

## 4. 暂不处理

- 图片/附件产物字段协议。
- `artifactsDir` / `artifacts` 数组设计。
- 图片/附件是否写入 `trace.jsonl.head.outputs`。

这些内容保留在 `TODO.external_agent_img.md` 和 `TODO.prune.md` 第 9 项中，后续单独确认。
