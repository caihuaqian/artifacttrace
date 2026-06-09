# OPL Web Token 获取

从 lds.opl.chat 获取 localStorage.token，用于知识库 API 认证。

## 使用场景

- 同步 artifact 到 OPL 知识库时需要 web_token
- opl.chat.auth.json 中没有 web_token 时自动获取

## 输入

- CDP 端点（默认 http://127.0.0.1:9222）

## 输出

- web_token 字符串

## 实现

使用 Playwright MCP 的 CDP 协议：

1. 新开标签页访问 https://lds.opl.chat/
2. 等待页面加载完成
3. 执行 JavaScript: `localStorage.getItem('token')`
4. 返回 token 值