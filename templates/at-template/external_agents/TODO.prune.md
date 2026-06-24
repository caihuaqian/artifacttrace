# TODO: External Agent 输出规范对齐

目的：先把 `external_agents` 目录中输出格式相关的冲突点逐项确认，再修改文档、参考脚本和各 runner，使协议口径一致。

## 处理流程

1. 逐项确认下面的待决问题。
2. 确认后更新规范文档，优先明确唯一权威来源。
3. 按确认后的规范修改 `ref-scripts`。
4. 按确认后的规范修改各模板 `runner.sh`。
5. 增加或补齐最小校验脚本，验证 `return.json`、`trace.jsonl`、`custom_env_vars.sh` 输出。

## 待确认问题

### 1. `return.json` 字段命名

状态：已确认，以当前 runner 输出为准。

确认结论：

- 使用 `message`、`duration_ms`、`modelCallId`。
- `replyContent` 保留为可选字段。
- `summary`、`fullMessagePath`、`fileUpdatesPath`、`artifactsDir`、`nextActionHint` 不作为基础字段。
- `agentId` 不作为 `return.json` 必需字段。

原冲突：

- `README.runner_interface.md` 使用 `message`、`duration_ms`、`modelCallId`。
- `ref-scripts/write_return_json.py` 使用 `summary`、`fullMessagePath`、`fileUpdatesPath`、`artifactsDir`、`nextActionHint`，并包含 `agentId`。
- 现有 runner 大多使用 `message`、`duration_ms`、`modelCallId`，部分还写 `replyContent`。

### 2. `return.json.status` 枚举

状态：已确认，使用接口文档的三种状态。

确认结论：

- 只允许 `completed`、`failed`、`takeover_ready`。
- `timeout` 不作为独立状态，统一使用 `failed` 并在 `message` / `error` 中说明。
- `blocked`、`running` 不属于当前 external agent `return.json.status` 协议。

原冲突：

- 接口文档核心状态：`completed`、`failed`、`takeover_ready`。
- 参考脚本还支持：`running`、`blocked`、`timeout`。

### 3. `custom_env_vars.sh` 输出路径

状态：已确认，以 Rust 读取逻辑为准，统一为 `$OUTPUT_DIR/custom_env_vars.sh`。

确认依据：

- `crates/executor/src/tools/external_agent.rs` 在 create 后台 init 完成后读取 `.at/run/{init_run_id}/output/custom_env_vars.sh`。
- `crates/executor/src/external_loop/legacy.rs` 也读取 `run_dir_path.join("output/custom_env_vars.sh")`。
- 各 runner 当前通过 `CUSTOM_ENV_VARS_FILE="$OUTPUT_DIR/custom_env_vars.sh"` 写出该文件。

确认结论：

- `custom_env_vars.sh` 由 `runner.sh init` 输出。
- 输出路径保持 `$OUTPUT_DIR/custom_env_vars.sh`。
- 不改为 `$RUN_DIR/custom_env_vars.sh`。

原冲突：

- 主接口文档写 `$OUTPUT_DIR/custom_env_vars.sh`。
- 部分说明文字写 `$RUN_DIR/custom_env_vars.sh`。
- runner 实现基本使用 `$OUTPUT_DIR/custom_env_vars.sh`。

### 4. `trace.jsonl` schema

状态：已确认，以 Rust `crates/core/src/trace_event` 为准。

确认依据：

- `TraceWatcher` 使用 `serde_json::from_str::<TraceEvent>()` 解析 `trace.jsonl`。
- 顶层 `TraceEvent` 必需字段：`event_id`、`event_type`、`timestamp`、`run_id`。
- 外部 agent 的 model_call 事件必须带 `agent_id` 和 `model_call_id`。
- `tail` / `head` 在 Rust 类型上是 `Option`，但 model_call 事件按 Rust factory 语义应包含：
  - `model_call_started`: 必须有 `tail`，不需要 `head`
  - `model_call_completed`: 必须有 `tail` 和 `head`
  - `model_call_failed`: 必须有 `tail` 和 `head`
- `tail.algorithm` 必须存在；`tail.inputs` 和 `tail.configuration` 可为空，但建议写 `session_id`。
- `head.outputs[].data_type` 必须使用 Rust `DataType` 枚举值，不能使用 `thinking_chain`、`references` 等未定义值。
- `head.outputs[]` 如存在，必须包含 `data_type`、`data_id`、`ref_type`；`size` / `content` 可选，但文本回复必须写 `content`。

确认结论：

- `event_id`、`timestamp` 必需。
- `tail.algorithm` 必需；`tail.configuration` 可为空对象，但建议包含 `session_id`。
- `head.outputs[].data_id`、`ref_type` 必需；`size` 建议写入。
- `model_call_completed` / `model_call_failed` 应包含 `tail`；`tail.inputs` 可以是空数组。

原冲突：

- `README.runner_interface.md` 的 trace 示例较简化。
- `ref-scripts/write_trace_events.py` 增加 `event_id`、`timestamp`、`data_id`、`ref_type`、`size` 等字段。
- 各 runner 有手写 trace，字段不完全一致。

### 5. `send` 的最终回复位置

状态：已确认，以 `trace.jsonl` 为准。

确认结论：

- 框架展示最终回复时必须读取 `trace.jsonl` 的 `model_call_completed.head.outputs`。
- `return.json.replyContent` 只作为可选冗余字段，不能作为权威来源。
- 后续如需限制 `replyContent` 大小，可作为独立清理项处理。

原冲突：

- trace 规范要求回复在 `trace.jsonl` 的 `head.outputs` 中。
- 多个 runner 同时在 `return.json` 中写 `replyContent`。
- `replyContent` 未在核心接口文档中明确为正式字段。

### 6. `update-context` 输入与输出

状态：已确认，`update-context` 进入协议。

确认结论：

- `update-context` 是需要的。
- 输入以 `$HISTORY_SUMMARY_FILE` 和 `$RECENT_CONVERSATION_FILE` 为准。
- 不使用 `$CONTEXT_UPDATE_FILE` 作为协议输入。
- `update-context` 必须写 `$RUN_DIR/trace.jsonl` 和 `$OUTPUT_DIR/return.json`。
- 本项输出先不考虑图片/附件产物。

原冲突：

- `README.runner_interface.md` 写输入为 `$CONTEXT_UPDATE_FILE`。
- `README.runtime.md` 更强调 `$HISTORY_SUMMARY_FILE` 和 `$RECENT_CONVERSATION_FILE`。
- 现有 runner 多数按历史摘要/最近对话来拼 prompt。
- 文档标注 `update-context` 入口仍待设计。

### 7. `takeover` 与 `status` 是否写 trace

状态：已确认，`takeover` 与 `status` 不写 `trace.jsonl`。

确认结论：

- `takeover` 只写 `$OUTPUT_DIR/return.json`，不写 `$RUN_DIR/trace.jsonl`。
- `status` 只写 `$OUTPUT_DIR/return.json`，不写 `$RUN_DIR/trace.jsonl`。
- 这两个命令属于框架控制/查询流程，不进入用户可见的 model_call 事件流。

原状态：

- 文档明确 `takeover`、`status` 不写 `trace.jsonl`。
- 现有设计看起来一致。

### 8. `init` 是否允许写 trace

状态：已确认，`init` 不写 `trace.jsonl`。

确认结论：

- `init` 只写 `$OUTPUT_DIR/return.json` 和 `$OUTPUT_DIR/custom_env_vars.sh`。
- `init` 不写 `$RUN_DIR/trace.jsonl`。
- 初始化过程中的外部调用只进入 stdout/stderr/debug log，不进入用户可见的 model_call 事件流。

原状态：

- 文档明确 `init` 不写 `trace.jsonl`。
- `init` 只写 `return.json` 和 `custom_env_vars.sh`。

### 9. 图片与附件产物字段

当前冲突：

- `TODO.external_agent_img.md` 提到在 `return.json` 中标记图片产物。
- `ref-scripts/write_return_json.py` 支持 `artifactsDir`。
- 核心接口文档没有正式定义图片/附件产物输出格式。

需要确认：

- 图片、附件是否通过 `artifactsDir` 表达？
- 是否需要 `artifacts` 数组，包含类型、路径、mime、说明？
- 产物是否也要写入 `trace.jsonl.head.outputs`？

## 建议修改顺序

1. 先确认 `return.json` 的基础字段与 status 枚举。
2. 再确认 `trace.jsonl` 的最小必需 schema。
3. 然后确认 `replyContent`、`artifactsDir`、`update-context` 这类扩展字段。
4. 最后统一更新文档、`ref-scripts` 和所有 runner。

## 涉及文件

- `README.runner_interface.md`
- `README.runtime.md`
- `README.external_agent_tool.md`
- `ref-scripts/write_return_json.py`
- `ref-scripts/write_trace_events.py`
- `claude_code_local/runner.sh`
- `kimi-chat/runner.sh`
- `qwen-chat/runner.sh`
- `opl-chat/runner.sh`
- `gpt-chat/runner.sh`
