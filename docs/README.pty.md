# xterm.js + WebSocket + PTY 交互原理

## 概述

本文档解释 Web Terminal（xterm.js）如何通过 WebSocket 与后端 PTY（伪终端）交互。

---

## 核心概念

### 什么是 PTY？

PTY (Pseudo Terminal) 是一种虚拟终端设备，分为两部分：

- **Master（主端）**：由控制进程（如 ShellTool）持有，用于读写终端数据
- **Slave（从端）**：由被控进程（如 shell）持有，作为其 stdin/stdout/stderr

PTY 让程序以为自己连接到真实终端，从而支持：
- 光标控制（ANSI codes）
- 颜色显示
- 行编辑、历史记录
- 交互式 TUI 应用

### 什么是 ANSI Escape Codes？

ANSI escape codes 是终端控制命令，以 `\x1b[` 开头（ESC [），用于：
- 移动光标：`\x1b[10;20H`（移到第10行第20列）
- 设置颜色：`\x1b[32m`（绿色文本）
- 清屏：`\x1b[2J`
- 控制显示模式：`\x1b[?2026h`（光标显示）

Shell 和 TUI 程序（如 Claude CLI）通过 ANSI codes 控制终端显示。

### xterm.js 的作用

xterm.js 是一个 Web Terminal 库，核心功能：
1. **渲染 ANSI codes**：解析 ANSI 并渲染到 DOM/Canvas
2. **捕获用户输入**：键盘事件 → 原始字符（包括控制键）
3. **维护虚拟终端状态**：光标位置、颜色、滚动缓冲区

---

## WebSocket 消息协议

### 标准协议设计

```
客户端 ←────────────────────────────────→ 服务端
        │                                 │
        │  {type: "pty_input",            │
        │   data: "Base64(stdin bytes)"}  │
        │                                 │
        │                                 │ {type: "pty_output",
        │                                 │  data: "Base64(ANSI bytes)",
        │                                 │  encoding: "base64"}
        │                                 │
        │                                 │ {type: "pty_history",
        │                                 │  data: "Base64(initial buffer)",
        │                                 │  encoding: "base64"}
        │                                 │
        │                                 │ {type: "pty_closed",
        │                                 │  exit_code: 0}
        │                                 │
```

---

## 用户输入 → PTY stdin

### 输入数据是什么？

用户在 xterm.js 中按键时，`terminal.onData(callback)` 接收的是**原始字符**：

| 用户操作 | onData 收到的数据 |
|----------|-------------------|
| 输入 'a' | `"a"` |
| 输入回车 | `"\r"` (CR) |
| 输入 Ctrl+C | `"\x03"` |
| 输入 Ctrl+D | `"\x04"` |
| 按↑箭头 | `"\x1b[A"` (ANSI 键盘码) |
| 按↓箭头 | `"\x1b[B"` |
| 按→箭头 | `"\x1b[C"` |
| 按←箭头 | `"\x1b[D"` |
| 按 Home | `"\x1b[H"` 或 `"\x1bOH"` |
| 按 End | `"\x1b[F"` 或 `"\x1bOF"` |

**注意**：xterm.js **不渲染**这些输入字符。渲染由 **PTY（shell）** 决定：
- Shell 收到 'a' → 输出 ANSI codes 显示 'a'
- Shell 收到回车 → 输出 ANSI codes 换行

### 为什么用 Base64？

WebSocket 消息是 JSON，需要传输二进制数据（如 `\x03`、`\x1b[A`）：
- Base64 编码确保所有字节都能传输
- 前端：`btoa("\x03") → "Aw=="`
- 后端：`base64_decode("Aw==") → [0x03]`

### xterm.js → WebSocket 流程

```javascript
// 用户输入
terminal.onData((data) => {
  // data 是原始字符，如 "a" 或 "\x03" 或 "\x1b[A"

  // Base64 编码
  const bytes = new TextEncoder().encode(data);
  const base64 = btoa(String.fromCharCode(...bytes));

  // 发送到 WebSocket
  ws.send(JSON.stringify({
    type: "pty_input",
    data: base64
  }));
});
```

---

## PTY stdout → WebSocket → xterm.js

### 输出数据是什么？

PTY stdout 输出的是 **ANSI escape codes**：

```
Shell 执行: echo "Hello"

PTY stdout 输出:
"Hello\r\n"

Shell 执行: ls --color

PTY stdout 输出:
"\x1b[0m\x1b[34mfile.txt\x1b[0m\r\n"
             ↑蓝色   ↑恢复默认
```

TUI 程序（如 Claude CLI）输出复杂的 ANSI：

```
\x1b[?2026h          开启光标显示模式
\x1b[4C              光标右移4列
\x1b[3A              光标上移3行
\x1b[7m              反色高亮
                     显示空格
\x1b[27m             关闭反色
\r\r\n\r\n\r\n       换行
\x1b[4C\x1b[3A       再次移动光标
\x1b[?2026l          关闭光标显示模式
```

**核心原理**：
- **服务端 PTY 决定渲染内容**（光标、颜色、布局）
- **前端 xterm.js 只是渲染器**（解析 ANSI，显示到屏幕）
- xterm.js **不处理业务逻辑**，只维护虚拟终端状态

### WebSocket → xterm.js 流程

```javascript
// 接收 WebSocket 消息
ws.onmessage = (event) => {
  const msg = JSON.parse(event.data);

  if (msg.encoding === "base64") {
    // Base64 解码
    const bytes = Uint8Array.from(atob(msg.data), c => c.charCodeAt(0));
    const ansi = new TextDecoder().decode(bytes);

    // 写入 xterm.js
    terminal.write(ansi);  // ← 渲染 ANSI codes
  }
};
```

### terminal.write() 如何工作？

`terminal.write(ansiString)` 内部流程：

```
ansiString = "Hello\x1b[32mWorld\x1b[0m\r\n"

1. 解析 ANSI:
   - "Hello" → 写入缓冲区（当前位置）
   - "\x1b[32m" → 设置当前颜色=绿色
   - "World" → 写入缓冲区（当前位置，绿色）
   - "\x1b[0m" → 恢复默认颜色
   - "\r\n" → 光标移到下一行开头

2. 更新虚拟终端状态:
   - 维护一个二维字符数组（rows × cols）
   - 每个字符有属性：字符、颜色、样式
   - 光标位置（x, y）

3. 渲染到 DOM/Canvas:
   - 根据虚拟终端状态绘制
   - 滚动缓冲区（scrollback）
```

---

## 为什么 xterm.js 不渲染用户输入？

关键理解：**xterm.js 不 echo 用户输入**，echo 由 **PTY shell** 完成。

### 传统终端流程

```
用户输入 'a'
    ↓
终端驱动发送 'a' 到 shell stdin
    ↓
Shell 处理：
    - 行编辑模式：等待用户输入更多
    - Echo 模式：输出 'a' 到 stdout
    ↓
终端驱动收到 'a'（从 shell stdout）
    ↓
终端显示 'a'
```

### xterm.js + WebSocket + PTY 流程

```
用户输入 'a'
    ↓
xterm.js onData("a")
    ↓
WebSocket 发送 pty_input: "a"
    ↓
后端写入 PTY master
    ↓
Shell (PTY slave) 收到 'a'（从 stdin）
    ↓
Shell echo 模式：输出 ANSI codes 显示 'a'
    - 可能是 "\x1b[?2026h" + 光标移动 + 'a' + "\x1b[?2026l"
    ↓
PTY master 读取 ANSI codes
    ↓
WebSocket 发送 pty_output: ANSI codes
    ↓
xterm.js write(ANSI codes)
    ↓
渲染 'a' 到屏幕
```

### 证据：为什么按↑箭头不显示 `[A`？

用户按↑箭头：
1. xterm.js onData 收到 `"\x1b[A"`（ANSI 键盘码）
2. WebSocket 发送 pty_input: `"\x1b[A"`
3. Shell 收到 `\x1b[A`
4. Shell **不 echo**（而是执行：显示上一条命令）
5. Shell 输出 ANSI codes（显示上一条命令内容）
6. WebSocket 发送 pty_output
7. xterm.js write → 渲染上一条命令

如果 shell 不处理（如非交互模式），↑箭头没有任何反应。

---

## 初始化流程：pty_history

WebSocket 连接建立时：

### 为什么需要 pty_history？

场景：
- Terminal Tab 打开时，Shell 可能已经有输出
- 用户切换 Tab 离开再回来
- WebSocket 重连

需要**恢复历史输出**。

### 实现方式

服务端维护一个 `output_buffer`（滚动缓冲区）：
- 存储所有 PTY 输出（ANSI codes）
- 达到上限时截断（保留前 N + 后 N）

WebSocket 连接建立：
```javascript
ws.onopen → 服务端发送 pty_history（output_buffer 内容）

ws.onmessage →
  if msg.type === "pty_history":
    terminal.write(decoded)  // 写入历史 ANSI codes
    last_sent_len = decoded.length  // 记录已发送长度
```

后续增量：
```javascript
ws.onmessage →
  if msg.type === "pty_output":
    terminal.write(decoded)  // 写入新 ANSI codes
    last_sent_len += decoded.length
```

---

## 终端大小：pty_resize

### 为什么需要 resize？

PTY 需要知道终端大小（cols × rows）：
- Shell 用它控制换行位置
- TUI 程序用它布局界面

### 实现方式

```javascript
// xterm.js 初始化后
const fitAddon = new FitAddon();
terminal.loadAddon(fitAddon);
fitAddon.fit();  // 计算当前 cols/rows

// 发送 resize
ws.send(JSON.stringify({
  type: "pty_resize",
  cols: terminal.cols,
  rows: terminal.rows
}));

// 窗口大小变化时
window.addEventListener("resize", () => {
  fitAddon.fit();
  ws.send({ type: "pty_resize", cols: terminal.cols, rows: terminal.rows });
});
```

后端：
```rust
// 收到 resize
master.resize(PtySize { rows, cols, ... });
```

---

## 进程结束：pty_closed

PTY 进程退出时：

```json
{
  "type": "pty_closed",
  "exit_code": 0,
  "status": "completed"
}
```

前端处理：
```javascript
if msg.type === "pty_closed":
  terminal.writeln(`[Process exited with code ${msg.exit_code}]`);
  updateStatus("completed");
```

---

## 数据流向图

```
┌──────────────────────────────────────────────────────────────────┐
│                        用户键盘                                   │
│                                                                   │
│  输入 'a' → terminal.onData("a")                                 │
│  按↑ → terminal.onData("\x1b[A")                                │
│  Ctrl+C → terminal.onData("\x03")                               │
└──────────────────────────────────────────────────────────────────┘
                            │
                            ↓ Base64 编码 + WebSocket
┌──────────────────────────────────────────────────────────────────┐
│                        WebSocket                                  │
│                                                                   │
│  发送: {type: "pty_input", data: "YQ=="}                         │
│  接收: {type: "pty_output", data: "...", encoding: "base64"}    │
└──────────────────────────────────────────────────────────────────┘
                            │
                            ↓ Base64 解码 + PTY master.write()
┌──────────────────────────────────────────────────────────────────┐
│                        PTY                                        │
│                                                                   │
│  Master (read/write) ←────────────────────→ Slave (stdin/stdout)│
│        │                                          │              │
│        │  write(stdin bytes)                      │              │
│        │  ←───────────────────────────────────────┤              │
│        │                                          │              │
│        │  read(stdout ANSI)                       │              │
│        │  ───────────────────────────────────────→│              │
│        │                                          │              │
│                                                   Shell         │
│                                                   (处理输入，     │
│                                                    生成 ANSI)    │
└──────────────────────────────────────────────────────────────────┘
                            │
                            ↓ ANSI codes + Base64 编码 + WebSocket
┌──────────────────────────────────────────────────────────────────┐
│                        xterm.js                                   │
│                                                                   │
│  terminal.write(ansi_string)                                     │
│    → 解析 ANSI escape codes                                      │
│    → 更新虚拟终端状态（光标、颜色、字符）                           │
│    → 渲染到 DOM/Canvas                                            │
│                                                                   │
│  terminal.scrollToBottom()                                       │
│    → 滚动到最新输出                                               │
└──────────────────────────────────────────────────────────────────┘
                            │
                            ↓
┌──────────────────────────────────────────────────────────────────┐
│                        用户看到的屏幕                              │
│                                                                   │
│  $ claude                                                         │
│  > Hello! How can I help you?                                    │
│  █                                                                │
│                                                                   │
└──────────────────────────────────────────────────────────────────┘
```

---

## 关键理解总结

1. **xterm.js 是渲染器，不是业务逻辑**
   - 只负责显示 ANSI codes
   - 不处理命令、不决定显示内容

2. **PTY（Shell）决定一切**
   - 处理用户输入
   - 生成 ANSI codes（光标、颜色、布局）
   - Echo 用户输入（或不 echo）

3. **WebSocket 传输原始字节**
   - Base64 编码确保二进制数据可传输
   - pty_input = stdin bytes
   - pty_output = stdout ANSI bytes

4. **用户输入不直接显示**
   - xterm.js onData → WebSocket → PTY stdin
   - Shell echo → PTY stdout → WebSocket → xterm.js write
   - 显示内容由 Shell 决定

5. **ANSI codes 是终端控制语言**
   - `\x1b[...` 控制光标、颜色、样式
   - xterm.js 解析并执行这些命令
   - TUI 程序用 ANSI codes 绘制界面

---

## 常见问题

### Q: 为什么输入后看不到？

可能原因：
1. WebSocket 消息发送了，但 Shell 没有响应
2. Shell 响应了，但 ANSI codes 没有传回来
3. ANSI codes 传回来了，但 xterm.js write 调用有问题
4. 光标移动到屏幕外（scrollToBottom 调用）

### Q: 为什么光标位置不对？

ANSI codes 中光标移动命令（`\x1b[A`, `\x1b[4C`）可能把光标移到屏幕外：
- 需要调用 `terminal.scrollToBottom()` 确保光标可见
- 或者检查终端大小是否正确（pty_resize）

### Q: 为什么颜色不对？

- 检查 ANSI codes 是否完整传输
- xterm.js 默认支持 16 色，需要配置支持 256 色或 True Color：
  ```javascript
  new Terminal({ theme: { ... }, allowTransparency: true })
  ```

### Q: 为什么滚动不工作？

- 确保容器有正确的高度（`height: 100%`，`minHeight: 0`）
- 调用 `fitAddon.fit()` 让 xterm.js 计算正确的 cols/rows
- 检查 CSS overflow 设置

---

## 参考

- [xterm.js API Documentation](https://xtermjs.org/docs/api/)
- [ANSI Escape Code Wikipedia](https://en.wikipedia.org/wiki/ANSI_escape_code)
- [VT100 Terminal Control Codes](https://vt100.net/docs/vt100-ug/chapter3.html)
- [portable-pty](https://docs.rs/portable-pty/) - Rust PTY library