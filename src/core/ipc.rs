use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::config::settings::app_data_dir;

use super::commands::EngineTelemetry;
use super::types::{FitMode, GlobalSettings, WallpaperItem};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum IpcRequest {
    Ping,
    ShowUi,
    ApplyWallpaper {
        monitor_idx: usize,
        item: WallpaperItem,
    },
    StopMonitor {
        monitor_idx: usize,
    },
    UpdateParams {
        monitor_idx: usize,
        speed: f32,
        fit_mode: FitMode,
        loop_playback: bool,
        volume: f32,
    },
    SetGlobalPaused(bool),
    UpdatePowerSettings(GlobalSettings),
    GetStatus,
    ShutdownDaemon,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum IpcResponse {
    Ok,
    Status {
        telemetry: EngineTelemetry,
        is_global_paused: bool,
    },
}

pub fn port_file_path() -> PathBuf {
    app_data_dir().join("daemon.port")
}

pub fn write_port_file(port: u16) {
    let _ = fs::write(port_file_path(), port.to_string());
}

pub fn remove_port_file() {
    let _ = fs::remove_file(port_file_path());
}

pub fn send_request(port: u16, req: &IpcRequest) -> Result<IpcResponse, String> {
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(180))
        .map_err(|e| format!("IPC connect: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(350)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(350)));

    let line = serde_json::to_string(req).map_err(|e| format!("IPC serialize: {e}"))?;
    stream
        .write_all(line.as_bytes())
        .and_then(|_| stream.write_all(b"\n"))
        .map_err(|e| format!("IPC write: {e}"))?;

    let mut reader = BufReader::new(stream);
    let mut resp_line = String::new();
    reader
        .read_line(&mut resp_line)
        .map_err(|e| format!("IPC read: {e}"))?;
    serde_json::from_str(&resp_line).map_err(|e| format!("IPC parse: {e}"))
}

pub fn find_running_daemon_port() -> Option<u16> {
    let raw = fs::read_to_string(port_file_path()).ok()?;
    let port: u16 = raw.trim().parse().ok()?;
    match send_request(port, &IpcRequest::Ping) {
        Ok(IpcResponse::Ok) => Some(port),
        _ => None,
    }
}