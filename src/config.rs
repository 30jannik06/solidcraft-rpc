//! Settings (INI file in %APPDATA%) and the "start with Windows" registry value.

use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::Mutex;

use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ,
};

use crate::wide;

/// Discord application used unless the user brings their own.
pub const DEFAULT_CLIENT_ID: &str = "1578030318223630487";

#[derive(Clone)]
pub struct Config {
    pub enabled: bool,
    pub use_custom: bool,
    pub custom_id: String,
    pub show_filename: bool,
    pub check_updates: bool,
}

impl Config {
    pub const fn new() -> Self {
        Config { enabled: true, use_custom: false, custom_id: String::new(), show_filename: true, check_updates: true }
    }

    /// The Discord application ID that is actually used.
    pub fn client_id(&self) -> String {
        if self.use_custom && valid_id(&self.custom_id) {
            self.custom_id.clone()
        } else {
            DEFAULT_CLIENT_ID.to_string()
        }
    }
}

pub fn valid_id(s: &str) -> bool {
    (17..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}

static CURRENT: Mutex<Config> = Mutex::new(Config::new());

pub fn get() -> Config {
    CURRENT.lock().unwrap().clone()
}

pub fn set(c: Config) {
    *CURRENT.lock().unwrap() = c;
}

/// Portable mode: a file `portable.txt` next to the exe keeps the settings next to the exe.
fn path() -> Option<PathBuf> {
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
        if dir.join("portable.txt").exists() {
            return Some(dir.join("config.ini"));
        }
    }
    let base = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(base).join("solidcraft-rpc").join("config.ini"))
}

pub fn path_display() -> String {
    path().map(|p| p.display().to_string()).unwrap_or_else(|| "(none)".into())
}

pub fn load() {
    let mut c = Config::new();
    if let Some(text) = path().and_then(|p| std::fs::read_to_string(p).ok()) {
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "enabled" => c.enabled = v != "0",
                "use_custom" => c.use_custom = v == "1",
                "custom_id" => c.custom_id = v.to_string(),
                "show_filename" => c.show_filename = v != "0",
                "check_updates" => c.check_updates = v != "0",
                _ => {}
            }
        }
    }
    set(c);
}

pub fn save() {
    let c = get();
    let Some(p) = path() else { return };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let text = format!(
        "enabled={}\nuse_custom={}\ncustom_id={}\nshow_filename={}\ncheck_updates={}\n",
        c.enabled as u8, c.use_custom as u8, c.custom_id, c.show_filename as u8, c.check_updates as u8
    );
    let _ = std::fs::write(p, text);
}

// ------------------------------------------------------------------ autostart

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "SolidCraftRPC";

pub fn autostart_enabled() -> bool {
    unsafe {
        let mut key = null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), 0, KEY_READ, &mut key) != 0 {
            return false;
        }
        let r = RegQueryValueExW(key, wide(RUN_NAME).as_ptr(), null(), null_mut(), null_mut(), null_mut());
        RegCloseKey(key);
        r == 0
    }
}

pub fn set_autostart(on: bool) {
    unsafe {
        let mut key = null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), 0, KEY_SET_VALUE, &mut key) != 0 {
            return;
        }
        if on {
            if let Ok(exe) = std::env::current_exe() {
                let value = wide(&format!("\"{}\"", exe.display()));
                RegSetValueExW(key, wide(RUN_NAME).as_ptr(), 0, REG_SZ, value.as_ptr() as *const u8, (value.len() * 2) as u32);
            }
        } else {
            RegDeleteValueW(key, wide(RUN_NAME).as_ptr());
        }
        RegCloseKey(key);
    }
}
