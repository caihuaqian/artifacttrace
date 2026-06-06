#!/bin/bash
# 以调试模式运行 ArtifactTrace
#
# 用法:
#   ./start-debug.sh             # CLI 模式：运行 at serve（后端服务）
#
# 前置条件:
#   1. 创建 .env.local（从 .env.example 复制）
#   2. 设置 WORKSPACE_ROOT 或 SETTINGS_PATH

# Load environment if .env.local exists
if [ -f .env.local ]; then
    source .env.local
fi

# Project root directory
PROJECT_ROOT="$(cd "$(dirname "$0")" && pwd)"

# Default workspace
WORKSPACE="${WORKSPACE_ROOT:-/Users/huaqiancai/opcworkspace/atworkspace}"

# Settings path
SETTINGS="${SETTINGS_PATH:-$WORKSPACE/.at/settings.json}"

if [ ! -f "$SETTINGS" ]; then
    echo "Error: Settings not found at $SETTINGS"
    echo "Create .env.local with SETTINGS_PATH=<path>"
    exit 1
fi

echo "=== Debug Mode ==="
echo "Binary: $PROJECT_ROOT/target/release/at"
echo "Settings: $SETTINGS"
echo "Log: $PROJECT_ROOT/at.log"
echo ""

RUST_LOG=debug "$PROJECT_ROOT/target/release/at" serve --settings "$SETTINGS" 2>&1 | tee "$PROJECT_ROOT/at.log"