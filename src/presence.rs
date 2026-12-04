//! Finds the SolidCraft window and mirrors its state to Discord over the local IPC pipe.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, IsWindowVisible};

use crate::config::{self, Config};

/// Name of the large image asset uploaded in the Discord Developer Portal.
const LARGE_IMAGE: &str = "solidcraft-rpc-logo";
const APP_NAME: &str = "SolidCraft";
const HIDDEN_NAME: &str = "a design";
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

// ------------------------------------------------------------------- the view

/// Everything Discord is told, minus the start time. Two equal views need no update.
#[derive(PartialEq, Clone)]
pub struct View {
    pub file: String,
    pub details: Option<String>,
    pub state: Option<String>,
    pub buttons: Vec<(String, String)>,
    pub timer: bool,
}

fn limit(s: String) -> Option<String> {
    let s: String = s.trim().chars().take(128).collect();
    // Discord rejects texts shorter than two characters.
    if s.chars().count() >= 2 { Some(s) } else { None }
}

pub fn render(tpl: &str, file: &str, state: &str) -> Option<String> {
    limit(tpl.replace("{file}", file).replace("{state}", state))
}

/// True when the name contains one of the comma-separated words (case-insensitive).
pub fn is_hidden(name: &str, words: &str) -> bool {
    let name = name.to_lowercase();
    words.split(',').map(|w| w.trim().to_lowercase()).any(|w| !w.is_empty() && name.contains(&w))
}

pub fn build_view(cfg: &Config, doc: &Doc, idle: bool) -> View {
    let file = if !cfg.show_filename || is_hidden(&doc.name, &cfg.hidden_words) {
        HIDDEN_NAME.to_string()
    } else {
        doc.name.clone()
    };
    let state_word = if idle {
        "Idle"
    } else if doc.unsaved {
        "Unsaved changes"
    } else {
        "Parametric 3D CAD"
    };
    View {
        details: render(cfg.details_template(), &file, state_word)
            .or_else(|| render(config::DEFAULT_DETAILS, &file, state_word)),
        state: render(cfg.state_template(), &file, state_word),
        file,
        buttons: cfg.buttons(),
        timer: cfg.timer_mode != config::TIMER_OFF,
    }
}

/// Minutes since the last keyboard or mouse input (whole system).
fn idle_minutes_now() -> u32 {
    unsafe {
        let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        if GetLastInputInfo(&mut info) == 0 {
            return 0;
        }
        GetTickCount().wrapping_sub(info.dwTime) / 60_000
    }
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

pub fn activity_json(v: &View, start: u64) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(d) = &v.details {
        parts.push(format!(r#""details":"{}""#, json_escape(d)));
    }
    if let Some(s) = &v.state {
        parts.push(format!(r#""state":"{}""#, json_escape(s)));
    }
    if v.timer {
        parts.push(format!(r#""timestamps":{{"start":{start}}}"#));
    }
    parts.push(format!(r#""assets":{{"large_image":"{LARGE_IMAGE}","large_text":"SolidCraft"}}"#));
    if !v.buttons.is_empty() {
        let b: Vec<String> = v
            .buttons
            .iter()
            .map(|(l, u)| format!(r#"{{"label":"{}","url":"{}"}}"#, json_escape(l), json_escape(u)))
            .collect();
        parts.push(format!(r#""buttons":[{}]"#, b.join(",")));
    }
    format!("{{{}}}", parts.join(","))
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
    let mut shown: Option<View> = None; // what Discord currently displays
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
            let idle = cfg.idle_minutes > 0 && idle_minutes_now() >= cfg.idle_minutes;
            build_view(&cfg, &parse_title(&t), idle)
        });

        if want != shown {
            match &want {
                Some(view) => {
                    if discord.is_none() {
                        discord = Discord::connect(&cur_id).ok();
                    }
                    if let Some(d) = discord.as_mut() {
                        match &shown {
                            None => started = now_secs(),
                            Some(old) if cfg.timer_mode == config::TIMER_SINCE_FILE && old.file != view.file => {
                                started = now_secs()
                            }
                            _ => {}
                        }
                        match d.set_activity(Some(&activity_json(view, started))) {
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
        } else if let Some(v) = &shown {
            format!("Showing: {}", v.file)
        } else if want.is_some() {
            "Waiting for Discord".to_string()
        } else {
            "Waiting for SolidCraft".to_string()
        });

        wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates() {
        assert_eq!(render("Editing {file}", "Part", "x"), Some("Editing Part".into()));
        assert_eq!(render("{state}", "Part", "Idle"), Some("Idle".into()));
        assert_eq!(render("", "Part", "x"), None);
        assert_eq!(render("A", "Part", "x"), None); // too short for Discord
        assert_eq!(render(&"y".repeat(300), "", "").map(|s| s.chars().count()), Some(128));
    }

    #[test]
    fn hidden_words() {
        assert!(is_hidden("Kunde-Schmidt Gehäuse", "schmidt, geheim"));
        assert!(!is_hidden("Bracket", "schmidt, ,"));
        assert!(!is_hidden("Bracket", ""));
    }

    #[test]
    fn view_and_json() {
        let mut cfg = Config::new();
        cfg.btn1_label = "Repo".into();
        cfg.btn1_url = "https://github.com/x/y".into();
        cfg.hidden_words = "secret".into();
        let doc = Doc { name: "secret part".into(), unsaved: true };
        let v = build_view(&cfg, &doc, false);
        assert_eq!(v.details.as_deref(), Some("Editing a design"));
        assert_eq!(v.state.as_deref(), Some("Unsaved changes"));
        let j = activity_json(&v, 1700000000);
        assert!(j.contains(r#""buttons":[{"label":"Repo","url":"https://github.com/x/y"}]"#));
        assert!(j.contains(r#""timestamps":{"start":1700000000}"#));
        let idle = build_view(&cfg, &doc, true);
        assert_eq!(idle.state.as_deref(), Some("Idle"));
        cfg.timer_mode = config::TIMER_OFF;
        assert!(!activity_json(&build_view(&cfg, &doc, false), 1).contains("timestamps"));
    }
}
