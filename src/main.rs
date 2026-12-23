#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod core;
mod engines;
mod library;
mod platform;
mod render;
mod ui;

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use eframe::egui_wgpu::wgpu;
use eframe::{egui, egui_wgpu};

use crate::config::settings;
use crate::core::commands::EngineCommand;
use crate::core::ipc::{self, IpcRequest, IpcResponse};
use crate::core::manager::EngineManager;
use crate::core::types::GlobalSettings;
use crate::platform::monitors::{MonitorRect, detect_monitors};
use crate::platform::tray::{self, AppTray, TrayAction};
use crate::platform::windows::DesktopWindow;

const UI_WINDOW_TITLE: &str = "AuraPaper — Live Wallpaper Engine";

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();

    if let Some(pos) = args.iter().position(|a| a == "--ui") {
        let port = args
            .get(pos + 1)
            .and_then(|s| s.parse::<u16>().ok())
            .or_else(ipc::find_running_daemon_port)
            .unwrap_or(0);
        return run_ui_mode(port);
    }

    let start_minimized = args.iter().any(|a| a == "--minimized");

    if let Some(port) = ipc::find_running_daemon_port() {
        if !start_minimized {
            let _ = ipc::send_request(port, &IpcRequest::ShowUi);
        }
        return Ok(());
    }

    run_daemon_mode(start_minimized);
    Ok(())
}

fn spawn_ui_process(port: u16) -> Option<Child> {
    let exe = std::env::current_exe().ok()?;
    Command::new(exe)
        .args(["--ui", &port.to_string()])
        .spawn()
        .ok()
}

fn show_or_spawn_ui(ui_child: &mut Option<Child>, port: u16) {
    if let Some(child) = ui_child.as_mut() {
        match child.try_wait() {
            Ok(None) => {
                if !tray::bring_window_to_front_by_title(UI_WINDOW_TITLE) {
                    *ui_child = spawn_ui_process(port);
                }
                return;
            }
            _ => {
                *ui_child = None;
            }
        }
    }
    *ui_child = spawn_ui_process(port);
}

fn run_daemon_mode(start_minimized: bool) {
    let detected = detect_monitors();
    let monitors: Vec<_> = detected.iter().map(|(m, _)| m.clone()).collect();
    let rects: Vec<MonitorRect> = detected.iter().map(|(_, r)| *r).collect();

    let saved = settings::load_state();
    let settings = saved
        .as_ref()
        .map(|s| s.settings.clone())
        .unwrap_or_else(GlobalSettings::default);

    let engine = EngineManager::start(rects, settings);

    if let Some(s) = saved {
        for (mon_idx, mon) in monitors.iter().enumerate() {
            if let Some(&wall_id) = s.monitor_assignments.get(&mon.id) {
                if let Some(item) = s.wallpapers.iter().find(|w| w.id == wall_id).cloned() {
                    engine.send(EngineCommand::ApplyWallpaper {
                        monitor_idx: mon_idx,
                        item,
                    });
                }
            }
        }
    }

    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => {
            let _ = l.set_nonblocking(true);
            l
        }
        Err(_) => return,
    };

    let port = match listener.local_addr() {
        Ok(addr) => addr.port(),
        Err(_) => return,
    };
    ipc::write_port_file(port);

    let tray = AppTray::create().ok();
    let mut ui_child: Option<Child> = if start_minimized {
        None
    } else {
        spawn_ui_process(port)
    };

    let mut manual_paused = false;
    platform::trim_process_memory();

    loop {
        DesktopWindow::pump_messages();

        if let Some(child) = ui_child.as_mut() {
            if matches!(child.try_wait(), Ok(Some(_)) | Err(_)) {
                ui_child = None;
                platform::trim_process_memory();
            }
        }

        if let Some(t) = &tray {
            for action in t.poll_events() {
                match action {
                    TrayAction::ShowWindow => show_or_spawn_ui(&mut ui_child, port),
                    TrayAction::TogglePause => {
                        manual_paused = !manual_paused;
                        engine.send(EngineCommand::SetGlobalPaused(manual_paused));
                        t.set_paused_label(manual_paused);
                    }
                    TrayAction::Quit => {
                        if let Some(mut c) = ui_child.take() {
                            let _ = c.kill();
                            let _ = c.wait();
                        }
                        ipc::remove_port_file();
                        return;
                    }
                }
            }
        }

        let mut should_exit = false;
        while let Ok((stream, _)) = listener.accept() {
            if handle_ipc_connection(
                stream,
                &engine,
                &tray,
                &mut ui_child,
                port,
                &mut manual_paused,
            ) {
                should_exit = true;
                break;
            }
        }

        if should_exit {
            break;
        }

        thread::sleep(Duration::from_millis(60));
    }

    if let Some(mut c) = ui_child.take() {
        let _ = c.kill();
        let _ = c.wait();
    }
    ipc::remove_port_file();
}

fn handle_ipc_connection(
    stream: TcpStream,
    engine: &EngineManager,
    tray: &Option<AppTray>,
    ui_child: &mut Option<Child>,
    port: u16,
    manual_paused: &mut bool,
) -> bool {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(200)));

    let Ok(mut write_stream) = stream.try_clone() else {
        return false;
    };
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return false;
    }

    let Ok(req) = serde_json::from_str::<IpcRequest>(&line) else {
        return false;
    };

    let mut shutdown = false;
    let resp = match req {
        IpcRequest::Ping => IpcResponse::Ok,
        IpcRequest::ShowUi => {
            show_or_spawn_ui(ui_child, port);
            IpcResponse::Ok
        }
        IpcRequest::ApplyWallpaper { monitor_idx, item } => {
            engine.send(EngineCommand::ApplyWallpaper { monitor_idx, item });
            IpcResponse::Ok
        }
        IpcRequest::StopMonitor { monitor_idx } => {
            engine.send(EngineCommand::StopMonitor { monitor_idx });
            IpcResponse::Ok
        }
        IpcRequest::UpdateParams {
            monitor_idx,
            speed,
            fit_mode,
            loop_playback,
            volume,
        } => {
            engine.send(EngineCommand::UpdateParams {
                monitor_idx,
                speed,
                fit_mode,
                loop_playback,
                volume,
            });
            IpcResponse::Ok
        }
        IpcRequest::SetGlobalPaused(paused) => {
            *manual_paused = paused;
            engine.send(EngineCommand::SetGlobalPaused(paused));
            if let Some(t) = tray {
                t.set_paused_label(paused);
            }
            IpcResponse::Ok
        }
        IpcRequest::UpdatePowerSettings(s) => {
            engine.send(EngineCommand::UpdatePowerSettings(s));
            IpcResponse::Ok
        }
        IpcRequest::GetStatus => IpcResponse::Status {
            telemetry: engine.telemetry(),
            is_global_paused: *manual_paused,
        },
        IpcRequest::ShutdownDaemon => {
            shutdown = true;
            IpcResponse::Ok
        }
    };

    if let Ok(out) = serde_json::to_string(&resp) {
        let _ = write_stream.write_all(out.as_bytes());
        let _ = write_stream.write_all(b"\n");
    }

    shutdown
}

fn run_ui_mode(daemon_port: u16) -> eframe::Result {
    let mut wgpu_options = egui_wgpu::WgpuConfiguration::default();
    if let egui_wgpu::WgpuSetup::CreateNew(ref mut setup) = wgpu_options.wgpu_setup {
        setup.power_preference = wgpu::PowerPreference::LowPower;
        setup.device_descriptor = Arc::new(|adapter| {
            let base_limits = if adapter.get_info().backend == wgpu::Backend::Gl {
                wgpu::Limits::downlevel_webgl2_defaults()
            } else {
                wgpu::Limits::default()
            };
            wgpu::DeviceDescriptor {
                required_limits: base_limits,
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                ..Default::default()
            }
        });
    }

    let options = eframe::NativeOptions {
        wgpu_options,
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1240.0, 780.0])
            .with_min_inner_size([920.0, 580.0])
            .with_icon(Arc::new(egui::IconData {
                rgba: tray::render_app_icon_rgba(64),
                width: 64,
                height: 64,
            }))
            .with_title(UI_WINDOW_TITLE),
        ..Default::default()
    };

    eframe::run_native(
        "AuraPaper",
        options,
        Box::new(move |cc| Ok(Box::new(ui::WallpaperApp::new(cc, daemon_port)))),
    )
}