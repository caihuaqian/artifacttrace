# skill-summary

当前默认使用统一入口：`skills/profiler.py`。

它用于把 profile 过程按固定顺序落盘到 `platform-core/dev/`：
- `--mode start`：先做 pre-profile capture，再启动 tracing
- `--mode stop`：先停止 tracing 并落盘，再做 post-profile capture

## 推荐用法

### start profile
```bash
python3 skills/profiler.py \
  --mode start \
  --cdp-port 9222 \
  --target-hint "成果披露列表" \
  --page-name "results_disclosure_list"
```

### stop profile
```bash
python3 skills/profiler.py \
  --mode stop \
  --cdp-port 9222 \
  --target-hint "成果披露列表" \
  --page-name "results_disclosure_list"
```

## 常用参数

- `--mode`：`start` 或 `stop`
- `--cdp-port`：CDP 端口，默认 `9222`
- `--target-hint`：用于匹配当前 tab 的标题或 URL 片段
- `--page-name`：页面语义名，用于目录命名
- `--basename`：输出文件 basename，默认与 `page-name` 一致
- `--output-root`：证据输出根目录，默认 `platform-core/dev`
- `--server`：trace server 地址，默认 `http://127.0.0.1:8765`
- `--trace-id`：`stop` 模式可选，指定要停止的 trace

## 输出规则

`profiler.py` 会把 profile 产物按步骤分别落到独立目录：
- pre-capture：`platform-core/dev/{timestamp}_capture_{page-name}_pre/`
- trace：`platform-core/dev/{timestamp}_trace_{page-name}/`
- post-capture：`platform-core/dev/{timestamp}_capture_{page-name}_post/`

其中 pre / trace / post 的时间戳分别在各自执行时实时生成，不复用旧时间戳。

## 说明

`profiler.py` 是统一入口；底层仍由两个基础 skill 提供能力：
- `skills/cdp-page-capture/`
- `skills/cdp-tab-tracing/`

通常先按 `profiler.py` 使用即可；只有在需要排查底层行为、修改实现细节或单独调用 capture / trace 能力时，再进一步读取这两个 skill 目录下的文档与脚本。
