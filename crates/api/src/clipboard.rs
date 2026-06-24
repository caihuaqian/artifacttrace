//! 系统剪贴板写入（跨平台）
//!
//! 目的：把"文件引用"写入系统剪贴板，使 Finder/微信/资源管理器
//! 能 ⌘V/Ctrl+V 直接粘贴出文件本身。
//!
//! 设计取舍：浏览器 navigator.clipboard 只能写文本/图片，写不了文件引用，
//! 必须由本地后端进程写入。这里**不引原生 FFI 依赖**（objc2/arboard 等），
//! 而是调用各平台自带的脚本命令：
//! - macOS：`osascript` 写 `POSIX file ... as alias`（Finder 可粘贴）
//! - Windows：`powershell Set-Clipboard -LiteralPath`
//! - Linux/其它：返回 Err，由调用方退化为文本路径
//!
//! 文本写入（退化用）：
//! - macOS：`pbcopy`；Windows：`Set-Clipboard -Value`；Linux：Err

use std::process::Stdio;

/// 把若干绝对路径作为"文件引用"写入系统剪贴板。
///
/// 成功返回写入的文件数量；失败返回带 message 的 Err（调用方可退化为文本路径）。
pub fn copy_files_to_clipboard(paths: &[String]) -> Result<usize, String> {
    #[cfg(target_os = "macos")]
    {
        return copy_macos(paths);
    }
    #[cfg(target_os = "windows")]
    {
        return copy_windows(paths);
    }
    #[cfg(target_os = "linux")]
    {
        let _ = paths;
        return Err("Linux clipboard file-ref not configured (fallback to text)".to_string());
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = paths;
        return Err("clipboard: unsupported platform".to_string());
    }
}

/// 把文本写入系统剪贴板（文件引用写入失败时的退化手段）。
pub fn copy_text(text: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use std::io::Write;
        let mut child = std::process::Command::new("pbcopy")
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("pbcopy spawn failed: {}", e))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let status = child.wait().map_err(|e| format!("pbcopy wait failed: {}", e))?;
        if status.success() {
            Ok(())
        } else {
            Err("pbcopy returned non-zero".to_string())
        }
    }
    #[cfg(target_os = "windows")]
    {
        let esc = text.replace('\'', "''");
        let cmd = format!("Set-Clipboard -Value '{}'", esc);
        let out = std::process::Command::new("powershell")
            .arg("-NoProfile")
            .arg("-Command")
            .arg(&cmd)
            .output()
            .map_err(|e| format!("powershell spawn failed: {}", e))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!(
                "powershell failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ))
        }
    }
    #[cfg(target_os = "linux")]
    {
        let _ = text;
        Err("Linux text clipboard not configured".to_string())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = text;
        Err("clipboard: unsupported platform".to_string())
    }
}

#[cfg(target_os = "macos")]
fn copy_macos(paths: &[String]) -> Result<usize, String> {
    if paths.is_empty() {
        return Err("no paths".to_string());
    }
    // 转义每个路径为 AppleScript 字符串字面量，组成 AppleScript 列表 {"a","b"}
    let quoted: Vec<String> = paths
        .iter()
        .map(|p| format!("\"{}\"", p.replace('\\', "\\\\").replace('"', "\\\"")))
        .collect();
    let paths_list = format!("{{{}}}", quoted.join(", "));

    // 用 NSPasteboard 的 writeObjects: 写 NSURL —— 这会产出 public.file-url / public.url 等
    // flavor，Finder/微信/邮件等现代 app 都读 public.file-url。
    // （注意：不要用 AppleScript 的 "POSIX file ... as alias"，它只产出 alias flavor，
    //  很多 app 读不到，导致粘贴不出来。）
    // 额外补一个旧版 NSFilenamesPboardType 提升老应用兼容性。
    let script = format!(
        r#"use framework "Foundation"
use framework "AppKit"
set thePaths to {paths_list}
set urlList to {{}}
repeat with aPath in thePaths
    set end of urlList to (current application's NSURL's fileURLWithPath:aPath)
end repeat
set urlArray to current application's NSArray's arrayWithArray:urlList
set pb to current application's NSPasteboard's generalPasteboard()
pb's clearContents()
pb's writeObjects:urlArray
pb's addTypes:{{"NSFilenamesPboardType"}} owner:(missing value)
pb's setPropertyList:(current application's NSArray's arrayWithArray:thePaths) forType:"NSFilenamesPboardType"
return "ok""#
    );

    tracing::debug!("[clipboard/macos] osascript writeObjects ({} file(s))", paths.len());
    let out = std::process::Command::new("osascript")
        .arg("-l")
        .arg("AppleScript")
        .arg("-e")
        .arg(&script)
        .output()
        .map_err(|e| format!("osascript spawn failed: {}", e))?;
    if out.status.success() {
        Ok(paths.len())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr);
        Err(format!("osascript failed: {}", stderr.trim()))
    }
}

#[cfg(target_os = "windows")]
fn copy_windows(paths: &[String]) -> Result<usize, String> {
    if paths.is_empty() {
        return Err("no paths".to_string());
    }
    // PowerShell 单引号转义：' -> ''
    let items: Vec<String> = paths
        .iter()
        .map(|p| format!("'{}'", p.replace('\'', "''")))
        .collect();
    let cmd = format!("Set-Clipboard -LiteralPath {}", items.join(","));
    let out = std::process::Command::new("powershell")
        .arg("-NoProfile")
        .arg("-Command")
        .arg(&cmd)
        .output()
        .map_err(|e| format!("powershell spawn failed: {}", e))?;
    if out.status.success() {
        Ok(paths.len())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr);
        Err(format!("powershell failed: {}", stderr.trim()))
    }
}

// ============================================================================
// 从剪贴板读取（用于"粘贴文件"）
// ============================================================================

/// 从系统剪贴板读取文件引用，返回绝对路径列表（可能含目录）。
///
/// 剪贴板没有文件引用时返回空 Vec（不报错），由调用方决定是否退化为读图片。
pub fn read_files_from_clipboard() -> Result<Vec<String>, String> {
    #[cfg(target_os = "macos")]
    {
        return read_files_macos();
    }
    #[cfg(target_os = "windows")]
    {
        return read_files_windows();
    }
    #[cfg(target_os = "linux")]
    {
        return Ok(Vec::new());
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        return Ok(Vec::new());
    }
}

/// 如果系统剪贴板里有图片，则把它写为 PNG 到 `dest_png_abs`；返回是否确实写入了图片。
///
/// 无图片返回 `Ok(false)`，不报错。
pub fn write_image_to_file(dest_png_abs: &str) -> Result<bool, String> {
    #[cfg(target_os = "macos")]
    {
        return write_image_macos(dest_png_abs);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = dest_png_abs;
        Ok(false)
    }
}

#[cfg(target_os = "macos")]
fn read_files_macos() -> Result<Vec<String>, String> {
    // NSPasteboard readObjectsForClasses: 限定 NSURL，读取剪贴板里的文件 URL
    let script = r#"use framework "Foundation"
use framework "AppKit"
set pb to current application's NSPasteboard's generalPasteboard()
set urlClass to current application's NSArray's arrayWithObject:(current application's NSURL's |class|())
set urlArray to pb's readObjectsForClasses:urlClass options:(missing value)
if urlArray = missing value then return ""
if (urlArray's |count|()) = 0 then return ""
set paths to {}
repeat with u in urlArray
    set end of paths to (u's |path|() as text)
end repeat
set {oldTID, AppleScript's text item delimiters} to {AppleScript's text item delimiters, return}
set joined to paths as text
set AppleScript's text item delimiters to oldTID
return joined"#;
    let out = std::process::Command::new("osascript")
        .arg("-l")
        .arg("AppleScript")
        .arg("-e")
        .arg(script)
        .output()
        .map_err(|e| format!("osascript spawn failed: {}", e))?;
    if !out.status.success() {
        tracing::warn!(
            "[clipboard/macos] read files failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
        return Ok(Vec::new());
    }
    let s = String::from_utf8_lossy(&out.stdout);
    let paths: Vec<String> = s
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    tracing::debug!("[clipboard/macos] read {} file(s) from clipboard", paths.len());
    Ok(paths)
}

#[cfg(target_os = "macos")]
fn write_image_macos(dest_png_abs: &str) -> Result<bool, String> {
    // 读 NSImage → TIFFRepresentation → NSBitmapImageRep → PNG → 写文件
    let dest_escaped = dest_png_abs.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!(
        r#"use framework "Foundation"
use framework "AppKit"
set pb to current application's NSPasteboard's generalPasteboard()
set imgClass to current application's NSArray's arrayWithObject:(current application's NSImage's |class|())
set imgs to pb's readObjectsForClasses:imgClass options:(missing value)
if imgs = missing value then return "NO_IMAGE"
if (imgs's |count|()) = 0 then return "NO_IMAGE"
set img to imgs's objectAtIndex:0
set tiffData to img's TIFFRepresentation()
set rep to current application's NSBitmapImageRep's imageRepWithData:tiffData
set pngData to rep's representationUsingType:(current application's NSPNGFileType) |properties|:(missing value)
pngData's writeToFile:"{dest}" atomically:true
return "ok""#,
        dest = dest_escaped
    );
    let out = std::process::Command::new("osascript")
        .arg("-l")
        .arg("AppleScript")
        .arg("-e")
        .arg(&script)
        .output()
        .map_err(|e| format!("osascript spawn failed: {}", e))?;
    if !out.status.success() {
        // 无图时 readObjectsForClasses 返回空数组（脚本返回 NO_IMAGE，退出码 0）；此处非零视为错误
        return Err(format!(
            "osascript image read failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok(s == "ok")
}

#[cfg(target_os = "windows")]
fn read_files_windows() -> Result<Vec<String>, String> {
    let out = std::process::Command::new("powershell")
        .arg("-NoProfile")
        .arg("-Command")
        .arg("Get-Clipboard -Format FileDropList")
        .output()
        .map_err(|e| format!("powershell spawn failed: {}", e))?;
    if !out.status.success() {
        return Ok(Vec::new());
    }
    let s = String::from_utf8_lossy(&out.stdout);
    Ok(s.lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect())
}
