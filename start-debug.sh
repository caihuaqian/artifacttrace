#!/bin/bash
# 以调试模式运行 ArtifactTrace
#
# 用法:
#   ./start-debug.sh             # CLI 模式：运行 at serve（后端服务）
#   ./start-debug.sh --gui       # GUI 模式：运行 artifacttrace-tauri（桌面应用）
#   ./start-debug.sh --app       # 运行打包好的 .app bundle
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

# Parse arguments
MODE="cli"
for arg in "$@"; do
    case $arg in
        --gui)
            MODE="gui"
            ;;
        --app)
            MODE="app"
            ;;
    esac
done

# Run based on mode
case $MODE in
    cli)
        # CLI 模式：运行 at serve
        SETTINGS="${SETTINGS_PATH:-$WORKSPACE/.at/settings.json}"
        if [ ! -f "$SETTINGS" ]; then
            echo "Error: Settings not found at $SETTINGS"
            echo "Create .env.local with SETTINGS_PATH=<path>"
            exit 1
        fi
        echo "=== CLI Debug Mode ==="
        echo "Binary: $PROJECT_ROOT/target/release/at"
        echo "Settings: $SETTINGS"
        echo "Log: $PROJECT_ROOT/at.log"
        echo ""
        RUST_LOG=debug "$PROJECT_ROOT/target/release/at" serve --settings "$SETTINGS" 2>&1 | tee "$PROJECT_ROOT/at.log"
        ;;
    gui)
        # GUI 模式：运行 artifacttrace-tauri
        # 注意：Tauri 通过 find_workspace_root() 从 binary 位置查找 .at/settings.json
        # 所以需要把 binary 复制到 workspace 目录，或直接运行 .app bundle
        if [ ! -f "$PROJECT_ROOT/target/release/artifacttrace-tauri" ]; then
            echo "Error: artifacttrace-tauri not found"
            echo "Run: cargo build --release -p artifacttrace-tauri"
            exit 1
        fi
        echo "=== GUI Debug Mode ==="
        echo ""
        echo "注意：artifacttrace-tauri 需要从 workspace 目录运行"
        echo "建议："
        echo "  1. 使用 --app 模式运行打包好的 .app bundle"
        echo "  2. 或把 binary 复制到 workspace："
        echo "     cp target/release/artifacttrace-tauri \$WORKSPACE/"
        echo ""
        echo "当前推荐：./start-debug.sh --app"
        exit 1
        ;;
    app)
        # 运行打包好的 .app bundle
        APP_PATH="$WORKSPACE/ArtifactTrace.app"
        if [ ! -d "$APP_PATH" ]; then
            echo "Error: .app bundle not found at $APP_PATH"
            echo "Run: ./create_app.sh --build-arm64 $WORKSPACE"
            exit 1
        fi
        echo "=== App Bundle Mode ==="
        echo "App: $APP_PATH"
        echo "Log: $WORKSPACE/at.log"
        echo ""
        cd "$WORKSPACE"
        open "$APP_PATH"
        # GUI app logs to at.log in workspace
        echo "Logs will appear in $WORKSPACE/at.log"
        ;;
esac