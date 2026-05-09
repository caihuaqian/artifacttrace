#!/bin/bash
source ~/.zshrc
set -e

# ========================================
# ArtifactTrace 多平台构建脚本
#
# 用法:
#   ./build-release.sh              # 构建所有平台
#   ./build-release.sh linux        # 只构建 Linux
#   ./build-release.sh macos-arm    # 只构建 macOS ARM
#   ./build-release.sh macos-x86    # 只构建 macOS x86
#   ./build-release.sh windows      # 只构建 Windows
#   ./build-release.sh linux macos-arm  # 构建多个平台
# ========================================

# 从 Cargo.toml 自动读取版本号
VERSION=$(grep -m1 'version = "' Cargo.toml | sed 's/version = "\(.*\)"/\1/')
if [ -z "$VERSION" ]; then
    log_error "Failed to read version from Cargo.toml"
    exit 1
fi
DIST_DIR="dist"
TEMPLATE_DIR="templates/at-template"

# 颜色输出
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

log_info() { echo -e "${GREEN}[INFO]${NC} $1"; }
log_warn() { echo -e "${YELLOW}[WARN]${NC} $1"; }
log_error() { echo -e "${RED}[ERROR]${NC} $1"; }

# 创建启动脚本
create_start_scripts() {
    local TARGET_DIR=$1

    # Linux/macOS 启动脚本
    cat > "${TARGET_DIR}/start.sh" << 'EOF'
#!/bin/bash
cd "$(dirname "$0")"
SETTINGS_FILE=".at/settings.json"
if [ ! -f "$SETTINGS_FILE" ]; then
    echo "Error: $SETTINGS_FILE not found"
    exit 1
fi
if [ "$1" == "--debug" ]; then
    export RUST_LOG=debug
    echo "Starting with debug logging..."
else
    export RUST_LOG=info
fi
./at serve -s "$SETTINGS_FILE"
EOF
    chmod +x "${TARGET_DIR}/start.sh"

    # Windows 启动脚本
    cat > "${TARGET_DIR}/start.bat" << 'EOF'
@echo off
cd /d "%~dp0"
if not exist ".at\settings.json" (
    echo Error: .at\settings.json not found
    exit /b 1
)
at.exe serve -s .at\settings.json
EOF
}

# 复制公共文件（从 at-template 复制完整结构）
copy_common_files() {
    local TARGET_DIR=$1

    # 复制整个模板目录结构
    cp -r "${TEMPLATE_DIR}/agents" "${TARGET_DIR}/"
    cp -r "${TEMPLATE_DIR}/tasks" "${TARGET_DIR}/"
    cp -r "${TEMPLATE_DIR}/templates" "${TARGET_DIR}/"
    cp -r "${TEMPLATE_DIR}/.at" "${TARGET_DIR}/"

    # 复制外部智能体目录（external_agents）
    if [ -d "${TEMPLATE_DIR}/external_agents" ]; then
        cp -r "${TEMPLATE_DIR}/external_agents" "${TARGET_DIR}/"
    else
        log_warn "external_agents not found, skipping"
    fi

    # 复制文档文件
    cp "${TEMPLATE_DIR}/AGENTS.md" "${TARGET_DIR}/" 2>/dev/null || true
    cp "${TEMPLATE_DIR}/TOOLS.md" "${TARGET_DIR}/" 2>/dev/null || true

    # 复制前端
    if [ -d "frontend/dist" ]; then
        mkdir -p "${TARGET_DIR}/frontend"
        cp -r frontend/dist "${TARGET_DIR}/frontend/"
    else
        log_warn "frontend/dist not found, skipping frontend"
    fi

    # 创建启动脚本（覆盖模板中的）
    create_start_scripts "${TARGET_DIR}"
}

# 构建 Linux x86_64
build_linux() {
    log_info "Building for Linux x86_64..."

    # 使用 cargo-zigbuild 进行交叉编译
    if command -v cargo-zigbuild &> /dev/null; then
        log_info "Using cargo-zigbuild for Linux cross-compilation..."
        cargo zigbuild --release --target x86_64-unknown-linux-gnu
    else
        log_error "cargo-zigbuild not found. Install with: cargo install cargo-zigbuild"
        return 1
    fi

    mkdir -p "${DIST_DIR}/at-linux-x86_64/at"
    cp target/x86_64-unknown-linux-gnu/release/at "${DIST_DIR}/at-linux-x86_64/at/"
    cp target/x86_64-unknown-linux-gnu/release/atc "${DIST_DIR}/at-linux-x86_64/at/"

    copy_common_files "${DIST_DIR}/at-linux-x86_64/at"

    tar -czf "${DIST_DIR}/artifacttrace-${VERSION}-linux-x86_64.tar.gz" -C "${DIST_DIR}/at-linux-x86_64" at
    rm -rf "${DIST_DIR}/at-linux-x86_64"

    log_info "✓ Linux x86_64 done: ${DIST_DIR}/artifacttrace-${VERSION}-linux-x86_64.tar.gz"
}

# 构建 macOS ARM64
build_macos_arm() {
    log_info "Building for macOS ARM64..."

    cargo build --release --target aarch64-apple-darwin

    mkdir -p "${DIST_DIR}/at-macos-arm64/at"
    cp target/aarch64-apple-darwin/release/at "${DIST_DIR}/at-macos-arm64/at/"
    cp target/aarch64-apple-darwin/release/atc "${DIST_DIR}/at-macos-arm64/at/"

    copy_common_files "${DIST_DIR}/at-macos-arm64/at"

    tar -czf "${DIST_DIR}/artifacttrace-${VERSION}-macos-arm64.tar.gz" -C "${DIST_DIR}/at-macos-arm64" at
    rm -rf "${DIST_DIR}/at-macos-arm64"

    log_info "✓ macOS ARM64 done: ${DIST_DIR}/artifacttrace-${VERSION}-macos-arm64.tar.gz"
}

# 构建 macOS x86_64
build_macos_x86() {
    log_info "Building for macOS x86_64..."

    cargo build --release --target x86_64-apple-darwin

    mkdir -p "${DIST_DIR}/at-macos-x86_64/at"
    cp target/x86_64-apple-darwin/release/at "${DIST_DIR}/at-macos-x86_64/at/"
    cp target/x86_64-apple-darwin/release/atc "${DIST_DIR}/at-macos-x86_64/at/"

    copy_common_files "${DIST_DIR}/at-macos-x86_64/at"

    tar -czf "${DIST_DIR}/artifacttrace-${VERSION}-macos-x86_64.tar.gz" -C "${DIST_DIR}/at-macos-x86_64" at
    rm -rf "${DIST_DIR}/at-macos-x86_64"

    log_info "✓ macOS x86_64 done: ${DIST_DIR}/artifacttrace-${VERSION}-macos-x86_64.tar.gz"
}

# 构建 Windows x86_64
build_windows() {
    log_info "Building for Windows x86_64..."

    # 检查是否有 cargo-zigbuild（在 macOS 上推荐）
    if command -v cargo-zigbuild &> /dev/null; then
        log_info "Using cargo-zigbuild for Windows cross-compilation..."
        cargo zigbuild --release --target x86_64-pc-windows-gnu
    elif command -v cross &> /dev/null; then
        log_warn "cross may not work well for Windows on macOS"
        log_info "Consider installing cargo-zigbuild: cargo install cargo-zigbuild"
        cross build --release --target x86_64-pc-windows-gnu
    else
        log_error "Neither cargo-zigbuild nor cross found."
        log_error "Install cargo-zigbuild: cargo install cargo-zigbuild"
        return 1
    fi

    mkdir -p "${DIST_DIR}/at-windows-x86_64/at"
    cp target/x86_64-pc-windows-gnu/release/at.exe "${DIST_DIR}/at-windows-x86_64/at/"
    cp target/x86_64-pc-windows-gnu/release/atc.exe "${DIST_DIR}/at-windows-x86_64/at/"

    copy_common_files "${DIST_DIR}/at-windows-x86_64/at"

    cd "${DIST_DIR}"
    zip -r "artifacttrace-${VERSION}-windows-x86_64.zip" at-windows-x86_64/at
    rm -rf at-windows-x86_64
    cd - > /dev/null

    log_info "✓ Windows x86_64 done: ${DIST_DIR}/artifacttrace-${VERSION}-windows-x86_64.zip"
}

# 显示帮助
show_help() {
    echo "ArtifactTrace Build Script"
    echo ""
    echo "Usage:"
    echo "  $0                    Build all platforms (with frontend)"
    echo "  $0 --skip-frontend    Skip frontend build"
    echo "  $0 linux              Build Linux x86_64 only (with frontend)"
    echo "  $0 macos-arm          Build macOS ARM64 only"
    echo "  $0 macos-x86          Build macOS x86_64 only"
    echo "  $0 windows            Build Windows x86_64 only"
    echo "  $0 linux macos-arm    Build multiple platforms"
    echo ""
    echo "Options:"
    echo "  --skip-frontend       Skip frontend build (use existing dist)"
    echo "  -h, --help            Show this help"
    echo ""
    echo "Available platforms:"
    echo "  linux        - Linux x86_64 (uses rustup target)"
    echo "  macos-arm    - macOS ARM64 (Apple Silicon)"
    echo "  macos-x86    - macOS x86_64 (Intel Mac)"
    echo "  windows      - Windows x86_64 (requires cargo-zigbuild)"
    echo ""
    echo "Requirements:"
    echo "  - cargo-zigbuild: cargo install cargo-zigbuild (for windows on macOS)"
    echo "  - pnpm: for frontend build"
}

# ========================================
# 主程序
# ========================================

cd "$(dirname "$0")"

# 构建前端（默认构建，除非指定 --skip-frontend）
if [ "$SKIP_FRONTEND" = false ]; then
    log_info "Building frontend..."
    if [ -d "frontend" ]; then
        cd frontend
        pnpm install
        pnpm build
        cd ..
        log_info "✓ Frontend build completed"
    else
        log_error "frontend directory not found!"
        exit 1
    fi
else
    log_warn "Skipping frontend build (--skip-frontend)"
    if [ ! -d "frontend/dist" ]; then
        log_error "frontend/dist not found! Cannot skip frontend build."
        exit 1
    fi
fi

# 解析参数
PLATFORMS=()
SKIP_FRONTEND=false

for arg in "$@"; do
    case $arg in
        -h|--help|help)
            show_help
            exit 0
            ;;
        --skip-frontend)
            SKIP_FRONTEND=true
            ;;
        linux|macos-arm|macos-x86|windows)
            PLATFORMS+=("$arg")
            ;;
        *)
            log_error "Unknown option: $arg"
            show_help
            exit 1
            ;;
    esac
done

# 如果没有指定平台，构建所有平台
if [ ${#PLATFORMS[@]} -eq 0 ]; then
    PLATFORMS=("linux" "macos-arm" "macos-x86" "windows")
fi

# 去重
PLATFORMS=($(echo "${PLATFORMS[@]}" | tr ' ' '\n' | sort -u | tr '\n' ' '))

log_info "=== Building ArtifactTrace v${VERSION} ==="
log_info "Platforms: ${PLATFORMS[*]}"
echo ""

# 清理并创建输出目录
rm -rf "${DIST_DIR}"
mkdir -p "${DIST_DIR}"

# 构建各平台
FAILED=()
for platform in "${PLATFORMS[@]}"; do
    echo ""
    case $platform in
        linux)
            build_linux || FAILED+=("linux")
            ;;
        macos-arm)
            build_macos_arm || FAILED+=("macos-arm")
            ;;
        macos-x86)
            build_macos_x86 || FAILED+=("macos-x86")
            ;;
        windows)
            build_windows || FAILED+=("windows")
            ;;
    esac
done

# 输出结果
echo ""
log_info "=== Build Summary ==="

if [ ${#FAILED[@]} -eq 0 ]; then
    log_info "All builds succeeded!"
else
    log_error "Failed builds: ${FAILED[*]}"
fi

echo ""
log_info "Output files in ${DIST_DIR}/:"
ls -lh "${DIST_DIR}"/*.tar.gz "${DIST_DIR}"/*.zip 2>/dev/null || log_warn "No output files found"

echo ""
log_info "Installation:"
echo "  tar -xzf artifacttrace-${VERSION}-linux-x86_64.tar.gz"
echo "  cd at"
echo "  ./start.sh"
