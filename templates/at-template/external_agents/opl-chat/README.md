# OPL Chat Runner

基于 playwright-cli 的 OPL 科创数据空间对话智能体。

## 功能

- **init**: 创建新对话，返回 session_id
- **send**: 向已有对话发送消息
- **takeover**: 用户接管交互模式

## 前置条件

1. 安装 playwright-cli：
   ```bash
   npm install -g @playwright/cli@latest
   ```

2. 启动 Chrome with CDP：
   ```bash
   # macOS
   /Applications/Google\ Chrome.app/Contents/MacOS/Google\ Chrome --remote-debugging-port=9222

   # 或使用已有 Chrome 实例
   ```

3. 登录 OPL 网站：https://lds.opl.chat/

## 环境变量

| 变量 | 必需 | 默认值 | 说明 |
|------|------|--------|------|
| CDP_ENDPOINT | 是 | http://localhost:9222 | Chrome DevTools Protocol 端点 |
| DEFAULT_MODEL | 否 | "" | 默认模型名称（如 deepseek-v4-pro），如不设置则需手动选择模型 |

## 使用方式

```bash
# 设置环境变量
source env.sh

# 初始化对话
runner.sh init

# 发送消息
runner.sh send

# 用户接管
runner.sh takeover
```

## 页面结构

- **输入框**: `#chat-input` (tiptap/ProseMirror 富文本编辑器)
- **发送**: fill 后 dispatch Enter keydown event
- **对话 URL**: `/c/{conversation_id}`
- **回复区域**: `log listitem` 中的最后一个 AI 回复

## Trace 格式

使用 model_call 风格：
- `model_call_started`: 包含 user_input
- `model_call_completed`: 包含回复 text
- `model_call_failed`: 超时或错误