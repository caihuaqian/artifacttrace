# File History 测试指南

## 前置条件

### 1. 编译

```bash
# 需要 Rust 1.85+
rustup default stable
cargo build --release
```

### 2. 依赖

```bash
pip install websockets
```

### 3. 配置 `.at/settings.json`

关键字段：

```json
{
  "defaultModel": "labgateway/qwen-3.5-27b",
  "summaryModel": "labgateway/gemini-3.1-flash-lite",
  "enableFileHistory": true
}
```

- `summaryModel` — 用于生成文件摘要和 sufficiency check 的小模型（越快越好）
- `enableFileHistory` — 功能开关，设为 `false` 可关闭以进行 A/B 对比

### 4. 启动服务器

```bash
RUST_LOG=debug ./target/release/at serve --settings .at/settings.json 2>&1 | tee at.log &
```

---

## 测试脚本

所有脚本在项目根目录下运行：`python3 tests/<script>.py`

### e2e_test_advantage.py — 基础优势验证

验证两个核心场景：

1. **大文件 token 节省**：生成 80KB 文件，Run 1 读全文，等待 summary 生成，Run 2 读摘要
2. **多 agent delegate**：coordinator 读文件后 delegate 给 worker，worker 靠摘要工作

```bash
# 需要手动启动服务器
python3 tests/e2e_test_advantage.py
```

预期输出：
```
Run 1: ~33,000 input tokens
Run 2: ~6,000 input tokens
Token savings: ~80%
Delegate injection: PASS
```

### e2e_test_ab_compare.py — A/B 对比（安全审查场景）

自动切换 `enableFileHistory` ON/OFF，在同一任务上对比：

- coordinator 读 5 个文件（`tasks/code-review-test/src/`）
- worker 以 delegate 模式做安全审查

```bash
# 会自动启停服务器，无需手动启动
python3 tests/e2e_test_ab_compare.py
```

输出对比表格，包含 coordinator/worker 各自的 input tokens、model calls、force=true 次数。

### e2e_test_overview_ab.py — A/B 对比（概览场景）

同一个大文件读两次，对比 FH ON/OFF 时第二次读取的 token 消耗。

```bash
python3 tests/e2e_test_overview_ab.py
```

这是 file history 优势最明显的场景（摘要足够，不需要 force）。输出包含主 LLM 和 summary LLM 的 token 分开统计。

### e2e_test_dev_task.py — 复杂开发任务 A/B 对比

13 个文件的电商项目（`tasks/dev-task-test/src/`），任务是"添加优惠券功能"：

- coordinator 读全部 13 个文件理解架构
- worker 以 delegate 模式实现 Coupon model + routes + 修改 Order

```bash
python3 tests/e2e_test_dev_task.py
```

验证：worker 读了多少文件、force 了几个、token 总量对比、是否成功创建了 Coupon.js 和 coupons.js。

### e2e_test_code_review.py — 代码审查（单次运行）

不做 A/B 对比，只跑一次完整流程：coordinator 读代码 → worker 做安全审查，输出审查报告。

```bash
# 需要手动启动服务器
python3 tests/e2e_test_code_review.py
```

---

## 测试项目

| 目录 | 规模 | 用途 |
|---|---|---|
| `tasks/code-review-test/src/` | 5 文件, 15KB | 用户管理服务，含安全漏洞，用于安全审查测试 |
| `tasks/dev-task-test/src/` | 13 文件, 27KB | 电商订单系统，用于"添加优惠券功能"开发任务测试 |

## 注意事项

1. **Summary 生成延迟**：summary LLM 生成摘要需要时间，脚本中的等待时间需根据实际模型速度调整。`gemini-3.1-flash-lite` 约 20-30s 完成 5 个文件，`qwen-3.5-27b` 需要 60-90s。

2. **API Key 过期**：`.at/settings.json` 中的 apiKey 可能过期，如遇到 `400 Bad Request: Authentication Error` 需更换。

3. **查看小模型 token**：在 `at.log` 中搜索 `[SummaryTokens]`：
   ```bash
   grep "\[SummaryTokens\]" at.log
   # 输出: summary_input=210 summary_output=1
   ```

4. **查看 sufficiency check 判断**：
   ```bash
   grep "sufficiency" at.log
   ```

5. **File history 存储位置**：
   ```
   tasks/{task_id}/tasks/{task_id}/.at/file_history/{agent_id}/*.jsonl
   ```

6. **清理测试数据**：
   ```bash
   rm -rf tasks/{task_id}/.at tasks/{task_id}/tasks
   ```
