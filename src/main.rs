//! SolidCraft RPC: minimal Discord Rich Presence tray app for SolidCraft.
//!
//! SolidCraft plugins run in a Wasm sandbox without network/pipe access, so this
//! is a tiny external process: it reads the SolidCraft window title and talks to
//! Discord over its local IPC named pipe.

#![windows_subsystem = "windows"]

mod config;
mod presence;
mod ui;
mod updater;

use std::io::Write;

use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows_sys::Win32::System::Threading::CreateMutexW;

/// NUL-terminated UTF-16 for Win32 calls.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// `--check`: print what the app sees, without touching Discord. (GUI app: use the redirected
/// stdout if there is one, otherwise attach to the parent console.)
fn check() {
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
    config::load();
    let mut text = format!("config: {}\nclient id: {}\n", config::path_display(), config::get().client_id());
    match presence::find_solidcraft_title() {
        Some(t) => {
            let d = presence::parse_title(&t);
            text += &format!("title: {t:?} -> name: {:?}, unsaved: {}\n", d.name, d.unsaved);
        }
        None => text += "SolidCraft window not found\n",
    }
    if std::env::args().any(|a| a == "--check-updates") {
        let latest = updater::fetch_latest_tag();
        text += &format!("latest release: {:?} (this build: v{})
", latest, env!("CARGO_PKG_VERSION"));
    }
    let h = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    if !h.is_null() && h as isize != -1 {
        let _ = std::io::stdout().write_all(text.as_bytes());
    } else {
        unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
        if let Ok(mut out) = std::fs::OpenOptions::new().write(true).open("CONOUT$") {
            let _ = out.write_all(text.as_bytes());
        }
    }
}

fn main() {
    if std::env::args().any(|a| a == "--check") {
        check();
        return;
    }

    // Single instance.
    unsafe {
        CreateMutexW(std::ptr::null(), 0, wide("Local\\SolidCraftRPC").as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
    }

    config::load();
    let worker = std::thread::spawn(presence::run);
    std::thread::spawn(updater::auto_run);
    ui::run(worker);
}
