// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::Emitter;
use tauri_plugin_deep_link::DeepLinkExt;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_deep_link::init())
        .setup(|app| {
            // Debug 模式添加日志插件
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }

            // macOS 激活策略
            #[cfg(target_os = "macos")]
            {
                app.set_activation_policy(tauri::ActivationPolicy::Regular);
            }

            // 获取 deep-link 插件实例，监听 URL 打开事件
            let handle = app.handle().clone();
            app.deep_link().on_open_url(|event: tauri_plugin_deep_link::OpenUrlEvent| {
                let urls = event.urls();
                log::info!("Received deep-link URLs: {:?}", urls);
                // 发送到前端处理 OAuth
                for url in urls.iter() {
                    let _ = handle.emit("oauth-callback", url.to_string());
                }
            });

            // 检查启动时是否有 deep link
            if let Ok(Some(urls)) = app.deep_link().get_current() {
                log::info!("App started with deep-link: {:?}", urls);
                for url in urls.iter() {
                    let _ = handle.emit("oauth-callback", url.to_string());
                }
            }

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while running tauri application");
}