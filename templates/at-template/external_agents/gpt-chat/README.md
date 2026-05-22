# GPT Chat 外部智能体

基于 playwright-cli 操作 ChatGPT 网站的外部智能体模板。

## 使用方式

```bash
source $RUN_DIR/env.sh && runner.sh <command>
```

## 支持的命令

| 命令 | 说明 | 必需 |
|------|------|------|
| `init` | 初始化会话 | ✅ |
| `send` | 发送消息 | ✅ |
| `update-context` | 更新上下文 | 可选 |
| `takeover` | 用户接管 | ✅ |
| `status` | 查询状态 | 可选 |

## 环境变量

| 变量 | 说明 | 默认值 |
|------|------|--------|
| `CDP_ENDPOINT` | Chrome DevTools Protocol 地址 | `http://localhost:9223` |
| `SESSION_ID` | 会话 ID（init 后自动生成） | - |
| `TIMEOUT_SECS` | 超时时间 | 300 |

## 前置要求

1. **Chrome 浏览器**：需要以远程调试模式启动
   ```bash
   # macOS
   /Applications/Google\ Chrome.app/Contents/MacOS/Google\ Chrome --remote-debugging-port=9223
   
   # Linux
   google-chrome --remote-debugging-port=9223
   ```

2. **playwright-cli**：需要安装
   ```bash
   npm install -g playwright-cli
   playwright-cli install chromium
   ```

3. **ChatGPT 登录**：浏览器需要已登录 ChatGPT

## ChatGPT 选择器

| 元素 | 选择器 |
|------|--------|
| 输入框 | `#prompt-textarea` |
| 发送按钮 | `button[data-testid="send-button"]` |
| 停止按钮 | `button[data-testid="stop-button"]` |
| + 按钮（添加文件） | `button[data-testid="composer-plus-btn"]`（暂不使用） |
| 助手消息 | `[data-testid="assistant-message"]` |

## 文件注入方式

**文件内容直接嵌入提示词（inline 方式）**

由于 ChatGPT 文件上传功能不稳定，本智能体采用 inline 方式：
- 所有 `inject_mode != "none"` 的文件内容直接嵌入 `<injected_files>` 标签
- 文件超过 5000 字符时自动截断（前 2500 + 后 2500）
- 不使用 ChatGPT 的文件上传功能

## 回复完成检测

ChatGPT 的回复完成检测：
- **生成中**：`stop-button` 可见
- **完成**：`stop-button` 不可见

```javascript
const stopBtn = document.querySelector('button[data-testid="stop-button"]');
const isGenerating = stopBtn && stopBtn.isVisible();
```

## 最佳实践

详见 [README.best_practice.md](./README.best_practice.md)