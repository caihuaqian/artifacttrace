//! URI Scheme 注册模块
//!
//! 在操作系统注册 `at://` URI scheme，用于 OAuth 回调
//! - macOS: 使用 lsregister 注册
//! - Windows: 使用 Registry 注册
//! - Linux: 使用 xdg-mime 注册

use std::path::PathBuf;

/// 检测 URI scheme 是否已注册
pub fn is_registered(scheme: &str) -> bool {
    #[cfg(target_os = "macos")]
    {
        is_registered_macos(scheme)
    }

    #[cfg(target_os = "windows")]
    {
        is_registered_windows(scheme)
    }

    #[cfg(target_os = "linux")]
    {
        is_registered_linux(scheme)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        tracing::warn!("URI scheme registration not supported on this platform");
        false
    }
}

/// 注册 URI scheme
pub fn register(scheme: &str, executable_path: &PathBuf) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        register_macos(scheme, executable_path)
    }

    #[cfg(target_os = "windows")]
    {
        register_windows(scheme, executable_path)
    }

    #[cfg(target_os = "linux")]
    {
        register_linux(scheme, executable_path)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        Err("URI scheme registration not supported on this platform".to_string())
    }
}

// ============================================================================
// macOS Implementation
// ============================================================================

#[cfg(target_os = "macos")]
fn is_registered_macos(scheme: &str) -> bool {
    // 检查 LaunchServices 是否已注册该 scheme
    use std::process::Command;

    // 使用 lsregister -dump 检查是否有 at:// 注册
    // 或者直接尝试打开一个测试 URL，看是否有程序响应
    let result = Command::new("/System/Library/Frameworks/CoreServices.framework/Versions/A/Frameworks/LaunchServices.framework/Versions/A/Support/lsregister")
        .arg("-dump")
        .output();

    if let Ok(output) = result {
        let dump = String::from_utf8_lossy(&output.stdout);
        // 检查是否有 "at:" scheme
        dump.contains(&format!("{}:", scheme))
    } else {
        false
    }
}

#[cfg(target_os = "macos")]
fn register_macos(scheme: &str, executable_path: &PathBuf) -> Result<(), String> {
    use std::process::Command;
    use std::fs;
    use std::io::Write;

    tracing::info!("Registering {}:// URI scheme on macOS...", scheme);

    // 创建临时 .app bundle 用于注册
    let temp_dir = std::env::temp_dir();
    let app_name = format!("{}.app", scheme);
    let app_path = temp_dir.join(&app_name);

    // 创建 .app 结构
    let contents_path = app_path.join("Contents");
    let macos_path = contents_path.join("MacOS");
    let resources_path = contents_path.join("Resources");

    fs::create_dir_all(&macos_path).map_err(|e| format!("Failed to create MacOS dir: {}", e))?;
    fs::create_dir_all(&resources_path).map_err(|e| format!("Failed to create Resources dir: {}", e))?;

    // 复制 executable 到 MacOS 目录
    let exe_in_app = macos_path.join(executable_path.file_name().unwrap_or_default());
    fs::copy(executable_path, &exe_in_app).map_err(|e| format!("Failed to copy executable: {}", e))?;

    // 创建 Info.plist
    let exe_name = executable_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("at");

    let plist_content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key>
    <string>com.artifacttrace.{}</string>
    <key>CFBundleName</key>
    <string>ArtifactTrace</string>
    <key>CFBundleExecutable</key>
    <string>{}</string>
    <key>CFBundleURLTypes</key>
    <array>
        <dict>
            <key>CFBundleURLName</key>
            <string>ArtifactTrace URL</string>
            <key>CFBundleURLSchemes</key>
            <array>
                <string>{}</string>
            </array>
        </dict>
    </array>
</dict>
</plist>"#,
        scheme,
        exe_name,
        scheme
    );

    let plist_path = contents_path.join("Info.plist");
    let mut plist_file = fs::File::create(&plist_path).map_err(|e| format!("Failed to create Info.plist: {}", e))?;
    plist_file.write_all(plist_content.as_bytes()).map_err(|e| format!("Failed to write Info.plist: {}", e))?;

    // 注册 .app
    let result = Command::new("/System/Library/Frameworks/CoreServices.framework/Versions/A/Frameworks/LaunchServices.framework/Versions/A/Support/lsregister")
        .arg("-R")
        .arg("-f")
        .arg(&app_path)
        .output();

    match result {
        Ok(output) => {
            if output.status.success() {
                tracing::info!("Successfully registered {}:// URI scheme", scheme);
                // 不删除临时 .app，因为注册后系统会引用它
                Ok(())
            } else {
                let stderr = String::from_utf8_lossy(&output.stderr);
                Err(format!("lsregister failed: {}", stderr))
            }
        }
        Err(e) => Err(format!("Failed to run lsregister: {}", e))
    }
}

// ============================================================================
// Windows Implementation
// ============================================================================

#[cfg(target_os = "windows")]
fn is_registered_windows(scheme: &str) -> bool {
    use winreg::RegKey;
    use winreg::enums::*;

    let hkcr = RegKey::predef(HKEY_CLASSES_ROOT);
    hkcr.open_subkey(scheme).is_ok()
}

#[cfg(target_os = "windows")]
fn register_windows(scheme: &str, executable_path: &PathBuf) -> Result<(), String> {
    use winreg::RegKey;
    use winreg::enums::*;

    tracing::info!("Registering {}:// URI scheme on Windows...", scheme);

    let hkcr = RegKey::predef(HKEY_CLASSES_ROOT);

    // 创建 scheme key
    let (key, _) = hkcr.create_subkey(scheme)
        .map_err(|e| format!("Failed to create registry key: {}", e))?;

    // 设置默认值
    key.set_value("", &format!("URL: {} Protocol", scheme))
        .map_err(|e| format!("Failed to set registry value: {}", e))?;

    key.set_value("URL Protocol", &"")
        .map_err(|e| format!("Failed to set URL Protocol: {}", e))?;

    // 创建 shell\open\command
    let (cmd_key, _) = hkcr.create_subkey(format!("{}\\shell\\open\\command", scheme))
        .map_err(|e| format!("Failed to create command key: {}", e))?;

    let exe_path = executable_path.to_string_lossy();
    cmd_key.set_value("", &format!("\"{}\" \"%1\"", exe_path))
        .map_err(|e| format!("Failed to set command: {}", e))?;

    tracing::info!("Successfully registered {}:// URI scheme", scheme);
    Ok(())
}

// ============================================================================
// Linux Implementation
// ============================================================================

#[cfg(target_os = "linux")]
fn is_registered_linux(scheme: &str) -> bool {
    use std::process::Command;

    // 检查 xdg-mime query
    let result = Command::new("xdg-mime")
        .arg("query")
        .arg("default")
        .arg(format!("x-scheme-handler/{}", scheme))
        .output();

    if let Ok(output) = result {
        let handler = String::from_utf8_lossy(&output.stdout);
        !handler.trim().is_empty()
    } else {
        false
    }
}

#[cfg(target_os = "linux")]
fn register_linux(scheme: &str, executable_path: &PathBuf) -> Result<(), String> {
    use std::process::Command;
    use std::fs;
    use std::io::Write;

    tracing::info!("Registering {}:// URI scheme on Linux...", scheme);

    // 创建 .desktop 文件
    let desktop_dir = std::env::var("XDG_DATA_HOME")
        .map(|p| PathBuf::from(p).join("applications"))
        .unwrap_or_else(|_| {
            PathBuf::from(std::env::var("HOME").unwrap_or("~"))
                .join(".local/share/applications")
        });

    fs::create_dir_all(&desktop_dir).map_err(|e| format!("Failed to create applications dir: {}", e))?;

    let desktop_file = desktop_dir.join(format!("{}.desktop", scheme));
    let exe_path = executable_path.to_string_lossy();

    let desktop_content = format!(
        r#"[Desktop Entry]
Name=ArtifactTrace
Exec={} %u
Type=Application
MimeType=x-scheme-handler/{};
NoDisplay=true
"#,
        exe_path, scheme
    );

    let mut file = fs::File::create(&desktop_file).map_err(|e| format!("Failed to create .desktop: {}", e))?;
    file.write_all(desktop_content.as_bytes()).map_err(|e| format!("Failed to write .desktop: {}", e))?;

    // 注册 mime type
    let result = Command::new("xdg-mime")
        .arg("default")
        .arg(&desktop_file)
        .arg(format!("x-scheme-handler/{}", scheme))
        .output();

    match result {
        Ok(output) => {
            if output.status.success() {
                tracing::info!("Successfully registered {}:// URI scheme", scheme);
                Ok(())
            } else {
                let stderr = String::from_utf8_lossy(&output.stderr);
                Err(format!("xdg-mime failed: {}", stderr))
            }
        }
        Err(e) => Err(format!("Failed to run xdg-mime: {}", e))
    }
}

/// 处理 URI scheme 回调
/// 当程序被 URL 唤醒时，解析 URL 参数并处理 OAuth 回调
pub fn handle_uri_callback(uri: &str) -> Option<(String, String)> {
    // 解析 URI: at://opl.chat/auth/callback?code=xxx&iss=yyy
    tracing::info!("Handling URI callback: {}", uri);

    // 简单解析
    if !uri.starts_with("at://") {
        tracing::warn!("Invalid URI scheme: {}", uri);
        return None;
    }

    // 提取 host 和 path
    let rest = &uri[5..]; // 去掉 "at://"
    let parts: Vec<&str> = rest.splitn(2, '/').collect();

    if parts.len() < 2 {
        tracing::warn!("Invalid URI format: {}", uri);
        return None;
    }

    let host = parts[0];
    let path_and_query = parts[1];

    // 解析 query 参数
    let (path, query) = if path_and_query.contains('?') {
        let parts: Vec<&str> = path_and_query.splitn(2, '?').collect();
        (parts[0], parts[1])
    } else {
        (path_and_query, "")
    };

    tracing::info!("URI parsed: host={}, path={}, query={}", host, path, query);

    // 提取 code
    let code = extract_query_param(query, "code");

    if let Some(code) = code {
        Some((host.to_string(), code))
    } else {
        tracing::warn!("No code parameter found in URI");
        None
    }
}

fn extract_query_param(query: &str, param: &str) -> Option<String> {
    for pair in query.split('&') {
        let parts: Vec<&str> = pair.splitn(2, '=').collect();
        if parts.len() == 2 && parts[0] == param {
            return Some(parts[1].to_string());
        }
    }
    None
}