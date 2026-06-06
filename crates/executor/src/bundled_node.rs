//! Bundled Node.js and Playwright finder
//!
//! 查找打包的 Node.js 和 Playwright 库路径
//! 支持 CLI/打包部署结构，兼容已有 PATH/NODE_PATH

use std::path::PathBuf;
use std::env;

/// 打包的 Node.js 和 Playwright 路径信息
#[derive(Debug, Clone)]
pub struct BundledNodeInfo {
    /// Node.js 可执行文件路径 (e.g., node_playwright/node-darwin-arm64/bin/node)
    pub node_bin: PathBuf,
    /// Node.js bin 目录路径 (e.g., node_playwright/node-darwin-arm64/bin/)
    pub node_bin_dir: PathBuf,
    /// Playwright 库路径，用于 NODE_PATH (e.g., node_playwright/dependentlib/playwright)
    pub playwright_path: PathBuf,
    /// MCP CLI 路径 (e.g., node_playwright/dependentlib/playwright/@playwright/cli.js)
    pub mcp_cli: PathBuf,
    /// 是否找到打包的 Node
    pub found: bool,
}

/// 获取当前平台的 node 目录名
fn get_node_subdir_for_platform() -> &'static str {
    // 运行时检测平台
    #[cfg(target_os = "macos")]
    {
        #[cfg(target_arch = "aarch64")]
        { "node-darwin-arm64" }
        #[cfg(target_arch = "x86_64")]
        { "node-darwin-x64" }
    }
    #[cfg(target_os = "linux")]
    {
        #[cfg(target_arch = "aarch64")]
        { "node-linux-arm64" }
        #[cfg(target_arch = "x86_64")]
        { "node-linux-x64" }
    }
    #[cfg(target_os = "windows")]
    {
        "node-win-x64"
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        "node-unknown"
    }
}

/// 获取路径分隔符（Windows 用分号，其他用冒号）
pub fn get_path_separator() -> &'static str {
    #[cfg(target_os = "windows")]
    { ";" }
    #[cfg(not(target_os = "windows"))]
    { ":" }
}

/// 查找打包的 Node.js 和 Playwright
///
/// 从当前可执行文件位置查找 node_playwright 目录
/// 结构：
/// ```
/// <exe_dir>/node_playwright/
/// ├── node-{platform}-{arch}/
/// │   └── bin/node
/// └── dependentlib/playwright/
///     ├── @playwright/cli.js
///     ├── playwright/
///     └── playwright-core/
/// ```
pub fn find_bundled_node_playwright() -> BundledNodeInfo {
    // 1. 获取可执行文件位置
    let exe_path = env::current_exe().unwrap_or_else(|_| PathBuf::from("/"));
    let exe_dir = exe_path.parent().unwrap_or(std::path::Path::new("/"));

    tracing::debug!("[bundled_node] exe_path: {:?}", exe_path);
    tracing::debug!("[bundled_node] exe_dir: {:?}", exe_dir);

    // 2. 检查 node_playwright 目录
    let node_playwright = exe_dir.join("node_playwright");
    if !node_playwright.exists() {
        tracing::debug!("[bundled_node] node_playwright not found at {:?}", node_playwright);
        return BundledNodeInfo {
            node_bin: PathBuf::from("node"),
            node_bin_dir: PathBuf::new(),
            playwright_path: PathBuf::new(),
            mcp_cli: PathBuf::from("@playwright/mcp/cli.js"),
            found: false,
        };
    }

    tracing::info!("[bundled_node] Found node_playwright at {:?}", node_playwright);

    // 3. 根据平台选择 node 目录
    let node_subdir = get_node_subdir_for_platform();
    let node_dir = node_playwright.join(node_subdir);

    // Windows 的 node.exe 在根目录，其他平台在 bin/
    #[cfg(target_os = "windows")]
    let node_bin = node_dir.join("node.exe");
    #[cfg(not(target_os = "windows"))]
    let node_bin = node_dir.join("bin").join("node");

    #[cfg(target_os = "windows")]
    let node_bin_dir = node_dir.clone();
    #[cfg(not(target_os = "windows"))]
    let node_bin_dir = node_dir.join("bin");

    if !node_bin.exists() {
        tracing::warn!("[bundled_node] Node binary not found at {:?}", node_bin);
        return BundledNodeInfo {
            node_bin: PathBuf::from("node"),
            node_bin_dir: PathBuf::new(),
            playwright_path: PathBuf::new(),
            mcp_cli: PathBuf::from("@playwright/mcp/cli.js"),
            found: false,
        };
    }

    tracing::info!("[bundled_node] Found node at {:?}", node_bin);

    // 4. Playwright 库路径
    let playwright_path = node_playwright.join("dependentlib").join("playwright");
    if !playwright_path.exists() {
        tracing::warn!("[bundled_node] Playwright not found at {:?}", playwright_path);
    }

    // 5. MCP CLI 路径
    let mcp_cli = playwright_path.join("@playwright").join("cli.js");
    if !mcp_cli.exists() {
        tracing::warn!("[bundled_node] MCP CLI not found at {:?}", mcp_cli);
    }

    BundledNodeInfo {
        node_bin,
        node_bin_dir,
        playwright_path,
        mcp_cli,
        found: true,
    }
}

/// 构建兼容已有值的 PATH
///
/// 打包的 node 放前面优先，用户已有 PATH 放后面
pub fn build_compatible_path(bundled_info: &BundledNodeInfo) -> String {
    let separator = get_path_separator();
    let existing_path = env::var("PATH").unwrap_or_default();

    if !bundled_info.found || bundled_info.node_bin_dir.as_os_str().is_empty() {
        return existing_path;
    }

    let bundled_path = bundled_info.node_bin_dir.to_string_lossy();
    if existing_path.is_empty() {
        bundled_path.to_string()
    } else {
        format!("{}{}{}", bundled_path, separator, existing_path)
    }
}

/// 构建兼容已有值的 NODE_PATH
///
/// 打包的 playwright 放前面优先，用户已有 NODE_PATH 放后面
pub fn build_compatible_node_path(bundled_info: &BundledNodeInfo) -> String {
    let separator = get_path_separator();
    let existing_node_path = env::var("NODE_PATH").unwrap_or_default();

    if !bundled_info.found || bundled_info.playwright_path.as_os_str().is_empty() {
        return existing_node_path;
    }

    let bundled_node_path = bundled_info.playwright_path.to_string_lossy();
    if existing_node_path.is_empty() {
        bundled_node_path.to_string()
    } else {
        format!("{}{}{}", bundled_node_path, separator, existing_node_path)
    }
}

/// 为外部智能体构建完整的环境变量
///
/// 返回需要额外设置的环境变量（PATH 和 NODE_PATH）
pub fn build_env_for_external_agent() -> Option<(String, String)> {
    let bundled_info = find_bundled_node_playwright();
    if !bundled_info.found {
        return None;
    }

    let path = build_compatible_path(&bundled_info);
    let node_path = build_compatible_node_path(&bundled_info);

    tracing::info!("[bundled_node] External agent PATH: {}", path);
    tracing::info!("[bundled_node] External agent NODE_PATH: {}", node_path);

    Some((path, node_path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_get_path_separator() {
        let sep = get_path_separator();
        #[cfg(target_os = "windows")]
        assert_eq!(sep, ";");
        #[cfg(not(target_os = "windows"))]
        assert_eq!(sep, ":");
    }

    #[test]
    fn test_build_compatible_path_empty() {
        let info = BundledNodeInfo {
            node_bin: PathBuf::from("/test/node"),
            node_bin_dir: PathBuf::from("/test/bin"),
            playwright_path: PathBuf::from("/test/playwright"),
            mcp_cli: PathBuf::from("/test/mcp.js"),
            found: true,
        };
        // This test uses actual PATH env var, so just check format
        let path = build_compatible_path(&info);
        assert!(path.starts_with("/test/bin"));
    }
}