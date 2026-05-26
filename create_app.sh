#!/bin/bash
# create_app.sh - 创建 macOS .app 应用包（支持多架构）
#
# 用法:
#   ./create_app.sh                    # 使用已存在的 binary 创建 .app
#   ./create_app.sh --build            # 先编译当前架构，再创建 .app
#   ./create_app.sh --build-x86        # 构建 x86_64 架构
#   ./create_app.sh --build-arm64      # 构建 arm64 架构
#   ./create_app.sh --build-fat        # 构建 Fat Binary (x86+arm64)
#   ./create_app.sh [输出目录]          # 指定输出目录
#
# 输出命名（自动根据架构命名）:
#   - arm64:   dist/ArtifactTrace-arm64.app
#   - x86_64:  dist/ArtifactTrace-x86_64.app
#   - universal: dist/ArtifactTrace.app
#
# 前置条件 (for --build-fat 或 --build-x86):
#   rustup target add x86_64-apple-darwin

set -e

# 配置
APP_NAME="ArtifactTrace"
BUNDLE_ID="com.artifacttrace.desktop"
VERSION="0.7.0"

# 项目根目录 (脚本现在在项目根目录)
PROJECT_ROOT="$(cd "$(dirname "$0")" && pwd)"

# 默认输出到 dist 目录
OUTPUT_DIR="$PROJECT_ROOT/dist"

# 解析参数
BUILD_MODE="none"  # none, single, x86, arm64, fat

for arg in "$@"; do
    case $arg in
        --build)
            BUILD_MODE="single"
            ;;
        --build-x86)
            BUILD_MODE="x86"
            ;;
        --build-arm64)
            BUILD_MODE="arm64"
            ;;
        --build-fat)
            BUILD_MODE="fat"
            ;;
        -*)
            # 忽略其他选项
            ;;
        *)
            # 非选项参数，当作输出目录
            OUTPUT_DIR="$arg"
            ;;
    esac
done

# 路径
ICON_PATH="$PROJECT_ROOT/crates/tauri/icons/icon.icns"
FRONTEND_DIST="$PROJECT_ROOT/frontend/dist"

echo "=== ArtifactTrace macOS App Builder ==="
echo "Project root: $PROJECT_ROOT"
echo "Output dir: $OUTPUT_DIR"
echo "Build mode: $BUILD_MODE"
echo ""

# ========================================
# 构建阶段
# ========================================

if [ "$BUILD_MODE" = "fat" ]; then
    echo "=== Building Fat Binary (x86_64 + arm64) ==="

    # 检查 x86_64 target
    if ! rustup target list --installed | grep -q "x86_64-apple-darwin"; then
        echo "Error: x86_64-apple-darwin target not installed"
        echo "Run: rustup target add x86_64-apple-darwin"
        exit 1
    fi

    # 构建两个架构
    echo "Building for aarch64-apple-darwin..."
    cargo build --release --target aarch64-apple-darwin -p artifacttrace-tauri

    echo "Building for x86_64-apple-darwin..."
    cargo build --release --target x86_64-apple-darwin -p artifacttrace-tauri

    # 创建 universal 目录
    mkdir -p target/universal/release

    # 用 lipo 合合并
    echo "Merging binaries with lipo..."
    lipo -create \
        target/aarch64-apple-darwin/release/artifacttrace-tauri \
        target/x86_64-apple-darwin/release/artifacttrace-tauri \
        -output target/universal/release/artifacttrace-tauri

    echo "Fat binary created: target/universal/release/artifacttrace-tauri"
    BIN_PATH="$PROJECT_ROOT/target/universal/release/artifacttrace-tauri"
    ARCH_NAME=""

elif [ "$BUILD_MODE" = "x86" ]; then
    echo "=== Building x86_64 Architecture ==="

    # 检查 x86_64 target
    if ! rustup target list --installed | grep -q "x86_64-apple-darwin"; then
        echo "Error: x86_64-apple-darwin target not installed"
        echo "Run: rustup target add x86_64-apple-darwin"
        exit 1
    fi

    cargo build --release --target x86_64-apple-darwin -p artifacttrace-tauri
    BIN_PATH="$PROJECT_ROOT/target/x86_64-apple-darwin/release/artifacttrace-tauri"
    ARCH_NAME="-x86_64"

elif [ "$BUILD_MODE" = "arm64" ]; then
    echo "=== Building arm64 Architecture ==="
    cargo build --release --target aarch64-apple-darwin -p artifacttrace-tauri
    BIN_PATH="$PROJECT_ROOT/target/aarch64-apple-darwin/release/artifacttrace-tauri"
    ARCH_NAME="-arm64"

elif [ "$BUILD_MODE" = "single" ]; then
    echo "=== Building Current Architecture ==="
    cargo build --release -p artifacttrace-tauri
    BIN_PATH="$PROJECT_ROOT/target/release/artifacttrace-tauri"
    # 检测当前架构
    ARCH=$(file "$BIN_PATH" | grep -o 'arm64\|x86_64' | head -1)
    if [ "$ARCH" = "arm64" ]; then
        ARCH_NAME="-arm64"
    elif [ "$ARCH" = "x86_64" ]; then
        ARCH_NAME="-x86_64"
    else
        ARCH_NAME="-${ARCH}"
    fi

else
    # 查找已存在的 binary
    UNIVERSAL_BIN="$PROJECT_ROOT/target/universal/release/artifacttrace-tauri"
    X86_BIN="$PROJECT_ROOT/target/x86_64-apple-darwin/release/artifacttrace-tauri"
    ARM_BIN="$PROJECT_ROOT/target/aarch64-apple-darwin/release/artifacttrace-tauri"
    SINGLE_BIN="$PROJECT_ROOT/target/release/artifacttrace-tauri"

    if [ -f "$UNIVERSAL_BIN" ]; then
        BIN_PATH="$UNIVERSAL_BIN"
        ARCH_NAME=""  # universal 不加后缀
        echo "Using existing fat binary: $UNIVERSAL_BIN"
    elif [ -f "$ARM_BIN" ]; then
        BIN_PATH="$ARM_BIN"
        ARCH_NAME="-arm64"
        echo "Using existing arm64 binary: $ARM_BIN"
    elif [ -f "$X86_BIN" ]; then
        BIN_PATH="$X86_BIN"
        ARCH_NAME="-x86_64"
        echo "Using existing x86_64 binary: $X86_BIN"
    elif [ -f "$SINGLE_BIN" ]; then
        BIN_PATH="$SINGLE_BIN"
        # 检测架构
        ARCH=$(file "$BIN_PATH" | grep -o 'arm64\|x86_64' | head -1)
        if [ "$ARCH" = "arm64" ]; then
            ARCH_NAME="-arm64"
        elif [ "$ARCH" = "x86_64" ]; then
            ARCH_NAME="-x86_64"
        else
            ARCH_NAME="-${ARCH}"
        fi
        echo "Using existing single-arch binary: $SINGLE_BIN"
    else
        echo "Error: No binary found"
        echo "Run with --build, --build-x86, --build-arm64, or --build-fat to build first"
        exit 1
    fi
fi

# ========================================
# 检查必要文件
# ========================================

if [ ! -f "$BIN_PATH" ]; then
    echo "Error: Binary not found at $BIN_PATH"
    exit 1
fi

if [ ! -f "$ICON_PATH" ]; then
    echo "Error: Icon not found at $ICON_PATH"
    exit 1
fi

if [ ! -d "$FRONTEND_DIST" ]; then
    echo "Error: Frontend dist not found at $FRONTEND_DIST"
    echo "Please run: cd frontend && pnpm build"
    exit 1
fi

# 创建输出目录
mkdir -p "$OUTPUT_DIR"

# 确定 .app 名称
APP_PATH="$OUTPUT_DIR/${APP_NAME}${ARCH_NAME}.app"

echo ""
echo "=== Creating ${APP_NAME}${ARCH_NAME}.app ==="
echo "Binary: $BIN_PATH"
echo "Output: $APP_PATH"

# ========================================
# 创建 .app 结构
# ========================================

# 创建目录结构
echo "Creating directory structure..."
mkdir -p "$APP_PATH/Contents/MacOS/frontend/dist"
mkdir -p "$APP_PATH/Contents/Resources"

# 复制二进制
echo "Copying binary..."
cp "$BIN_PATH" "$APP_PATH/Contents/MacOS/$APP_NAME"
chmod +x "$APP_PATH/Contents/MacOS/$APP_NAME"

# 复制图标
echo "Copying icon..."
cp "$ICON_PATH" "$APP_PATH/Contents/Resources/AppIcon.icns"

# 复制前端资源
echo "Copying frontend dist..."
cp -r "$FRONTEND_DIST"/* "$APP_PATH/Contents/MacOS/frontend/dist/"

# ========================================
# Bundle Node.js + Playwright MCP
# ========================================

NODE_PLAYWRIGHT_DIR="$PROJECT_ROOT/../node_playwright"

if [ -d "$NODE_PLAYWRIGHT_DIR" ]; then
    echo ""
    echo "=== Bundling Node.js + Playwright MCP ==="

    # 根据架构选择对应的 Node.js
    if [ "$ARCH_NAME" = "-arm64" ] || [ "$ARCH_NAME" = "" ]; then
        # arm64 或 universal 使用 arm64 node
        NODE_SRC="$NODE_PLAYWRIGHT_DIR/node-darwin-arm64"
        if [ -d "$NODE_SRC" ]; then
            echo "Bundling Node.js arm64..."
            mkdir -p "$APP_PATH/Contents/MacOS/node"
            # Copy entire node directory structure (preserving symlinks with -P flag)
            # -P is critical: npm/npx are symlinks to ../lib/node_modules/npm/bin/
            cp -RP "$NODE_SRC/bin" "$APP_PATH/Contents/MacOS/node/"
            cp -RP "$NODE_SRC/lib" "$APP_PATH/Contents/MacOS/node/"
            # Make sure binaries are executable
            chmod +x "$APP_PATH/Contents/MacOS/node/bin/node"
            # Verify symlinks are preserved
            ls -la "$APP_PATH/Contents/MacOS/node/bin/"
        else
            echo "Warning: Node.js arm64 not found at $NODE_SRC"
        fi
    elif [ "$ARCH_NAME" = "-x86_64" ]; then
        # 需要解压 x86 版本
        NODE_TAR="$NODE_PLAYWRIGHT_DIR/node-v22.22.0-darwin-x64.tar.gz"
        if [ -f "$NODE_TAR" ]; then
            echo "Extracting and bundling Node.js x86_64..."
            mkdir -p "$APP_PATH/Contents/MacOS/node"
            # 解压到临时目录然后复制 (preserving symlinks with -P flag)
            TMP_DIR=$(mktemp -d)
            tar -xzf "$NODE_TAR" -C "$TMP_DIR"
            cp -RP "$TMP_DIR/node-v22.22.0-darwin-x64/bin" "$APP_PATH/Contents/MacOS/node/"
            cp -RP "$TMP_DIR/node-v22.22.0-darwin-x64/lib" "$APP_PATH/Contents/MacOS/node/"
            chmod +x "$APP_PATH/Contents/MacOS/node/bin/node"
            rm -rf "$TMP_DIR"
        else
            echo "Warning: Node.js x86_64 not found at $NODE_TAR"
        fi
    fi

    # Bundle Playwright MCP server
    MCP_SRC="$NODE_PLAYWRIGHT_DIR/mcp-servers/playwright"
    if [ -d "$MCP_SRC" ]; then
        echo "Bundling Playwright MCP server..."
        mkdir -p "$APP_PATH/Contents/MacOS/mcp-servers/playwright"
        cp -R "$MCP_SRC/@playwright" "$APP_PATH/Contents/MacOS/mcp-servers/playwright/"
        cp -R "$MCP_SRC/playwright-core" "$APP_PATH/Contents/MacOS/mcp-servers/playwright/"
    else
        echo "Warning: Playwright MCP not found at $MCP_SRC"
    fi

    echo "Node.js + Playwright bundled successfully"
else
    echo "Warning: node_playwright directory not found, skipping Node.js bundling"
fi

# 创建 PkgInfo
echo "Creating PkgInfo..."
printf 'APPL????' > "$APP_PATH/Contents/PkgInfo"

# 创建 Info.plist (包含 at:// URI scheme 注册)
echo "Creating Info.plist..."
cat > "$APP_PATH/Contents/Info.plist" << 'PLIST_EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>ArtifactTrace</string>
    <key>CFBundleDisplayName</key>
    <string>ArtifactTrace</string>
    <key>CFBundleIdentifier</key>
    <string>com.artifacttrace.desktop</string>
    <key>CFBundleVersion</key>
    <string>0.7.0</string>
    <key>CFBundleShortVersionString</key>
    <string>0.7.0</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleSignature</key>
    <string>????</string>
    <key>CFBundleExecutable</key>
    <string>ArtifactTrace</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon.icns</string>
    <key>LSMinimumSystemVersion</key>
    <string>10.13</string>
    <key>CFBundleURLTypes</key>
    <array>
        <dict>
            <key>CFBundleURLName</key>
            <string>ArtifactTrace URI Scheme</string>
            <key>CFBundleURLSchemes</key>
            <array>
                <string>at</string>
            </array>
        </dict>
    </array>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.developer-tools</string>
    <key>CFBundleDocumentTypes</key>
    <array/>
</dict>
</plist>
PLIST_EOF

# 验证 Info.plist
echo "Verifying Info.plist..."
plutil -lint "$APP_PATH/Contents/Info.plist"

# 显示架构信息
echo ""
echo "=== Binary Architecture ==="
file "$APP_PATH/Contents/MacOS/$APP_NAME"

# 显示 URI scheme 配置
echo ""
echo "=== URI Scheme Registration ==="
plutil -p "$APP_PATH/Contents/Info.plist" | grep -A 5 "CFBundleURLTypes"

# 计算大小
echo ""
echo "=== Size ==="
du -sh "$APP_PATH"

echo ""
echo "✅ ${APP_NAME}${ARCH_NAME}.app created successfully!"
echo ""
echo "To test:"
echo "  open $APP_PATH"
echo ""
echo "To register URI scheme (at://):"
echo "  cp -r $APP_PATH /Applications/"