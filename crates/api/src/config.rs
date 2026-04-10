//! 全局配置管理
//!
//! 从可执行程序所在目录的 .at 子目录读取 settings.json

use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};
use artifacttrace_core::Settings;

/// 全局配置实例 (使用 RwLock 支持热更新)
static GLOBAL_SETTINGS: OnceLock<RwLock<(Settings, PathBuf)>> = OnceLock::new();

/// 获取可执行程序所在目录
pub fn get_exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

/// 获取 settings.json 路径
///
/// 默认路径：可执行程序所在目录的 .at/settings.json
pub fn get_settings_path() -> PathBuf {
    // 优先使用环境变量
    if let Ok(path) = std::env::var("AT_SETTINGS") {
        return PathBuf::from(path);
    }

    // 默认：可执行程序所在目录的 .at/settings.json
    get_exe_dir().join(".at").join("settings.json")
}

/// 加载并初始化配置
pub fn init_settings() -> Result<Settings, String> {
    if GLOBAL_SETTINGS.get().is_some() {
        return get_settings().ok_or("Failed to get settings".to_string());
    }

    let settings_path = get_settings_path();

    if !settings_path.exists() {
        return Err(format!("Settings file not found: {:?}", settings_path));
    }

    let settings = Settings::from_file(&settings_path)
        .map_err(|e| format!("Failed to load settings: {}", e))?;

    // 同时初始化 core crate 的全局 settings（供 executor 等模块使用）
    Settings::init(settings.clone())
        .map_err(|e| format!("Failed to init core settings: {}", e))?;

    // workspace_root 直接从 settings.json 的 workspacePath 计算
    let settings_dir = settings_path
        .parent()
        .unwrap_or(&PathBuf::from("."))
        .to_path_buf();
    let workspace_path = PathBuf::from(&settings.workspace_path);
    let workspace_root = if workspace_path.is_absolute() {
        workspace_path
    } else {
        settings_dir.join(workspace_path)
    };

    GLOBAL_SETTINGS.set(RwLock::new((settings.clone(), workspace_root)))
        .map_err(|_| "Failed to set global settings".to_string())?;

    Ok(settings)
}

/// 获取配置
pub fn get_settings() -> Option<Settings> {
    GLOBAL_SETTINGS.get()?.read().ok().map(|g| g.0.clone())
}

/// 获取 workspace 根目录
pub fn get_workspace_root() -> PathBuf {
    if let Some(guard) = GLOBAL_SETTINGS.get() {
        if let Ok(g) = guard.read() {
            tracing::debug!("get_workspace_root: from GLOBAL_SETTINGS = {:?}", g.1);
            return g.1.clone();
        }
    }

    // 如果未初始化，记录警告并尝试从当前目录查找
    tracing::warn!("get_workspace_root: GLOBAL_SETTINGS not initialized, attempting fallback");

    let current = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut path = current.clone();
    while !path.join("workspace.yaml").exists() {
        if !path.pop() {
            break;
        }
    }
    if path.join("workspace.yaml").exists() {
        tracing::info!("get_workspace_root: found workspace.yaml at {:?}", path);
        path
    } else {
        tracing::warn!("get_workspace_root: workspace.yaml not found, using current dir {:?}", current);
        current
    }
}

/// 初始化配置（带自定义路径）
pub fn init_settings_from(path: &PathBuf) -> Result<Settings, String> {
    if GLOBAL_SETTINGS.get().is_some() {
        return get_settings().ok_or("Failed to get settings".to_string());
    }

    let settings = Settings::from_file(path)
        .map_err(|e| format!("Failed to load settings: {}", e))?;

    // 同时初始化 core crate 的全局 settings（供 executor 等模块使用）
    Settings::init(settings.clone())
        .map_err(|e| format!("Failed to init core settings: {}", e))?;

    // workspace_root 直接从 settings.json 的 workspacePath 计算
    let settings_dir = path
        .parent()
        .unwrap_or(&PathBuf::from("."))
        .to_path_buf();
    let workspace_path = PathBuf::from(&settings.workspace_path);
    let workspace_root = if workspace_path.is_absolute() {
        workspace_path
    } else {
        settings_dir.join(workspace_path)
    };

    GLOBAL_SETTINGS.set(RwLock::new((settings.clone(), workspace_root)))
        .map_err(|_| "Failed to set global settings".to_string())?;

    Ok(settings)
}

/// 重新加载配置
///
/// 从 settings.json 文件重新加载配置并更新全局状态
pub fn reload_settings() -> Result<Settings, String> {
    let guard = GLOBAL_SETTINGS.get().ok_or("GLOBAL_SETTINGS not initialized")?;

    // 获取当前 workspace_root 和 settings 路径
    let (_workspace_root, settings_path) = {
        let read_guard = guard.read()
            .map_err(|_| "Failed to acquire read lock on GLOBAL_SETTINGS".to_string())?;
        let workspace_root = read_guard.1.clone();
        let settings_path = workspace_root.join(".at").join("settings.json");
        (workspace_root, settings_path)
    };

    // 从文件加载新配置
    let new_settings = Settings::from_file(&settings_path)
        .map_err(|e| format!("Failed to load settings from {:?}: {}", settings_path, e))?;

    // 更新全局状态
    {
        let mut write_guard = guard.write()
            .map_err(|_| "Failed to acquire write lock on GLOBAL_SETTINGS".to_string())?;
        write_guard.0 = new_settings.clone();
    }

    // 同步更新 core 层的 CONFIG
    artifacttrace_core::reload_settings(new_settings.clone())
        .map_err(|e| format!("Failed to reload core settings: {}", e))?;

    tracing::info!("Settings reloaded successfully");
    Ok(new_settings)
}