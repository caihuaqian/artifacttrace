# Codex Local

本地 Codex CLI 外部智能体模板，用于代码生成和文件修改。

## 前置条件

需要本机已安装并登录 Codex CLI：

```bash
codex --help
codex login
```

## Runner 命令

```bash
source "$RUN_DIR/env.sh" && external_agents/codex_local/runner.sh init
source "$RUN_DIR/env.sh" && external_agents/codex_local/runner.sh send
source "$RUN_DIR/env.sh" && external_agents/codex_local/runner.sh update-context
source "$RUN_DIR/env.sh" && external_agents/codex_local/runner.sh takeover
source "$RUN_DIR/env.sh" && external_agents/codex_local/runner.sh status
```

## 环境变量

| 变量 | 说明 |
|------|------|
| `WORKING_SUBDIR` | 相对于 task 的子目录，Codex 在该目录启动 |
| `HTTP_PROXY` | HTTP 代理地址；配置后框架会注入给 runner 和 Codex CLI |
| `HTTPS_PROXY` | HTTPS 代理地址；配置后框架会注入给 runner 和 Codex CLI |

`send` 和 `update-context` 使用 `codex exec resume "$SESSION_ID"` 继续 init 创建的非交互会话。
`HTTP_PROXY` / `HTTPS_PROXY` 来自 session 的 `custom_env_vars`，会由框架写入 `env.sh`，runner 不需要额外解析。

## 输出

- `init` 写 `$OUTPUT_DIR/return.json` 和 `$OUTPUT_DIR/custom_env_vars.sh`
- `send` / `update-context` 写 `$RUN_DIR/trace.jsonl` 和 `$OUTPUT_DIR/return.json`
- `takeover` / `status` 只写 `$OUTPUT_DIR/return.json`
