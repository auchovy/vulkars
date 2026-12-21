// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 Luo Tiansheng

//! 桌面客户端托管的本地 `vulkars-server` 子进程。
//!
//! 默认连接到本机 `127.0.0.1:4096`：端口已有服务监听时直接复用；
//! 否则拉起与当前可执行文件同目录的 `vulkars-server`，等待端口就绪后返回地址。
//! `VULKARS_SERVER_URL` 显式覆盖时不做托管；退出时关闭由本进程拉起的子进程。

use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// 默认连接本机 `server` 的地址。
pub const DEFAULT_SERVER_URL: &str = "http://127.0.0.1:4096";

/// 与 `server` 默认配置一致的监听端口。
const DEFAULT_PORT: u16 = 4096;
/// 子进程从启动到监听端口的最大等待时间。
const READY_TIMEOUT: Duration = Duration::from_secs(10);
/// 单次端口探测的超时时间。
const PROBE_TIMEOUT: Duration = Duration::from_millis(250);
/// 端口就绪轮询间隔。
const POLL_INTERVAL: Duration = Duration::from_millis(100);

static SERVER_URL: OnceLock<String> = OnceLock::new();
static CHILD: Mutex<Option<Child>> = Mutex::new(None);

/// 后端连接的服务器地址：环境变量覆盖优先，其次是已托管的本地服务，最后回退默认地址。
pub fn server_url() -> String {
    if let Some(url) = env_url() {
        return url;
    }
    SERVER_URL
        .get()
        .cloned()
        .unwrap_or_else(default_url)
}

/// 确保本地 `vulkars-server` 可用，返回后端应连接的地址；重复调用只托管一次。
pub fn ensure_started() -> String {
    if let Some(url) = env_url() {
        return url;
    }
    SERVER_URL.get_or_init(start_managed).clone()
}

/// 关闭由本进程拉起的服务子进程；重复调用安全，外部已有服务不会被关闭。
pub fn shutdown() {
    let child = CHILD.lock().ok().and_then(|mut slot| slot.take());
    if let Some(mut child) = child {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn start_managed() -> String {
    let port = configured_port();
    if port_ready(port) {
        return default_url();
    }
    let Some(binary) = find_server_binary() else {
        return default_url();
    };
    let Ok(child) = Command::new(&binary)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return default_url();
    };
    if let Ok(mut slot) = CHILD.lock() {
        *slot = Some(child);
    }
    let deadline = Instant::now() + READY_TIMEOUT;
    while Instant::now() < deadline {
        if let Ok(mut slot) = CHILD.lock() {
            if let Some(child) = slot.as_mut() {
                if matches!(child.try_wait(), Ok(Some(_))) {
                    *slot = None;
                    break;
                }
            }
        }
        if port_ready(port) {
            break;
        }
        std::thread::sleep(POLL_INTERVAL);
    }
    default_url()
}

fn default_url() -> String {
    format!("http://127.0.0.1:{}", configured_port())
}

fn configured_port() -> u16 {
    std::env::var("VULKARS_PORT")
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(DEFAULT_PORT)
}

fn env_url() -> Option<String> {
    std::env::var("VULKARS_SERVER_URL")
        .ok()
        .filter(|value| !value.trim().is_empty())
}

fn port_ready(port: u16) -> bool {
    let Ok(address) = format!("127.0.0.1:{port}").parse::<SocketAddr>() else {
        return false;
    };
    TcpStream::connect_timeout(&address, PROBE_TIMEOUT).is_ok()
}

fn find_server_binary() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("VULKARS_SERVER_BIN") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    let name = if cfg!(windows) {
        "vulkars-server.exe"
    } else {
        "vulkars-server"
    };
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let local = dir.join(name);
    if local.is_file() {
        return Some(local);
    }
    // macOS 应用包：可执行文件在 Contents/MacOS，服务位于 Contents/Resources。
    let resources = dir.join("../Resources").join(name);
    if resources.is_file() {
        return Some(resources);
    }
    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}
