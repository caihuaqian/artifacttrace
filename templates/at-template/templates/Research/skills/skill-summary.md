# 当前任务技能清单

## 已导入的技能

### 1. paper-graph（优先 / AI & CV 研究）
- **目录**: `./paper-graph`
- **主要用途**: 调用我们自己的 Paper-Searcher 知识图谱（agentic chat API，多轮筛选至 ≤10 篇）。覆盖计算机视觉、跨模态、AI 方法等实验室自建语料。
- **适合智能体**: @阿器（HTTP 请求）或 @阿嘴（直接解释多轮对话）
- **状态**: active
- **使用优先级**: 当任务涉及 AI / CV / 跨模态方法的检索时，**优先**于 `paper-lookup`。

### 2. paper-lookup（fallback / 公开学术库）
- **目录**: `./paper-lookup`
- **主要用途**: 搜索 10 个公开学术数据库（PubMed, PMC, arXiv, bioRxiv, medRxiv, OpenAlex, Crossref, Semantic Scholar, CORE, Unpaywall），用于论文查找、DOI 查询、摘要获取、开放访问 PDF 下载
- **适合智能体**: @阿器（执行搜索 API 调用）
- **状态**: active
- **使用优先级**: `paper-graph` 命中失败或明确需要公开库 / 非 AI 领域时才使用。

### 3. pdf (PDF Processing)
- **目录**: `./pdf`
- **主要用途**: PDF 文档处理，包括文本提取、表格提取、元数据读取、OCR、合并拆分等。用于精读论文阶段的 PDF 内容提取
- **适合智能体**: @阿工（执行 PDF 处理脚本）
- **状态**: active

---

**最后更新**: 2026-04-20
