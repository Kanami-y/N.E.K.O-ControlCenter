#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod desktop;
mod media_commands;
mod overlays;
mod platform;
mod service;
mod system;

use neko_control_center_core::ipc::{self, IpcListener};
use serde_json::json;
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

trait StartupWindow {
    fn minimize(&self) -> tauri::Result<()>;
}

impl StartupWindow for tauri::WebviewWindow {
    fn minimize(&self) -> tauri::Result<()> {
        tauri::WebviewWindow::minimize(self)
    }
}

fn apply_startup_visibility(window: &impl StartupWindow, start_minimized: bool) {
    if start_minimized {
        // A failed startup hide must not prevent the service from starting.
        let _ = window.minimize();
    }
}

fn route_ipc_request(
    request: &ipc::Request,
    show_main_window: impl FnOnce() -> ipc::Response,
    dispatch: impl FnOnce(&ipc::Request) -> ipc::Response,
) -> ipc::Response {
    if request.command == "show_main_window" {
        show_main_window()
    } else {
        dispatch(request)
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
            if let Some(window) = app.get_webview_window("main") {
                apply_startup_visibility(&window, service.start_minimized());
            }
            let overlay_store = overlays::open()?;
            service.set_overlay_backend(std::sync::Arc::new(overlays::Backend::new(
                overlay_store.clone(),
            )))?;
            app.manage(service.clone());
            let system = system::SystemService::platform();
            system.attach_app(app.handle().clone());
            let desktop = desktop::DesktopService::platform(system.clone())?;
            let media_app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                match media_commands::MediaService::connect().await {
                    Ok(media) => {
                        media_app.manage(media);
                    }
                    Err(error) => eprintln!("media service unavailable: {error}"),
                }
            });
            app.manage(system);
            app.manage(desktop.clone());
            app.manage(desktop.spawn_scheduler(service.clone()));
            let notification_system = app.state::<system::SystemService>().inner().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    let poll_system = notification_system.clone();
                    let _ = tauri::async_runtime::spawn_blocking(move || {
                        poll_system.poll_notifications()
                    })
                    .await;
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                }
            });
            let ipc_service = service.clone();
            let ipc_app = app.handle().clone();
            let listener = IpcListener::bind()?;
            std::thread::spawn(move || {
                ipc::serve(listener, move |request| {
                    route_ipc_request(
                        request,
                        || {
                            let app = ipc_app.clone();
                            let main_app = app.clone();
                            let _ = app.run_on_main_thread(move || focus_main_window(&main_app));
                            ipc::Response::success(json!({"shown": true}))
                        },
                        |request| ipc_service.dispatch(&request.command, request.value.clone()),
                    )
                });
            });
            build_tray(app.handle())?;
            app.manage(overlay_store);
            overlays::start(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() != "main" {
                    api.prevent_close();
                    if window.label() == overlays::windows::WIDGET_INPUT {
                        let _ = window
                            .state::<overlays::OverlayStore>()
                            .request_widget_input(None);
                    }
                    let _ = window.hide();
                    return;
                }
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
            overlays::commands::get_overlay_snapshot,
            overlays::commands::get_overlay_platform,
            overlays::commands::update_overlay_config,
            overlays::commands::set_overlay_visibility,
            overlays::commands::overlay_island_action,
            overlays::commands::show_overlay_banner,
            overlays::commands::create_widget_placement,
            overlays::commands::update_widget_placement,
            overlays::commands::delete_widget_placement,
            overlays::commands::refresh_overlay_monitors,
            overlays::commands::open_widget_input,
            overlays::commands::close_widget_input,
            overlays::commands::overlay_media_current,
            overlays::commands::overlay_media_control,
            overlays::commands::overlay_weather,
            overlays::commands::overlay_open_target,
            system::get_system_snapshot,
            system::get_battery_status,
            system::get_bluetooth_devices,
            system::connect_bluetooth_device,
            system::get_foreground_application,
            system::get_processes,
            system::post_local_notification,
            system::poll_local_notifications,
            system::get_recent_notifications,
            system::get_notification_access,
            system::read_notification_history,
            system::read_notification_verification_code,
            system::show_osd,
            desktop::list_reminders,
            desktop::schedule_reminder,
            desktop::parse_quick_reminder_command,
            desktop::schedule_quick_reminder,
            desktop::snooze_reminder,
            desktop::cancel_reminder,
            desktop::tick_reminders,
            desktop::sync_reminders,
            desktop::get_reminder_scheduler_status,
            desktop::set_sedentary_reminder,
            desktop::get_autostart_status,
            desktop::set_autostart,
            desktop::list_plugins,
            desktop::get_plugin_state,
            desktop::install_plugin,
            desktop::set_plugin_enabled,
            desktop::remove_plugin,
            desktop::list_recovery_points,
            desktop::create_recovery_point,
            desktop::rollback_recovery_point,
            media_commands::get_media_status,
            media_commands::list_media_sources,
            media_commands::get_current_media,
            media_commands::media_play,
            media_commands::media_pause,
            media_commands::media_next,
            media_commands::media_previous,
            media_commands::media_seek,
            media_commands::get_media_volume,
            media_commands::set_media_volume,
        ])
        .build(tauri::generate_context!("tauri.conf.json"))
        .map(|app| {
            app.run(|app_handle, event| {
                if let RunEvent::Exit = event {
                    let _ = app_handle.emit("app-exiting", ());
                }
            });
        });
    if let Err(error) = result {
        eprintln!("N.E.K.O 控制中心启动失败：{error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct TestWindow {
        minimized: std::cell::Cell<bool>,
    }

    impl StartupWindow for TestWindow {
        fn minimize(&self) -> tauri::Result<()> {
            self.minimized.set(true);
            Ok(())
        }
    }

    #[test]
    fn start_minimized_applies_only_when_enabled() {
        let enabled = TestWindow::default();
        apply_startup_visibility(&enabled, true);
        assert!(enabled.minimized.get());

        let disabled = TestWindow::default();
        apply_startup_visibility(&disabled, false);
        assert!(!disabled.minimized.get());
    }

    fn request(command: &str) -> ipc::Request {
        ipc::Request {
            version: ipc::IPC_VERSION,
            command: command.into(),
            value: serde_json::Value::Null,
        }
    }

    #[test]
    fn show_main_window_wakes_without_dispatching_a_service_command() {
        let mut woke = false;

        let response = route_ipc_request(
            &request("show_main_window"),
            || {
                woke = true;
                ipc::Response::success(json!({"shown": true}))
            },
            |_| panic!("show_main_window must not reach Service::dispatch"),
        );

        assert!(woke);
        assert_eq!(response, ipc::Response::success(json!({"shown": true})));
    }

    #[test]
    fn other_requests_keep_using_the_service_dispatcher() {
        let expected = ipc::Response::success(json!({"version": "test"}));
        let response = route_ipc_request(
            &request("get_state"),
            || panic!("get_state must not wake the main window"),
            |request| {
                assert_eq!(request.command, "get_state");
                expected.clone()
            },
        );

        assert_eq!(response, expected);
    }
}
