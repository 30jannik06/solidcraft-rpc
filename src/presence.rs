//! Finds the SolidCraft window and mirrors its state to Discord over the local IPC pipe.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, IsWindowVisible};

use crate::config;

/// Name of the large image asset uploaded in the Discord Developer Portal.
const LARGE_IMAGE: &str = "solidcraft-rpc-logo";
const APP_NAME: &str = "SolidCraft";
const POLL_MS: u64 = 5000;
const SLICE_MS: u64 = 200;

/// Set when settings changed, so the worker reacts immediately.
pub static DIRTY: AtomicBool = AtomicBool::new(false);
/// Set to stop the worker (it clears the presence first).
pub static QUIT: AtomicBool = AtomicBool::new(false);
/// One-line status for the tray menu.
static STATUS: Mutex<String> = Mutex::new(String::new());

pub fn status() -> String {
    STATUS.lock().unwrap().clone()
}

fn set_status(s: &str) {
    let mut g = STATUS.lock().unwrap();
    if *g != s {
        *g = s.to_string();
    }
}

// ---------------------------------------------------------------- window title

/// Strips `<sep> SolidCraft` (sep: hyphen, en dash or em dash) from a window title.
fn strip_app_suffix(title: &str) -> Option<&str> {
    let rest = title.strip_suffix(APP_NAME)?.trim_end();
    let rest = rest.strip_suffix(|c| c == '-' || c == '\u{2013}' || c == '\u{2014}')?;
    Some(rest.trim_end())
}

unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if IsWindowVisible(hwnd) == 0 {
        return 1;
    }
    let mut buf = [0u16; 512];
    let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if n > 0 {
        let title = String::from_utf16_lossy(&buf[..n as usize]);
        if strip_app_suffix(&title).is_some() {
            *(lparam as *mut Option<String>) = Some(title);
            return 0; // stop
        }
    }
    1
}

pub fn find_solidcraft_title() -> Option<String> {
    let mut found: Option<String> = None;
    unsafe {
        EnumWindows(Some(enum_proc), &mut found as *mut _ as LPARAM);
    }
    found
}

#[derive(PartialEq, Clone)]
pub struct Doc {
    pub name: String,
    pub unsaved: bool,
}

pub fn parse_title(title: &str) -> Doc {
    let mut name = strip_app_suffix(title).unwrap_or(title).trim();
    let mut unsaved = false;
    if let Some(n) = name.strip_suffix('*') {
        name = n.trim_end();
        unsaved = true;
    }
    // Localised "untitled" placeholders.
    let lower = name.to_lowercase();
    let name = if lower == "ohne titel" || lower == "untitled" {
        "a new design".to_string()
    } else {
        name.to_string()
    };
    Doc { name, unsaved }
}

// ------------------------------------------------------------------ Discord IPC

struct Discord {
    pipe: File,
}

fn json_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl Discord {
    fn connect(client_id: &str) -> std::io::Result<Self> {
        let mut last = None;
        for i in 0..10 {
            let path = format!(r"\\.\pipe\discord-ipc-{i}");
            match OpenOptions::new().read(true).write(true).open(&path) {
                Ok(pipe) => {
                    let mut d = Discord { pipe };
                    d.send(0, &format!(r#"{{"v":1,"client_id":"{}"}}"#, json_escape(client_id)))?;
                    d.read_frame()?; // READY
                    return Ok(d);
                }
                Err(e) => last = Some(e),
            }
        }
        Err(last.unwrap())
    }

    fn send(&mut self, op: u32, json: &str) -> std::io::Result<()> {
        let mut frame = Vec::with_capacity(8 + json.len());
        frame.extend_from_slice(&op.to_le_bytes());
        frame.extend_from_slice(&(json.len() as u32).to_le_bytes());
        frame.extend_from_slice(json.as_bytes());
        self.pipe.write_all(&frame)
    }

    fn read_frame(&mut self) -> std::io::Result<String> {
        let mut head = [0u8; 8];
        self.pipe.read_exact(&mut head)?;
        let len = u32::from_le_bytes(head[4..8].try_into().unwrap()) as usize;
        let mut body = vec![0u8; len.min(1 << 20)];
        self.pipe.read_exact(&mut body)?;
        Ok(String::from_utf8_lossy(&body).into_owned())
    }

    fn set_activity(&mut self, activity: Option<&str>) -> std::io::Result<()> {
        let msg = format!(
            r#"{{"cmd":"SET_ACTIVITY","args":{{"pid":{},"activity":{}}},"nonce":"{}"}}"#,
            std::process::id(),
            activity.unwrap_or("null"),
            now_secs() * 1000 + (std::process::id() as u64 % 1000)
        );
        self.send(1, &msg)?;
        let resp = self.read_frame()?;
        if resp.contains(r#""evt":"ERROR""#) {
            return Err(std::io::Error::new(std::io::ErrorKind::Other, resp));
        }
        Ok(())
    }
}

fn activity_json(doc: &Doc, start: u64) -> String {
    let details = format!("Editing {}", doc.name);
    let state = if doc.unsaved { "Unsaved changes" } else { "Parametric 3D CAD" };
    format!(
        r#"{{"details":"{}","state":"{}","timestamps":{{"start":{}}},"assets":{{"large_image":"{}","large_text":"SolidCraft"}}}}"#,
        json_escape(&details),
        state,
        start,
        LARGE_IMAGE
    )
}

// ----------------------------------------------------------------------- worker

fn wait() {
    let mut waited = 0;
    while waited < POLL_MS && !DIRTY.load(Ordering::Relaxed) && !QUIT.load(Ordering::Relaxed) {
        sleep(Duration::from_millis(SLICE_MS));
        waited += SLICE_MS;
    }
}

pub fn run() {
    let mut discord: Option<Discord> = None;
    let mut cur_id = String::new();
    let mut shown: Option<Doc> = None; // what Discord currently displays
    let mut started: u64 = 0;

    loop {
        if QUIT.load(Ordering::Relaxed) {
            if let Some(d) = discord.as_mut() {
                let _ = d.set_activity(None);
            }
            return;
        }
        DIRTY.store(false, Ordering::Relaxed);

        let cfg = config::get();
        let id = cfg.client_id();
        if id != cur_id {
            discord = None; // closing the pipe clears the old application's presence
            shown = None;
            cur_id = id;
        }

        let found = if cfg.enabled { find_solidcraft_title() } else { None };
        let want = found.map(|t| {
            let mut d = parse_title(&t);
            if !cfg.show_filename {
                d.name = "a design".to_string();
            }
            d
        });

        if want != shown {
            match &want {
                Some(doc) => {
                    if discord.is_none() {
                        discord = Discord::connect(&cur_id).ok();
                    }
                    if let Some(d) = discord.as_mut() {
                        if shown.is_none() {
                            started = now_secs();
                        }
                        match d.set_activity(Some(&activity_json(doc, started))) {
                            Ok(()) => shown = want.clone(),
                            Err(_) => discord = None, // Discord closed or rejected; retry
                        }
                    }
                }
                None => {
                    if let Some(d) = discord.as_mut() {
                        let _ = d.set_activity(None);
                    }
                    shown = None;
                }
            }
        }

        set_status(&if !cfg.enabled {
            "Paused".to_string()
        } else if let Some(doc) = &shown {
            format!("Showing: {}", doc.name)
        } else if want.is_some() {
            "Waiting for Discord".to_string()
        } else {
            "Waiting for SolidCraft".to_string()
        });

        wait();
    }
}
