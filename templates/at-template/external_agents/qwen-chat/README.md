# Qwen Chat Runner

基于 playwright-cli 的千问（阿里 AI 助手）对话智能体。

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
   /Applications/Google\ Chrome.app/Contents/MacOS/Google\ Chrome --remote-debugging-port=9223
   ```

3. 登录千问网站：https://www.qianwen.com/chat

## 环境变量

| 变量 | 必需 | 默认值 | 说明 |
|------|------|--------|------|
| CDP_ENDPOINT | 是 | http://localhost:9223 | Chrome DevTools Protocol 端点 |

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

千问使用 contenteditable 编辑器（而非 textarea），因此输入方式特殊：

- **输入框**: `[contenteditable="true"][role="textbox"]`
- **发送按钮**: `button[aria-label="发送消息"]`
- **对话 URL**: `/chat/{conversation_id}`
- **回复区域**: `.chat-round.last-message-item` → `[class*="answer"]` → `[class*="content"]`

## 关键实现细节

### 1. 输入方式（不能用 fill）

千问的输入框是 contenteditable 的 ProseMirror/Slate 编辑器，不能直接用 `fill` 修改 value。

**正确方式**：使用 `playwright keyboard.type`

```bash
# 先清空输入框
pw_cli eval "() => {
  const input = document.querySelector('[contenteditable=\"true\"][role=\"textbox\"]');
  input.focus();
  const range = document.createRange();
  range.selectNodeContents(input);
  window.getSelection().removeAllRanges();
  window.getSelection().addRange(range);
  document.execCommand('delete', false, null);
}"

# 用 keyboard.type 输入
pw_cli type "你的消息"
```

### 2. 回复完成检测（发送按钮状态）

千问回复完成后，发送按钮会变成 enabled（当输入框有内容时）。

**检测逻辑**：

```javascript
const sendBtn = document.querySelector('button[aria-label="发送消息"]');
return sendBtn.disabled ? 'false' : 'true';
```

流程：
1. 发送消息后，发送按钮 disabled
2. 回复生成中，发送按钮仍 disabled
3. 回复完成后，发送按钮变成 enabled（前提：输入框有内容）
4. 检测到 enabled 即可提取回复

### 3. 回复内容提取

```javascript
const chatRound = document.querySelector('.chat-round.last-message-item');
const answerWrapper = chatRound.querySelector('[class*="answer"]');
const contentEl = answerWrapper.querySelector('[class*="content"]');
return contentEl.innerText.trim();
```

### 4. 文件上传

千问的添加附件按钮：`button[aria-label="添加附件"]`

```bash
pw_cli click "button[aria-label=\"添加附件\"]"
sleep 0.5
pw_cli upload "/path/to/file"
```

## Trace 格式

使用 model_call 风格：
- `model_call_started`: 包含 user_input
- `model_call_completed`: 包含回复 text
- `model_call_failed`: 超时或错误