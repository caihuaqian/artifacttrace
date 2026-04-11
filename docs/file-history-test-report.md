# File History 功能测试报告

> 日期：2026-04-10
> 测试环境：Ubuntu Linux, Rust 1.94, 主模型 qwen-3.5-27b, 摘要模型 gemini-3.1-flash-lite

---

## 1. 功能概述

File History 是一套**跨 Agent 文件知识共享系统**，目标是减少多 Agent 协作中的重复文件读取开销。

**核心机制：**

1. Agent A 读取文件时，系统在后台用小模型（gemini-flash-lite）自动生成该文件的摘要
2. 当 Agent B（或 A 自己再次）读同一文件时，系统用小模型进行 **Sufficiency Check**——判断摘要是否满足当前需求
3. 满足 → 返回摘要（几百 bytes）；不满足 → 返回全文（几十 KB）
4. delegate 模式下，父 Agent 的文件知识通过 **Layer 2.5** 自动注入子 Agent 的 system prompt

**关键设计：**

| 组件 | 说明 |
|---|---|
| 摘要存储 | 按 agent/文件路径的 JSONL 文件 |
| mtime 校验 | 文件被外部修改后自动清空历史，保证数据新鲜 |
| Sufficiency Check | 小模型判断"摘要够不够用"，避免不必要的全文传输 |
| 并发生成 | tokio JoinSet 并行调用小模型 |
| enableFileHistory 开关 | 配置项，支持 A/B 对比 |

---

## 2. 测试场景与结果

### 2.1 大文件重复读取（单文件概览）

**设置：** 80KB 的 JS 文件（250 个函数），同一个 agent 先后读取两次，第二次应命中摘要。

| 指标 | 首次读取 (Run 1) | 摘要命中 (Run 2) | 节省 |
|---|---|---|---|
| 主 LLM input tokens | 33,149 | 5,875 | **82.3%** |
| 文件内容传输量 | ~59,000 bytes | ~750 bytes | **98.7%** |
| force=true 次数 | N/A | 0 | — |

> Sufficiency Check 判定摘要足够，直接返回摘要，agent 未请求全文。

### 2.2 多 Agent 委派（Coordinator → Worker）

**设置：** Coordinator 读 30KB 文件后，Worker 以 delegate 模式接手任务，自动继承 Coordinator 的文件摘要。

| Agent | Input Tokens | Output Tokens | 说明 |
|---|---|---|---|
| Coordinator | 33,137 | 411 | 读全文 |
| Worker (delegate) | 5,318 | 162 | 使用 Coordinator 的摘要 |

**Worker token 节省：84.0%**

Layer 2.5 注入确认：日志中出现 `Injected file history from parent agent: coordinator`。

### 2.3 复杂开发任务（13 文件电商系统 + 添加优惠券功能）

**设置：** Express.js 电商系统（13 个 JS 文件，27KB），任务："添加优惠券功能"。

**流程：** Coordinator 读全部 13 个文件理解架构 → Worker 以 delegate 模式实现 Coupon model + routes + 修改 Order。

| 指标 | FH ON | FH OFF | 对比 |
|---|---|---|---|
| Coordinator input tokens | 13,537 | 13,537 | 相同 |
| Worker input tokens | ~156,000 | ~216,000 | -28% |
| **总 input tokens** | **~170,000** | **~230,000** | **-28%** |
| Worker 读文件数 | 7 | 13 | -46% |
| 其中用摘要的 | 4 | 0 | — |
| 其中读全文的 | 3 | 13 | — |
| force=true 次数 | 0 | N/A | — |
| 创建 Coupon.js | YES (196 行) | YES (113 行) | — |
| 创建 coupons.js | YES | YES | — |

**意外发现 — FH ON 代码质量更高：**

| 对比项 | FH ON | FH OFF |
|---|---|---|
| Coupon.js 行数 | 196 行 | 113 行 |
| Model 层校验逻辑 | 有（折扣值范围、日期、使用次数） | 无 |
| 库存回滚保护 | 有 | 无 |
| calculateTotals 折扣逻辑 | 完整（百分比 + 固定金额） | 基础 |

**可能原因：** 摘要过滤了不相关文件的噪音内容，agent 的有效上下文信噪比更高，使 LLM 能将更多注意力分配给真正相关的代码。

### 2.4 代码审查（5 文件安全漏洞检测）

**设置：** 用户管理服务（5 个 JS 文件，15KB），含故意植入的安全漏洞。Coordinator 读代码 → Worker 做安全审查。

| Agent | Input Tokens | Output Tokens | 读文件数 |
|---|---|---|---|
| Coordinator | 9,866 | 1,072 | 5 |
| Worker (delegate) | 12,574 | 1,959 | 5 |

Worker 成功识别出 SQL 注入、认证缺陷、敏感数据暴露等安全问题。

---

## 3. 数据汇总

### 3.1 Token 节省

| 场景 | 文件规模 | Token 节省 | 特点 |
|---|---|---|---|
| 大文件概览 | 80KB, 1 文件 | **82%** | 摘要足够，无需全文 |
| 多 Agent 委派 | 30KB, 1 文件 | **84%** | 子 Agent 自动继承摘要 |
| 复杂开发任务 | 27KB, 13 文件 | **28%** | 部分文件需全文，部分用摘要 |

### 3.2 小模型开销

小模型在两个环节产生开销：

| 环节 | 触发时机 | 每次开销 |
|---|---|---|
| **摘要生成** | 首次读取文件后，后台异步生成 | ~170 input tokens/文件 |
| **Sufficiency Check** | 每次 read_file 命中历史时 | ~120 input tokens/次 |

**13 文件开发任务的小模型总开销：**

| 项目 | Tokens |
|---|---|
| 摘要生成（13 文件） | ~2,210 input |
| Sufficiency Check（7 次） | ~840 input |
| **小模型总计** | **~3,050 input** |
| 主 LLM 总消耗 | ~170,000 input |
| **小模型占比** | **< 2%** |

小模型（gemini-flash-lite）的单价远低于主模型（qwen-3.5-27b），实际费用占比可忽略不计。

### 3.3 性能开销

| 指标 | 数值 |
|---|---|
| 5 文件摘要生成（并发） | ~20-30 秒 |
| 13 文件摘要生成（并发） | ~30-60 秒 |
| 单次 Sufficiency Check | ~2-3 秒 |
| 摘要生成时机 | 后台异步，不阻塞主流程 |

---

## 4. 技术架构

```
                    ┌─────────────────────────────────────┐
                    │           Agent Executor             │
                    │                                     │
                    │  ┌───────────┐   ┌──────────────┐   │
                    │  │ read_file │──▶│ File History  │   │
                    │  │   tool    │   │   Storage     │   │
                    │  └─────┬─────┘   │  (JSONL)     │   │
                    │        │         └──────┬───────┘   │
                    │        ▼                │           │
                    │  ┌───────────────┐      │           │
                    │  │  Sufficiency  │◀─────┘           │
                    │  │    Check      │                   │
                    │  │ (small model) │                   │
                    │  └───────┬───────┘                   │
                    │          │                           │
                    │    YES ──┤── NO                      │
                    │    │     │    │                      │
                    │    ▼     │    ▼                      │
                    │ 返回摘要  │  返回全文                  │
                    └─────────┴───────────────────────────┘

      delegate 时：
      ┌──────────┐    Layer 2.5     ┌──────────┐
      │Coordinator│ ──────────────▶ │  Worker   │
      │ 文件历史   │   注入父 agent   │ system    │
      │          │   的文件摘要      │ prompt    │
      └──────────┘                  └──────────┘
```

**核心代码路径：**

| 模块 | 路径 | 职责 |
|---|---|---|
| 存储 | `crates/core/src/file_history/storage.rs` | JSONL 持久化、加载、格式化 |
| 校验 | `crates/core/src/file_history/classifier.rs` | mtime 校验、读后写失效 |
| Prompt | `crates/core/src/file_history/prompts.rs` | 摘要生成 + sufficiency check prompt |
| 处理器 | `crates/executor/src/runner/file_history_processor.rs` | 文件操作分类 + 并发摘要生成 |
| 拦截 | `crates/executor/src/runner/tools/read_file.rs` | read_file 历史拦截 + sufficiency check |
| 注入 | `crates/executor/src/runner/prompt.rs` | Layer 2.5 foreign agent summary |
| 调度 | `crates/api/src/ws/methods/run/scheduler.rs` | delegate 模式下加载父 agent 历史 |

---

## 5. 结论

1. **大幅降低 token 消耗**：概览/委派场景节省 80%+，复杂开发任务节省 ~28%
2. **不牺牲任务完成率**：所有场景均正确完成任务（创建文件、识别漏洞）
3. **代码质量可能更好**：FH ON 在开发任务中产出了更完整、更健壮的代码
4. **小模型开销极低**：占主 LLM 消耗的不到 2%，且费用远低于主模型
5. **零 force=true**：Sufficiency Check 有效避免了不必要的全文重读

---

## 6. 下一步计划

接入 **SWE-bench Verified + SWE-Effi** 标准 benchmark：

- **SWE-bench Verified**：500 个真实 GitHub issue，评估 resolve rate
- **SWE-Effi**：在 SWE-bench 基础上加入 token/成本/时间效率指标（EuTB、EuCB）

目标：用学术界公认的 benchmark 证明 File History **"在不牺牲效果的前提下大幅降低成本"**。
