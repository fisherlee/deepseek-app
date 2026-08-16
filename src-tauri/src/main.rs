#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod server;

use std::sync::Mutex;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, State};

struct AppState {
    _config: Mutex<config::Config>,
}

#[tauri::command]
fn get_status(_state: State<'_, AppState>) -> server::Status {
    server::current_status()
}

#[tauri::command]
fn retry(app: AppHandle) {
    server::retry(app);
}

#[tauri::command]
fn open_logs(app: AppHandle) {
    server::open_logs(&app);
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    server::shutdown(&app);
    app.exit(0);
}

#[tauri::command]
fn open_settings(app: AppHandle) {
    show_settings(&app);
}

#[tauri::command]
fn get_update_info() -> server::UpdateInfo {
    server::update_info()
}

#[tauri::command]
async fn check_updates() -> Result<Vec<server::VersionInfo>, String> {
    server::check_updates_cmd().await
}

#[tauri::command]
async fn update_to(app: AppHandle, version: String) -> Result<(), String> {
    server::update_to_cmd(app, version).await
}

#[tauri::command]
async fn update_latest(app: AppHandle) -> Result<(), String> {
    server::update_latest_cmd(app).await
}

fn show_settings(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("settings") {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// 菜单栏（macOS 顶部 App 菜单）与托盘菜单共用的菜单事件处理
fn handle_menu(app: &AppHandle, id: &str) {
    match id {
        "toggle" => {
            if let Some(w) = app.get_webview_window("main") {
                if w.is_visible().unwrap_or(false) {
                    let _ = w.hide();
                } else {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
        }
        "update" => show_settings(app),
        "restart" => server::retry(app.clone()),
        "logs" => server::open_logs(app),
        "quit" => {
            server::shutdown(app);
            app.exit(0);
        }
        _ => {}
    }
}

/// 创建 macOS 顶部菜单栏（App 菜单）：检查更新 / 服务 / 退出
///
/// 注意：macOS 菜单栏只渲染顶级 Submenu，直接放入 Menu 的 MenuItem 不会显示
/// （Tauri v2 文档：macOS: Only `Submenu` can be added to the menu）。
fn setup_app_menu(app: &AppHandle) -> tauri::Result<()> {
    let update = MenuItem::with_id(app, "update", "检查更新…", true, Some("CmdOrCtrl+,"))?;
    let toggle = MenuItem::with_id(app, "toggle", "显示/隐藏窗口", true, None::<&str>)?;
    let restart = MenuItem::with_id(app, "restart", "重启服务", true, None::<&str>)?;
    let logs = MenuItem::with_id(app, "logs", "打开日志目录", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, Some("CmdOrCtrl+Q"))?;

    // 第一个子菜单即 macOS 的 App 菜单（显示 App 名称）
    let app_menu = Submenu::with_items(
        app,
        "DeepSeek Harness",
        true,
        &[&update, &PredefinedMenuItem::separator(app)?, &quit],
    )?;
    // 标准「编辑」菜单：没有它，WebView 里的 ⌘C/⌘V/⌘X/⌘A 等快捷键不生效
    let edit_menu = Submenu::with_items(
        app,
        "编辑",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    let service_menu = Submenu::with_items(app, "服务", true, &[&toggle, &restart, &logs])?;

    let menu = Menu::with_items(app, &[&app_menu, &edit_menu, &service_menu])?;
    app.set_menu(menu)?;
    Ok(())
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let toggle = MenuItem::with_id(app, "toggle", "显示/隐藏窗口", true, None::<&str>)?;
    let update = MenuItem::with_id(app, "update", "检查更新…", true, None::<&str>)?;
    let restart = MenuItem::with_id(app, "restart", "重启服务", true, None::<&str>)?;
    let logs = MenuItem::with_id(app, "logs", "打开日志目录", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&toggle, &update, &restart, &logs, &quit])?;

    let builder = TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().unwrap().clone())
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| handle_menu(app, event.id.as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
        });

    builder.build(app)?;
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .manage(AppState {
            _config: Mutex::new(config::Config::default()),
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            retry,
            open_logs,
            quit_app,
            open_settings,
            get_update_info,
            check_updates,
            update_to,
            update_latest
        ])
        .on_menu_event(|app, event| handle_menu(app, event.id().as_ref()))
        .setup(|app| {
            setup_app_menu(app.handle())?;
            setup_tray(app.handle())?;
            let handle = app.handle().clone();
            server::spawn_update_watcher(handle.clone());
            std::thread::spawn(move || server::run(handle));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { .. } = event {
                server::shutdown(app);
            }
        });
}
