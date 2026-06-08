# 安装依赖

如需使用浏览器操作功能，需要额外安装以下依赖。

ArtifactTrace 支持两种浏览器操作方式：

1. **Playwright MCP** - 通过 MCP 协议连接 Chrome，用于内部 Agent 调用
2. **Playwright CLI** - 外部智能体（如 claude、chatgpt-wrapper）使用的浏览器自动化工具

## 环境要求

- Node.js 21+ （推荐使用 LTS 版本）
- Chrome/Chromium 浏览器

## 安装步骤

### 1. 安装 Node.js

```bash
# macOS
brew install node

# Linux
curl -fsSL https://deb.nodesource.com/setup_21.x | sudo -E bash && sudo apt-get install -y nodejs

# Windows
winget install OpenJS.NodeJS.LTS
```

### 2. 验证安装

```bash
node --version  # 应显示 v21.x 或更高
npx --version   # npx 随 Node.js 自动安装
```

### 3. 安装 Chrome 浏览器

```bash
# macOS
brew install --cask google-chrome

# Linux
sudo apt install chromium-browser  # 或下载 Google Chrome

# Windows
winget install Google.Chrome
```

### 4. 安装 Playwright 包

ArtifactTrace 需要两个独立的 Playwright 包：

```bash
# playwright 包（包含 CLI，用于外部智能体浏览器自动化）
npm install -g playwright

# @playwright/mcp 包（MCP 协议服务，用于阿器 Agent）
npx @playwright/mcp@latest --help
```

首次运行时 npm/npx 会自动下载对应包。

**包说明：**
- `playwright` - 浏览器自动化包，包含：
  - CLI 工具（`playwright chromium`、`playwright codegen` 等命令）
  - Python/JavaScript 浏览器自动化 API
- `@playwright/mcp` - MCP 协议封装，通过 Chrome DevTools Protocol 连接

**注意：** 外部智能体（如 `external_agents/claude_local_coder/`）需要 `playwright` CLI。如果不全局安装，也可直接用 `npx playwright chromium`。

## 使用方式

### 方式一：Playwright MCP（阿器）

启动 Chrome 远程调试模式：

```bash
# macOS
/Applications/Google\ Chrome.app/Contents/MacOS/Google\ Chrome --remote-debugging-port=9222

# Linux
google-chrome --remote-debugging-port=9222

# Windows
chrome.exe --remote-debugging-port=9222
```

运行 Playwright MCP 连接到 Chrome：

```bash
npx @playwright/mcp@latest --cdp-endpoint http://127.0.0.1:9222
```

### 方式二：Playwright CLI（外部智能体）

外部智能体会自动使用已安装的 `playwright` 包。无需手动启动，Agent 脚本内部会调用：

```python
from playwright.sync_api import sync_playwright
# 或
playwright chromium --start-url=https://example.com
```

## 便捷脚本

项目提供了自动化的安装脚本：

```bash
# macOS/Linux
./scripts/setup-playwright-mcp.sh

# Windows
scripts\setup-playwright-mcp.bat
```

这些脚本会：
1. 检查 Node.js 版本
2. 检查 Chrome 是否安装
3. 自动启动 Chrome 远程调试
4. 运行 Playwright MCP

## 外部智能体配置

如果使用外部智能体（claude、chatgpt-wrapper 等），确保：

1. `@playwright/cli` 已安装并下载浏览器：
   ```bash
   # 安装 playwright 包（包含 CLI）
   npm install -g playwright
   # 或使用 npx（无需全局安装）
   npx playwright install chromium
   ```
2. Chrome/Chromium 浏览器已安装
3. 外部智能体的 `runner.sh` 中正确配置了 PATH

**注意：** `playwright` 包包含 CLI 工具，安装后会提供 `playwright` 命令。外部智能体通过调用 `playwright chromium` 或 Python API 来启动浏览器自动化。

示例配置（`external_agents/claude_local_coder/runner.sh`）：

```bash
#!/bin/bash
# 确保 Node.js 和 playwright 在 PATH 中
export PATH="$HOME/.nvm/versions/node/v21.x/bin:$PATH"
# playwright 命令现在可用
npx playwright chromium --start-url=https://example.com
```