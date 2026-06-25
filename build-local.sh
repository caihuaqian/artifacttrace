#!/bin/bash
source ~/.zshrc
set -e

# ========================================
# ArtifactTrace 本地构建脚本
# 将编译输出直接部署到指定目录
#
# 用法:
#   ./build-local.sh                    # 默认输出到 ~/Documents/Workspace/at
#   ./build-local.sh /path/to/output    # 自定义输出目录
# ========================================

# 颜色输出
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m'

log_info() { echo -e "${GREEN}[INFO]${NC} $1"; }
log_warn() { echo -e "${YELLOW}[WARN]${NC} $1"; }
log_error() { echo -e "${RED}[ERROR]${NC} $1"; }

# 目标目录
DEFAULT_OUTPUT_DIR="/Users/shuhuizhang/Documents/Workspace/at"
OUTPUT_DIR="${1:-$DEFAULT_OUTPUT_DIR}"

# 项目根目录
PROJECT_ROOT="$(cd "$(dirname "$0")" && pwd)"

log_info "=== ArtifactTrace 本地构建 ==="
log_info "输出目录: ${OUTPUT_DIR}"
echo ""

# 检查目标目录
if [ ! -d "${OUTPUT_DIR}" ]; then
    log_warn "目标目录不存在，正在创建..."
    mkdir -p "${OUTPUT_DIR}"
fi

# ========================================
# 1. 构建前端
# ========================================
log_info "构建前端..."
cd "${PROJECT_ROOT}/frontend"
pnpm install
pnpm build
cd "${PROJECT_ROOT}"
log_info "✓ 前端构建完成"

# ========================================
# 2. 构建后端 (当前平台)
# ========================================
log_info "构建后端..."

# 检测当前平台
if [[ "$(uname)" == "Darwin" ]]; then
    if [[ "$(uname -m)" == "arm64" ]]; then
        TARGET="aarch64-apple-darwin"
        log_info "检测到 macOS ARM64"
    else
        TARGET="x86_64-apple-darwin"
        log_info "检测到 macOS x86_64"
    fi
elif [[ "$(uname)" == "Linux" ]]; then
    TARGET="x86_64-unknown-linux-gnu"
    log_info "检测到 Linux x86_64"
else
    log_error "不支持的平台: $(uname)"
    exit 1
fi

cargo build --release --target "${TARGET}"
log_info "✓ 后端构建完成"

# ========================================
# 3. 复制文件到目标目录
# ========================================
log_info "复制文件到目标目录..."

# 复制可执行文件
cp "target/${TARGET}/release/at" "${OUTPUT_DIR}/"
cp "target/${TARGET}/release/atc" "${OUTPUT_DIR}/"
chmod +x "${OUTPUT_DIR}/at" "${OUTPUT_DIR}/atc"
log_info "  ✓ 复制可执行文件: at, atc"

# 复制前端
mkdir -p "${OUTPUT_DIR}/frontend"
cp -r frontend/dist "${OUTPUT_DIR}/frontend/"
log_info "  ✓ 复制前端 dist"

# 复制模板文件（如果目标目录已存在，保留现有配置）
TEMPLATE_DIR="templates/at-template"
if [ -d "${TEMPLATE_DIR}" ]; then
    # 复制 agents 目录
    if [ -d "${TEMPLATE_DIR}/agents" ]; then
        cp -r "${TEMPLATE_DIR}/agents" "${OUTPUT_DIR}/" 2>/dev/null || log_warn "    agents 目录已存在，跳过"
    fi

    # 复制 tasks 目录
    if [ -d "${TEMPLATE_DIR}/tasks" ]; then
        cp -r "${TEMPLATE_DIR}/tasks" "${OUTPUT_DIR}/" 2>/dev/null || log_warn "    tasks 目录已存在，跳过"
    fi

    # 复制 templates 目录
    if [ -d "${TEMPLATE_DIR}/templates" ]; then
        cp -r "${TEMPLATE_DIR}/templates" "${OUTPUT_DIR}/" 2>/dev/null || log_warn "    templates 目录已存在，跳过"
    fi

    # 复制 .at 配置目录
    if [ -d "${TEMPLATE_DIR}/.at" ]; then
        cp -r "${TEMPLATE_DIR}/.at" "${OUTPUT_DIR}/" 2>/dev/null || log_warn "    .at 目录已存在，跳过"
    fi

    # 复制 external_agents 目录
    if [ -d "${TEMPLATE_DIR}/external_agents" ]; then
        cp -r "${TEMPLATE_DIR}/external_agents" "${OUTPUT_DIR}/" 2>/dev/null || log_warn "    external_agents 目录已存在，跳过"
    fi

    log_info "  ✓ 复制模板文件"
fi

# 复制文档文件
if [ -f "README.md" ]; then
    cp "README.md" "${OUTPUT_DIR}/" 2>/dev/null || true
fi
if [ -f "README.dependencies.md" ]; then
    cp "README.dependencies.md" "${OUTPUT_DIR}/" 2>/dev/null || true
fi
if [ -d "docs" ]; then
    cp -r "docs" "${OUTPUT_DIR}/" 2>/dev/null || log_warn "    docs 目录已存在，跳过"
fi
if [ -f "${TEMPLATE_DIR}/AGENTS.md" ]; then
    cp "${TEMPLATE_DIR}/AGENTS.md" "${OUTPUT_DIR}/" 2>/dev/null || true
fi
if [ -f "${TEMPLATE_DIR}/TOOLS.md" ]; then
    cp "${TEMPLATE_DIR}/TOOLS.md" "${OUTPUT_DIR}/" 2>/dev/null || true
fi
log_info "  ✓ 复制文档文件"

# 复制启动脚本
if [[ "$(uname)" == "Darwin" ]] || [[ "$(uname)" == "Linux" ]]; then
    if [ -f "scripts/start.sh" ]; then
        cp "scripts/start.sh" "${OUTPUT_DIR}/"
        chmod +x "${OUTPUT_DIR}/start.sh"
        log_info "  ✓ 复制 start.sh"
    fi
elif [[ "$(uname)" == "Windows" ]]; then
    if [ -f "scripts/start.bat" ]; then
        cp "scripts/start.bat" "${OUTPUT_DIR}/"
        log_info "  ✓ 复制 start.bat"
    fi
fi

# ========================================
# 4. 完成
# ========================================
echo ""
log_info "=== 构建完成 ==="
log_info "输出位置: ${OUTPUT_DIR}"
echo ""
log_info "可执行文件:"
ls -lh "${OUTPUT_DIR}/at" "${OUTPUT_DIR}/atc" 2>/dev/null | awk '{print "  " $9 " (" $5 ")"}'
echo ""
log_info "启动应用: cd ${OUTPUT_DIR} && ./start.sh"