# ArtifactTrace

> 一个面向文件中心任务、基于原生 trace 的多智能体 LLM 框架。
> A file-centric, trace-native multi-agent LLM framework.

ArtifactTrace 不是一个把任务历史简单拼成聊天记录的 agent 框架。
它面向的是**文件、目录和中间工件驱动**的复杂任务：例如文档整理、代码修改、目录重构、产物生成，以及多个 agent 跨多轮 run 的接力协作。

在这类任务中，真正重要的往往不是"谁说了什么"，而是：

- 哪些文件被读取了
- 哪些文件被修改了
- 最近产生了哪些分析结果和共享工件
- 当前工作区现在是什么状态
- 哪些历史观察在文件更新后已经失效

为此，ArtifactTrace 采用两条核心设计原则：

- **File-Centric**：上下文围绕文件、目录和共享工件组织，而不是围绕聊天消息组织；
- **Trace-Native**：上下文直接建立在 run 的原生执行 trace 上，包括文件读写、工具调用和中间结果。

基于这两点，ArtifactTrace 提出了一种 **Five-Layer Context Architecture**，将当前 agent 的输入分为：

1. **身份规则**：当前 agent 是谁、职责是什么、如何协作
2. **历史摘要**：更早期 run 沉淀下来的长期事实
3. **近期历史**：最近可复用的文件观察、修改结果和分析工件
4. **当前环境**：当前工作区、目录结构、关键文件和运行时状态
5. **用户问题**：当前轮的直接任务请求

此外，ArtifactTrace 采用的是一种 **Stable Agents + Dynamic Skills** 的组织方式：

- agent 是按工具能力划分、长期稳定存在的"施工队"；
- skill 则围绕具体 task 动态检索、生成和注入。

这使系统既保留了稳定的协作边界，又能适应不同任务的特殊需求。

## Why this project?

许多现有 agent 框架更适合"场景驱动的会话任务"，而 ArtifactTrace 关注的是**文件中心、可追踪、可复用、可续接**的工作流。
它特别适合：

- 文档阅读、改写与整理
- 代码 / 配置文件修改
- 目录结构清理和产物生成
- 多 agent 接力的文件协作流程
- 需要跨 run / 跨 agent 复用文件分析结果的任务

## 快速启动

下载zip包解压，可得到工作目录。

### 环境要求
- macOS(x86/arm) / Linux(x86) / Windows(x86)

### 工作目录结构

```
artifacttrace/
├── .at/                    # 配置目录
│   └── settings.json       # 主配置文件
├── agents/                 # Agent 目录（工作区根目录下）
│   ├── 阿工/                # 文件操作 agent
│   ├── 阿排/                # 协调者 agent
│   ├── 阿器/                # 浏览器操作 agent
│   └── 阿技/                # 技能查找 agent
├── tasks/                  # Task 目录（工作区根目录下）
├── skills/                 # 技能目录（工作区根目录下）
├── templates/              # 模板文件（工作区根目录下）
│   ├── settings.json.template
│   ├── .env.example
│   └── at-template/        # 初始化模板
│       ├── AGENTS.md
│       └── TOOLS.md
├── frontend/               # React 前端
├── docs/                   # 文档
├── start.sh,start.bat   #启动脚本 
└── at,at.exe       # 编译后的二进制文件
```

### 启动程序
```bash
bash start.sh
``` 
或`双击`start.bat
启动成功后会看到：

```
Settings path: .at/settings.json
Loaded settings from: .at/settings.json
Host: 127.0.0.1
Port: 8816
Workspace: .at/../
Starting ArtifactTrace WebSocket API server at 127.0.0.1:8816/ws
```

### 浏览器操作依赖

如需使用浏览器操作功能（Playwright MCP），请参阅 [README.dependencies.md](README.dependencies.md)。

### 访问界面

| 地址 | 说明 |
|------|------|
| http://127.0.0.1:8080 | 默认界面 |
| http://127.0.0.1:8080/health | 健康检查 |
首次打开，需按指引填入API的URL和API Key，并选择合适的模型。
后续可通过直接修改`.at/settings.json`来修改模型配置。

## Changelog

### v0.8.7 (2026-07)

**外部智能体流式输出优化**
- 新增 `StreamOutputParser`：Rust 端实时解析 codex JSONL / claude 文本输出，转为统一的可读片段（`message` / `action` / `result` / `thinking` / `error`），前端不再看到原始 JSON
- runner.sh（codex / claude）改用 `tee` 让 stdout 流向 PTY，实现真正的流式进度展示
- 前端外部智能体输出改为分段样式化渲染：命令用等宽块、结果用代码块、思考用灰色斜体，不再堆成一长串
- PTY 超时自动延长：外部智能体持续有输出时，超时自动延长（每次 +60s，最多 10 次），避免长任务被误杀

**外部智能体会话事件**
- 新增 `session_initialized` / `session_destroyed` 事件：外部智能体加入 / 离开群聊时显示系统通知
- init 操作现在也会写入 `trace.jsonl`，保持 run 目录结构一致
- TraceWatcher 支持转发会话事件

**消息修复**
- 修复与外部智能体对话时 `...` 占位符永久残留的问题

**预览修复**
- 修复 PPT 预览在开发模式（React Strict Mode）下页数翻倍的问题

---

### v0.8.6 (2026-07)

**群聊与消息**
- 群聊默认智能体改为 per-task，自动取上一条消息的首个 @
- 修复 MessageList 消息排序与流式终态一致性问题

**文件树增强**
- 新增从剪贴板粘贴文件到文件树（右键菜单）
- 右键菜单新增「在文件夹中打开」(Reveal in Finder / Explorer)
- 三区域折叠交互一致性优化、ContextMenu 智能定位、搜索框样式优化

**其他**
- external agent runner.sh 统一用 `${VAR}` 规避 macOS bash 3.2 的 UTF-8 bug
- 新增本地构建脚本，简化模板配置

---

### v0.8.5 (2026-06)

**bundled Node.js & Playwright**
- 打包 Node.js 与 Playwright 运行时，CLI 部署无需本地安装 Node 环境
- Web agent 不再因 `playwright-cli` 缺失而静默失败

**TaskChannel 滚动优化**
- 任务通道滚动行为与性能优化

**OAuth 修复**
- OAuth redirect URI 改用 `localhost`（替代 `127.0.0.1`）
- OAuth redirect 端口调整为 8868

---

### v0.8.0 (2026-05-26)

**MCP 协议修复**
- 修复 MCP `roots/list` 请求无响应导致的工具调用超时
- 现在正确响应 `roots/list` 并返回实际 workspace 路径
- 解决 Playwright MCP 等需要 workspace roots 的 MCP server 首次调用卡死问题

**浏览器进程独立化**
- Chrome 浏览器子进程现在独立于主进程运行
- 主进程退出时浏览器保持运行（使用 shell double-fork 技术）
- 新增 `start-chrome-debug.sh` 脚本用于手动启动调试浏览器

**Shell 工具 PATH 修复**
- Shell 工具现在使用与 MCP stdio transport 相同的 PATH 加载算法
- GUI 模式下正确找到 `npx`、`node` 等命令（解决 bundled Node.js 路径问题）
- 支持从 shell profile (`~/.zshrc`, `~/.bash_profile`) 加载环境变量

**Chrome 调试端口调整**
- 默认调试端口从 9223 改为 9222（与 Chrome 默认一致）
- 前端 chromeStore 和后端 chrome.rs 统一端口设置

**界面微调**
- 输入框最小高度从 22px 增加到 44px，改善输入体验

---

### v0.7.0 (2026-05-22)

**文件树拖拽移动**
- 新增拖拽移动功能，支持文件/文件夹拖拽到目标目录
- 拖拽时源节点半透明，目标文件夹蓝色虚线边框高亮
- 支持拖拽到根目录、嵌套文件夹
- 防止非法操作（拖到自己子树、同名冲突等）
- 移除右键菜单中的"移动"选项（使用拖拽替代）

**智能体模型选择器**
- 每个智能体可独立选择默认模型
- AgentListItem 和 ExternalAgentMenu 新增模型选择下拉按钮
- 修复下拉菜单同时打开多个的 bug（全局协调机制）
- 后端优先使用智能体的 default_model，空字符串时回退到全局设置

**代码重构**
- 大文件拆分以符合项目规范（单文件 <800 行）：
  - external_runner_driver.rs (1319行) → 5 个文件
  - prompt_build.rs (1018行) → 3 个文件
  - external_agents.rs (918行) → 5 个文件
  - callagent_handler.rs (901行) → 5 个文件

**后端优化**
- 新增 HTTP 文件移动 API：POST /api/files/{task_id}/move
- 优化日志输出，减少冗余 DEBUG 日志（16184 条降至合理数量）
- ping 消息改为 DEBUG 级别

---

### v0.6.0 (2026-05-09)

**文件预览支持**
- 新增图片预览功能（png、jpg、jpeg、gif、bmp、ico、svg、webp）
- 新增 PDF 文档预览功能
- 新增表格预览功能（xls、xlsx、csv），使用 SheetJS 解析，支持多 Sheet 展示
- 扩展 FileType 分类系统，新增 image、document、spreadsheet 类型

**外部 Agent 支持优化**
- AgentStatusBar 正确处理 runs.start 返回消息，实时显示外部 Agent 运行状态
- 新增 external_agent_queue_updated 事件订阅，支持队列状态更新
- 支持外部 Agent 的 runs.cancel_queued 操作

**编辑器改进**
- Monaco 编辑器使用等宽字体（Menlo、Monaco、Consolas 等），改善代码对齐
- 修复 localStorage 缓存的 fileType 在页面刷新后不重新检测的问题

**文件树交互优化**
- 新增 isViewableFile 函数，支持可预览文件（图片/PDF/表格）的点击打开
- HTTP API 为预览文件类型添加正确的 Content-Type 响应头

---

### v0.3.0 (2026-04-08)

**流式进度优化**
- 新增 `tool_call_chunk` 事件类型，实时显示工具调用构造进度
- 前端显示 "🔧 正在构造 tool_name..." 进度提示
- 修复 LLM 流式响应时显示空消息气泡的问题

**Tool Call ID 优化**
- 使用 UUID 作为 `tool_call_id`，避免重复 ID 导致的进度消息重复

**LLM 流式修复**
- 修复 OpenAI 流式调用超时错误（移除 total timeout，保留 connect_timeout）
- 增强大文件场景下的上下文管理，避免溢出问题

**前端改进**
- Task 列表页改进浏览体验
- 编辑器多标签页优化
- 文件树交互改进

---

### v0.2.0 (2026-04-07)

**架构优化**
- 实现 Five-Layer Context Architecture，将 prompt 分层构建：
  - Layer 1: 身份规则 (AGENTS.md + TOOLS.md)
  - Layer 2: 历史摘要 (History Summary)
  - Layer 3: 近期历史 (Recent History)
  - Layer 4: 当前环境 (Working Directory + UI Context)
  - Layer 5: 用户问题 (User Message)
- Active File 注入格式改为 JSON fenced code block，避免嵌套内容问题

**Trace 优化**
- 修复 `tool_call_completed` trace 记录不完整的问题
- 现在正确记录 `input_files`（读取的文件）、`output_files`（写入的文件）、`modified_files`（修改的文件）
- 支持正确的 `ref_type`: `read`, `write`, `modify`

**跨平台支持**
- 添加 Windows 编译支持 (`x86_64-pc-windows-gnu`)
- Shell 工具适配跨平台：Unix 用 `sh -c`，Windows 用 `cmd /C`
- 修复 `process_group` 等 Unix 特有 API 的跨平台兼容性

**前端改进**
- 文件树添加 VSCode 风格的垂直缩进线
- 文件图标与目录箭头对齐
- 修复嵌套文件夹显示问题

**集成能力**
- 初步支持 Chrome 浏览器 skill（远程调试协议）
- stdio 模式的 MCP client，支持工具动态注册

---

### v0.1.0 (2026-03)

**初始版本**
- 基础 Agent / Task / Run / Step 执行模型
- WebSocket API 支持
- 基本的 trace 记录
- 前端 React 应用
