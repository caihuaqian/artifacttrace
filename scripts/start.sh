#!/bin/bash
# ArtifactTrace 启动脚本
#
# 用法:
#   ./start.sh           # 正常启动
#   ./start.sh --debug   # 调试模式（详细日志）

cd "$(dirname "$0")"

SETTINGS_FILE=".at/settings.json"

if [ ! -f "$SETTINGS_FILE" ]; then
    echo "Error: $SETTINGS_FILE not found"
    echo "Please ensure settings.json exists in .at/ directory"
    exit 1
fi

if [ "$1" == "--debug" ]; then
    export RUST_LOG=debug
    echo "Starting with debug logging..."
else
    export RUST_LOG=info
fi

# 日志文件与 at 二进制在同一目录
LOG_FILE="at.log"

echo "Starting ArtifactTrace... (logs: $LOG_FILE)"
./at serve -s "$SETTINGS_FILE" 2>&1 | tee "$LOG_FILE"