# Playwright.md - 浏览器自动化工具

## 概述

Playwright MCP Server 提供浏览器自动化功能，允许 Agent 控制 Web 浏览器进行页面操作、截图、执行 JavaScript 等。

---

## MCP 配置

```json
{
  "mcp_servers": {
    "playwright": {
      "transport": "stdio",
      "command": "npx",
      "args": ["-y", "@anthropic-ai/mcp-server-playwright"],
      "env": {
        "BROWSER_HEADLESS": "true"
      }
    }
  }
}
```

---

## 提供的工具

### browser_navigate

导航到指定 URL。

**参数**：

```json
{
  "url": {
    "type": "string",
    "description": "目标 URL"
  }
}
```

**返回**：

```json
{
  "content": [
    { "type": "text", "text": "Navigated to https://example.com" }
  ]
}
```

---

### browser_click

点击页面元素。

**参数**：

```json
{
  "selector": {
    "type": "string",
    "description": "CSS selector"
  }
}
```

---

### browser_type

在元素中输入文本。

**参数**：

```json
{
  "selector": {
    "type": "string",
    "description": "CSS selector"
  },
  "text": {
    "type": "string",
    "description": "输入文本"
  }
}
```

---

### browser_screenshot

截取当前页面截图。

**参数**：

```json
{
  "name": {
    "type": "string",
    "description": "截图名称"
  }
}
```

**返回**：

截图保存到 Task 目录，返回路径。

---

### browser_eval

在页面中执行 JavaScript。

**参数**：

```json
{
  "script": {
    "type": "string",
    "description": "JavaScript 代码"
  }
}
```

**返回**：

```json
{
  "content": [
    { "type": "text", "text": "执行结果" }
  ]
}
```

---

### browser_scroll

滚动页面。

**参数**：

```json
{
  "direction": {
    "type": "string",
    "enum": ["up", "down"],
    "description": "滚动方向"
  },
  "amount": {
    "type": "integer",
    "description": "滚动距离"
  }
}
```

---

## 使用流程

### 1. 导航到页面

```
browser_navigate(url="https://example.com")
```

### 2. 等待页面加载

Agent 应等待页面加载完成后再操作。

### 3. 操作元素

```
browser_click(selector="#submit-button")
browser_type(selector="#input", text="查询内容")
```

### 4. 截图记录

```
browser_screenshot(name="result-page")
```

---

## 浏览器上下文管理

### Session 概念

Playwright MCP Server 维持一个浏览器 session：
- Cookies 持久化
- Storage 持久化
- 多页面支持

### Headless 模式

```json
{
  "env": {
    "BROWSER_HEADLESS": "true"  // 无界面模式
  }
}
```

设置为 `false` 可以看到浏览器操作过程（调试用）。

---

## 错误处理

### 元素不存在

```json
{
  "isError": true,
  "content": [
    { "type": "text", "text": "Element not found: #nonexistent" }
  ]
}
```

### 超时

如果操作超时（如页面加载），返回错误信息。

---

## 与内置 http_request 的区别

| 工具 | 适用场景 |
|------|----------|
| `http_request` | API 调用、数据抓取 |
| Playwright | 页面交互、表单填写、截图 |

Playwright 用于需要 JavaScript 执行或复杂交互的场景。

---

## 调试支持

### 截图调试

Agent 可通过截图检查页面状态：

```
browser_screenshot(name="debug-step-1")
```

截图保存到 `outputs/screenshots/` 目录。

### 控制台日志

通过 `browser_eval` 获取控制台日志：

```javascript
console.log(document.title);
```

---

## 注意事项

1. **Headless 模式**：生产环境建议使用 Headless，避免资源消耗
2. **截图大小**：截图可能较大，注意 token 限制
3. **并发限制**：一个 Agent 同时只能操作一个浏览器 session