# [ArtifactTrace]

> 一个面向文件中心任务、基于原生 trace 的多智能体 LLM 框架。  
> A file-centric, trace-native multi-agent LLM framework.

[ArtifactTrace] 不是一个把任务历史简单拼成聊天记录的 agent 框架。  
它面向的是**文件、目录和中间工件驱动**的复杂任务：例如文档整理、代码修改、目录重构、产物生成，以及多个 agent 跨多轮 run 的接力协作。

在这类任务中，真正重要的往往不是“谁说了什么”，而是：

- 哪些文件被读取了
- 哪些文件被修改了
- 最近产生了哪些分析结果和共享工件
- 当前工作区现在是什么状态
- 哪些历史观察在文件更新后已经失效

为此，[ArtifactTrace] 采用两条核心设计原则：

- **File-Centric**：上下文围绕文件、目录和共享工件组织，而不是围绕聊天消息组织；
- **Trace-Native**：上下文直接建立在 run 的原生执行 trace 上，包括文件读写、工具调用和中间结果。

基于这两点，[ArtifactTrace] 提出了一种 **Five-Layer Context Architecture**，将当前 agent 的输入分为：

1. **身份规则**：当前 agent 是谁、职责是什么、如何协作  
2. **历史摘要**：更早期 run 沉淀下来的长期事实  
3. **近期历史**：最近可复用的文件观察、修改结果和分析工件  
4. **当前环境**：当前工作区、目录结构、关键文件和运行时状态  
5. **用户问题**：当前轮的直接任务请求  

此外，[ArtifactTrace] 采用的是一种 **Stable Agents + Dynamic Skills** 的组织方式：

- agent 是按工具能力划分、长期稳定存在的“施工队”；
- skill 则围绕具体 task 动态检索、生成和注入。

这使系统既保留了稳定的协作边界，又能适应不同任务的特殊需求。

## Why this project?

许多现有 agent 框架更适合“场景驱动的会话任务”，而 [Project Name] 关注的是**文件中心、可追踪、可复用、可续接**的工作流。  
它特别适合：

- 文档阅读、改写与整理
- 代码 / 配置文件修改
- 目录结构清理和产物生成
- 多 agent 接力的文件协作流程
- 需要跨 run / 跨 agent 复用文件分析结果的任务

## Changelog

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
