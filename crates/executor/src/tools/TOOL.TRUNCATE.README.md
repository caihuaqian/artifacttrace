# Tool Output Truncation Strategy

本文档描述 ArtifactTrace 工具输出截断（truncate）策略，旨在控制 LLM 上下文窗口大小，避免过大的输出消耗过多 token。

## 设计原则

1. **保护上下文窗口**: 过大的工具输出会消耗大量 token，影响 LLM 推理能力
2. **保留关键信息**: 截断时保留前面的关键内容，并注明总大小
3. **首尾保留策略**: 对于 shell 输出，保留首尾各 32KB，确保开头和结尾的关键信息不丢失
4. **可配置性**: 大小限制通过常量定义，便于统一调整

## 工具截断策略总览

| 工具 | 截断项 | 限制大小 | 截断策略 | 说明 |
|------|--------|----------|----------|------|
| `read_file` | 文件大小 | 1 MB | 拒绝读取 | 超过限制报错，提示使用 offset/limit |
| `write_file` | 内容大小 | 5 MB | 拒绝写入 | 超过限制报错，提示分块写入 |
| `shell` | stdout, stderr | 64 KB each | 首尾保留 | 各独立限制，保留首尾各 32KB |
| `http` | response body | 100 KB | 仅保留开头 | 超过限制截断开头 |
| `glob` | results | 100 条 | 数量限制 | 返回 truncated 标志 |
| `search_file` | matches | 50 条 | 数量限制 | 返回 truncated 标志 |
| `list_dir` | entries | 500 条 | 数量限制 | 返回 truncated 标志 |
| `apply_patch` | error message | 50 chars | 仅保留开头 | 错误信息中搜索字符串 |

## 详细说明

### 1. Read File 工具 (`read_file.rs`)

```rust
const MAX_READ_SIZE: u64 = 1024 * 1024; // 1 MB
```

**截断策略**: 不自动截断，直接拒绝

**行为**:
- 文件 ≤ 1MB：返回完整内容
- 文件 > 1MB：报错拒绝，提示使用 offset/limit 参数分块读取

**错误信息示例**:
```
File too large (1500000 bytes, max 1048576 bytes). Use offset and limit parameters to read in chunks.
```

**分块读取参数**:
```json
{
  "path": "large_file.txt",
  "offset": 1,      // 起始行号（1-indexed）
  "limit": 100      // 读取行数
}
```

### 2. Write File 工具 (`write_file.rs`)

```rust
const MAX_WRITE_SIZE: usize = 5 * 1024 * 1024; // 5 MB
```

**截断策略**: 不截断，直接拒绝

**行为**:
- 内容 ≤ 5MB：正常写入
- 内容 > 5MB：报错拒绝，提示分块写入

### 3. Shell 工具 (`shell.rs`)

```rust
const MAX_OUTPUT_SIZE: usize = 64 * 1024; // 64 KB
```

**截断策略**: 首尾保留（Head + Tail）

**截断逻辑**:
- `stdout` 和 `stderr` 分别独立截断
- 超过 64KB 时，保留前 32KB + 后 32KB
- 中间显示截断字节数

**示例输出**:
```
[前 32KB 内容]

... [truncated 65536 bytes] ...

[后 32KB 内容]
```

### 4. HTTP 工具 (`http.rs`)

```rust
let max_response_size = 100 * 1024; // 100 KB
```

**截断策略**: 仅保留开头

**截断逻辑**:
- 仅截断 response body
- 超过 100KB 时，保留前 100KB

### 5. Glob 工具 (`glob.rs`)

```rust
let max_results = 100;
```

**截断逻辑**:
- 结果数量限制为 100 条
- 返回 `truncated: true` 标志表示结果被截断

**示例输出**:
```json
{
  "files": ["file1", "file2", ...],
  "total": 100,
  "truncated": true
}
```

### 6. Search File 工具 (`search_file.rs`)

```rust
let max_results = 50;
```

**截断逻辑**:
- 匹配结果数量限制为 50 条
- 返回 `truncated: true` 标志

### 7. List Dir 工具 (`list_dir.rs`)

```rust
const MAX_ENTRIES: usize = 500;
```

**截断策略**: 数量限制

**截断逻辑**:
- 目录条目数量限制为 500 条
- 返回 `truncated: true` 标志表示结果被截断

**示例输出**:
```json
{
  "entries": [...],
  "total": 500,
  "truncated": true
}
```

### 8. Apply Patch 工具 (`apply_patch.rs`)

```rust
fn truncate_for_error(s: &str, max_len: usize) -> String {
    if s.len() <= max_len {
        s.to_string()
    } else {
        format!("{}...", &s[..max_len])
    }
}
```

**用途**: 仅用于错误信息中的搜索字符串显示

### 9. Tool Output 统一截断 (`loop.rs`)

```rust
pub max_content_trunc: usize = 100_000; // 100 KB
```

**截断逻辑**:
- 所有工具的输出结果在发送给 LLM 前统一检查
- 按**字符数**截断（非字节数）
- 添加 `... (truncated, {total} chars total)` 提示

### 10. Active File Content (`prompt.rs`)

```rust
if content.len() > 50000 { // 50 KB
    // 截断处理
}
```

**用途**: 活跃文件内容预览注入到系统提示词

## 配置常量汇总

```rust
// 文件操作
const MAX_READ_SIZE: u64 = 1024 * 1024;          // 1 MB (read_file)
const MAX_WRITE_SIZE: usize = 5 * 1024 * 1024;   // 5 MB (write_file)

// Shell 输出
const MAX_OUTPUT_SIZE: usize = 64 * 1024;        // 64 KB (shell, each for stdout/stderr)

// HTTP 响应
const HTTP_MAX_RESPONSE: usize = 100 * 1024;     // 100 KB

// 数量限制
const GLOB_MAX_RESULTS: usize = 100;             // 100 条
const SEARCH_MAX_RESULTS: usize = 50;            // 50 条
const MAX_ENTRIES: usize = 500;                  // 500 条 (list_dir)

// 统一截断
const MAX_CONTENT_TRUNC: usize = 100_000;        // 100 KB (字符)

// 错误信息
const ERROR_TRUNCATE_LEN: usize = 50;            // 50 字符

// 活跃文件预览
const PROMPT_MAX_FILE_CONTENT: usize = 50 * 1024; // 50 KB
```

## 截断策略对比（与 IronClaw）

| 工具 | ArtifactTrace | IronClaw | 说明 |
|------|---------------|----------|------|
| read_file | 1MB 拒绝 | 1MB 拒绝 | 相同 |
| write_file | 5MB 拒绝 | 5MB 拒绝 | 相同 |
| shell | 64KB 首尾保留 | 64KB 首尾保留 | 相同 |
| list_dir | 500 条截断 | 500 条截断 | 相同 |

## 未来改进

1. **动态截断**: 根据 LLM 上下文窗口大小动态调整截断阈值
2. **智能截断**: 根据内容类型（代码、日志、JSON）采用不同的截断策略
3. **分页支持**: 为 `list_dir`、`glob` 等工具添加分页参数
4. **配置化**: 允许通过配置文件自定义截断阈值

## 相关文件

- `crates/executor/src/runner/tools/shell.rs`
- `crates/executor/src/runner/tools/http.rs`
- `crates/executor/src/runner/tools/glob.rs`
- `crates/executor/src/runner/tools/search_file.rs`
- `crates/executor/src/runner/tools/read_file.rs`
- `crates/executor/src/runner/tools/write_file.rs`
- `crates/executor/src/runner/tools/list_dir.rs`
- `crates/executor/src/runner/tools/apply_patch.rs`
- `crates/executor/src/runner/loop.rs`
- `crates/executor/src/runner/prompt.rs`