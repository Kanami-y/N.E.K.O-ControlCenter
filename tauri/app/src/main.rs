#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod service;

use neko_control_center_core::ipc::{self, IpcListener};
use service::Service;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};

fn focus_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "显示控制中心", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出 N.E.K.O", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;
    let mut builder = TrayIconBuilder::with_id("neko-control-center")
        .tooltip("N.E.K.O 控制中心")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => focus_main_window(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let tauri::tray::TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                focus_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder.build(app)?;
    Ok(())
}

fn main() {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            focus_main_window(app);
        }))
        .setup(|app| {
            let service = Service::open()?;
            app.manage(service.clone());
            let ipc_service = service.clone();
            let listener = IpcListener::bind()?;
            std::thread::spawn(move || {
                ipc::serve(listener, move |request| {
                    ipc_service.dispatch(&request.command, request.value.clone())
                });
            });
            build_tray(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if !window.state::<Service>().close_to_tray() {
                    window.app_handle().exit(0);
                    return;
                }
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::get_settings,
            commands::update_settings,
            commands::list_todos,
            commands::create_todo,
            commands::update_todo,
            commands::toggle_todo,
            commands::delete_todo,
            commands::focus_start,
            commands::focus_pause,
            commands::focus_resume,
            commands::focus_stop,
            commands::focus_tick,
            commands::focus_dismiss,
            commands::get_history,
            commands::get_capabilities,
            commands::get_service_capabilities,
            commands::get_widget_catalog,
            commands::get_quota_catalog,
            commands::get_media_capabilities,
            commands::set_module,
            commands::export_settings,
            commands::import_settings,
            commands::open_data_directory,
            commands::check_updates,
            commands::download_update,
            commands::get_version,
            commands::list_lyrics,
            commands::read_lyrics,
        ])
        .build(tauri::generate_context!("tauri.conf.json"))
        .and_then(|app| {
            app.run(|app_handle, event| {
                if let RunEvent::Exit = event {
                    let _ = app_handle.emit("app-exiting", ());
                }
            });
            Ok(())
        });
    if let Err(error) = result {
        eprintln!("N.E.K.O 控制中心启动失败：{error}");
        std::process::exit(1);
    }
}
