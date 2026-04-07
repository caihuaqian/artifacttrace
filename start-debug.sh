#!/bin/bash
# 以调试模式运行，debug 级别日志输出到 at.log
# Usage:
#   1. Create .env.local from .env.example
#   2. Fill in SETTINGS_PATH with your workspace settings.json path
#   3. Run: source .env.local && ./start-debug.sh

# Load environment if .env.local exists
if [ -f .env.local ]; then
    source .env.local
fi

# Check SETTINGS_PATH is set
if [ -z "$SETTINGS_PATH" ]; then
    echo "Error: SETTINGS_PATH not set. Create .env.local from .env.example"
    exit 1
fi

RUST_LOG=debug ./target/release/at serve --settings "$SETTINGS_PATH" 2>&1 | tee at.log