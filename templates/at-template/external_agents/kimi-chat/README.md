# Kimi Chat Agent

基于 playwright-cli 的 Kimi AI 对话助手外部智能体。

## 前置条件

1. **playwright-cli 安装**
   ```bash
   npm install -g @playwright/cli@latest
   ```

2. **CDP endpoint 启动**
   - 启动 Chrome/Edge 浏览器并开启远程调试
   - Chrome 启动命令：
     ```bash
     # macOS
     /Applications/Google\ Chrome.app/Contents/MacOS/Google\ Chrome --remote-debugging-port=9222
     
     # 或使用现有浏览器实例
     ```

3. **Kimi 登录态**
   - 首次使用需要在浏览器中登录 Kimi
   - 登录后 CDP 会保持登录态

## 文件结构

```
kimi-chat/
├── agent.yaml           # Agent 配置
├── runner.sh            # 执行入口
├── env.sh.template      # 环境变量模板
└── README.md            # 本文件
```

## 使用方式

### 1. 准备环境变量

创建 `env.sh` 文件（从 template 复制）：

```bash
cp env.sh.template env.sh
```

编辑 `env.sh` 设置必要的环境变量。

### 2. 启动 CDP endpoint

确保 Chrome 浏览器已启动并开启 CDP：

```bash
# macOS
/Applications/Google\ Chrome.app/Contents/MacOS/Google\ Chrome --remote-debugging-port=9222
```

### 3. 执行 Agent

**初始化 session**
```bash
source env.sh && ./runner.sh init
```

**发送消息**
```bash
source env.sh && ./runner.sh send
```

**接管交互**
```bash
source env.sh && ./runner.sh takeover
```

## Trace 事件格式

runner.sh 输出的 trace.jsonl 使用 model_call 风格：

### model_call_started
```json
{
  "event_type": "model_call_started",
  "tail": {
    "inputs": [{"data_type": "user_input", "content": "..."}],
    "algorithm": {"algo_type": "external_call", "algo_id": "kimi_chat"}
  }
}
```

### model_call_completed
```json
{
  "event_type": "model_call_completed",
  "head": {
    "outputs": [{"data_type": "text", "content": "回复内容（包含思维链）"}],
    "status": "success",
    "duration_ms": 5000
  }
}
```

## Kimi 页面交互流程

### init
1. 打开 `https://www.kimi.com/?chat_enter_method=new_chat`
2. 输入初始消息并发送
3. 从 URL 提取 session_id（格式：`/chat/{session_id}`）
4. 等待 Kimi 回复完成
5. 返回 session_id

### send
1. 打开已有对话 `https://www.kimi.com/chat/{session_id}`
2. 输入用户消息并发送
3. 等待回复完成
4. 提取回复内容（包含思维链）

### takeover
1. 打开对话页面
2. 等待用户手动交互
3. 用户按 Ctrl+C 结束

## 回复提取

回复包含两个部分：

1. **思维链**：Kimi 的思考过程，包含分析、计划等
2. **回复文本**：实际的回复内容

两者都会被提取并合并输出。

## 注意事项

- 确保 CDP endpoint 端口未被占用
- Kimi 登录态需要首次手动登录
- 超时时间默认 300 秒，可在 env.sh 中调整
- 思维链提取依赖页面结构，可能需要随 Kimi 页面更新调整