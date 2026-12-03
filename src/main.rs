//! SolidCraft RPC: minimal Discord Rich Presence tray app for SolidCraft.
//!
//! SolidCraft plugins run in a Wasm sandbox without network/pipe access, so this
//! is a tiny external process: it reads the SolidCraft window title and talks to
//! Discord over its local IPC named pipe.

#![windows_subsystem = "windows"]

mod config;
mod presence;
mod ui;

use std::io::Write;

use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows_sys::Win32::System::Threading::CreateMutexW;

/// NUL-terminated UTF-16 for Win32 calls.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// `--check`: print what the app sees, without touching Discord. (GUI app, so attach to the parent console.)
fn check() {
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    let Ok(mut out) = std::fs::OpenOptions::new().write(true).open("CONOUT$") else { return };
    config::load();
    let _ = writeln!(out, "client id: {}", config::get().client_id());
    match presence::find_solidcraft_title() {
        Some(t) => {
            let d = presence::parse_title(&t);
            let _ = writeln!(out, "title: {t:?} -> name: {:?}, unsaved: {}", d.name, d.unsaved);
        }
        None => {
            let _ = writeln!(out, "SolidCraft window not found");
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
    ui::run(worker);
}
