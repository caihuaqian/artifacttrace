# 第3层：近期历史设计

## 1. 定位

近期历史（Layer 3）是多智能体文件中心任务中的“短期工作记忆层”。

它的作用不是简单保存最近聊天文本，而是为当前 agent 提供：

- 自己最近执行的连续性
- 其他 agent 最近产出的可复用结果
- 最近文件/目录/分析结果的关键变化
- 当前任务所依赖的近期上下文

---

## 2. 设计目标

Layer 3 需要同时满足以下目标：

1. 让当前 agent 能自然续跑自己的最近工作
2. 让当前 agent 能知道其他 agent 最近做了什么
3. 尽量复用已有读取/分析结果，减少重复读文件
4. 避免把已经失效的旧状态暴露为共享事实
5. 控制 token 成本，避免将所有最近 RUN 原样回放
6. 以文件/目录/共享内容为中心组织上下文

---

## 3. 总体结构

Layer 3 建议拆成两部分：

### 3.1 Self Recent Replay
当前 agent 自己最近 RUN 的 replay 片段。

作用：
- 保持当前 agent 的短期连续性
- 让其知道自己上一次做到了哪一步
- 支持后续继续使用工具、继续输出

---

### 3.2 Foreign Shared History
其他 agent 最近 RUN 转化后的共享历史。

作用：
- 让当前 agent 获知近期他人工作结果
- 复用他人读文件、分析、改文件的产物
- 避免将其他 agent 的原生 assistant/tool 轨迹伪装成当前 agent 的经历

---

## 4. Self Recent Replay 设计

### 4.1 基本原则
对于当前 agent 自己最近的 RUN，应保留较高保真度。

推荐保留：
- 该 RUN 的关键 user 输入
- 关键 assistant 响应
- 关键 tool call
- tool result
- 最终 assistant 输出

不推荐保留：
- 无意义寒暄
- 重复读取
- 失败后无价值重试
- 多轮中间口水解释

---

### 4.2 为什么当前 agent 自己要高保真
因为同一个 agent 在多轮执行中，需要保持“自我连续性”。  
如果最近自己的 RUN 过度摘要化，会导致它失去：

- 自己读过什么
- 自己验证过什么
- 自己做到哪一步
- 自己最后承诺了什么

---

### 4.3 推荐形式
当前 agent 的 recent replay 可以保留原生 message 结构：

- user
- assistant
- assistant.tool_calls
- tool
- assistant

但应做“关键链裁剪”，只保留对下一轮有用的部分。

---

## 5. Foreign Shared History 设计

### 5.1 基本原则
对于其他 agent 的近期 RUN，不应默认共享原生 tool trace。  
应优先共享“可复用工件”和“关键事件”。

也就是说，不优先共享：

- 其他 agent 的原生 assistant/tool message 序列

而优先共享：

- 文件观察结果
- 文件修改结果
- 分析结论
- 关键片段
- 外部副作用
- 关键最终回复

---

### 5.2 为什么不直接共享原生 tool trace
原因包括：

1. 原生 tool trace 属于别的 agent 的执行链，不是当前 agent 的经历
2. 直接共享 `tool` message 容易破坏工具调用语义一致性
3. 当前 agent 更关心“可复用结果”，而不是对方完整执行过程
4. 完整 trace 容易过长、噪声多、风格污染重

---

## 6. Layer 3 的核心单位：共享工件

### 6.1 定义
共享工件（Shared Artifact）指的是：  
某个 recent RUN 产出的、可以被其他 agent 复用的内容对象。

### 6.2 典型共享工件类型
- file_read：对文件的稳定观察结果
- file_write：文件写入结果
- analysis：分析结论、参数整理、提纲
- generated_content：生成的说明稿、文案、图示草稿
- observation：环境观察结果
- directory_change：目录变化事件

---

## 7. 文件读取结果的共享规则

这是 Layer 3 最关键的规则之一。

### 7.1 核心原则
不是所有 read 都可共享。  
只有在 RUN 结束时仍代表有效状态的读取结果，才进入共享范围。

---

### 7.2 文件级判断，而不是 RUN 级判断
共享判断必须按“文件对象”进行，而不是按“整个 RUN 是否发生过写”粗暴判断。

#### 正确判断方式
对每个文件单独判断：

- `read(fileX)` 之后，如果同一 RUN 中又 `write(fileX)`  
  → 该 read(fileX) 不作为共享观察结果

- `read(fileX)` 之后，没有 `write(fileX)`  
  → 该 read(fileX) 可作为共享观察结果

- `write(fileX)` 之后又 `read(fileX)`  
  → 该 post-write read(fileX) 可作为共享观察结果，且优先级更高

---

### 7.3 三类文件读取

#### A. Pre-write read
模式：
- `read(fileX)` → ... → `write(fileX)`

含义：
- 这是旧状态输入
- 默认不作为共享观察结果暴露

---

#### B. Stable read
模式：
- `read(fileX)` → ... → `end`
- 且中间没有 `write(fileX)`

含义：
- 这是对稳定状态的观察
- 可共享

---

#### C. Post-write read
模式：
- `write(fileX)` → ... → `read(fileX)`

含义：
- 这是对新状态的确认
- 强可共享

---

## 8. 文件写入结果的共享规则

### 8.1 文件写入通常应共享
若 recent RUN 修改了文件，应优先共享：

- 哪个文件被写了
- 是创建还是修改
- 最终结果摘要
- 如有 post-write read，可共享新状态观察

---

### 8.2 共享重点不是“写动作”，而是“写后状态”
因此优先共享：

- 写后文件版本
- 写后内容摘要
- 写后关键片段
- 修改影响

---

## 9. 分析结果的共享规则

### 9.1 可共享的分析结果
如果分析基于稳定输入，则可共享。

例如：
- read `design.md`
- 分析结构
- 未修改 `design.md`

这种分析结果可共享。

---

### 9.2 不稳定的分析结果
如果分析基于旧状态，并且该文件随后在同一 RUN 中被修改：

- 该分析更像“内部编辑依据”
- 默认不作为当前稳定共享结论暴露

此时更应共享：
- 修改后的文件结果
- 修改后的新摘要
- 若有 post-write read，则共享 post-write 分析

---

## 10. 目录/文件夹相关内容在 Layer 3 中的规则

### 10.1 进入 Layer 3 的目录信息
目录相关信息只有在它属于“近期事件/变化”时进入 Layer 3。

例如：
- 创建目录 `output/charts/`
- 清理目录 `tmp/`
- 在某目录下批量生成文件

### 10.2 不进入 Layer 3 的目录快照
像“当前目录有哪些文件”这种快照，应进入 Layer 4，而不是 Layer 3。

---

## 11. Foreign Shared History 的推荐粒度

建议对其他 agent 的 recent RUN 采用以下共享层级：

### 11.1 Level 1：事实摘要
只共享：
- 做了什么
- 结果是什么

适合低成本说明。

---

### 11.2 Level 2：关键结论 + 元数据
共享：
- 文件路径
- 版本信息/hash/mtime
- 内容摘要
- 关键结论
- 是否建议重读

这是默认推荐层级。

---

### 11.3 Level 3：关键片段原文
当后续任务依赖文本细节时，共享关键原文片段。

---

### 11.4 Level 4：详细事件展开
只在极少数情况下使用，例如：
- 当前 agent 需要接续对方的中间状态
- 用户明确要求复盘执行细节
- 当前 agent 无法低成本自行验证，但细节强相关

---

## 12. 近期历史的推荐内容构成

对于当前 agent 的一次执行，Layer 3 推荐由以下内容组成：

### 12.1 当前 agent 自己的 recent replay
- 最近 1 次（必要时 2 次）关键 replay

### 12.2 其他 agent 的 shared artifacts
- 最近关键文件读取结果
- 最近关键文件修改结果
- 最近关键分析产物
- 最近关键目录变化事件

---

## 13. 典型场景分析

### 场景一：单智能体继续执行
流程：
1. agent 读取文件
2. agent 分析文件
3. 用户要求基于该文件和分析结果生成图片说明

设计：
- 直接保留该 agent 的 recent replay
- 不需要重新读取文件
- 因为是同一 agent 的连续执行

---

### 场景二：agent1 读文件分析，agent2 接着生成图片说明
流程：
1. agent1 读取文件
2. agent1 分析
3. agent2 基于文件和分析结果继续执行

设计：
- 不直接把 agent1 的原生 `tool(read_file)` message 给 agent2
- 而是把其转化为共享工件：
  - 文件观察结果
  - 分析结论
  - 关键片段
  - 是否建议重读

如果共享工件粒度足够，agent2 可以不再重复读取。

---

## 14. 共享工件的推荐结构

```ts
type SharedArtifact = {
  artifactId: string
  producedByRun: string
  producedByAgent: string

  kind:
    | "file_read"
    | "file_write"
    | "analysis"
    | "generated_content"
    | "observation"
    | "directory_change"

  subject: string

  version?: {
    mtime?: string
    size?: number
    hash?: string
  }

  summary: string
  keyFacts?: string[]
  excerpts?: string[]
  sideEffects?: string[]

  reusableByOtherAgents: boolean
  confidence?: "high" | "medium" | "low"
  needsRevalidation?: boolean
}