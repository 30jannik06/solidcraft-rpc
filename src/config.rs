//! Settings (INI file in %APPDATA% or next to the exe) and the "start with Windows" registry value.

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
pub const DEFAULT_DETAILS: &str = "Editing {file}";
pub const DEFAULT_STATE: &str = "{state}";

pub const TIMER_SINCE_START: u8 = 0;
pub const TIMER_SINCE_FILE: u8 = 1;
pub const TIMER_OFF: u8 = 2;

#[derive(Clone)]
pub struct Config {
    pub enabled: bool,
    pub use_custom: bool,
    pub custom_id: String,
    pub show_filename: bool,
    pub check_updates: bool,
    /// Text templates; empty means "use the default".
    pub details_tpl: String,
    pub state_tpl: String,
    pub timer_mode: u8,
    /// Show "Idle" after this many minutes without keyboard/mouse input; 0 = off.
    pub idle_minutes: u32,
    /// Comma-separated words: a file name containing one is hidden.
    pub hidden_words: String,
    pub btn1_label: String,
    pub btn1_url: String,
    pub btn2_label: String,
    pub btn2_url: String,
}

impl Config {
    pub const fn new() -> Self {
        Config {
            enabled: true,
            use_custom: false,
            custom_id: String::new(),
            show_filename: true,
            check_updates: true,
            details_tpl: String::new(),
            state_tpl: String::new(),
            timer_mode: TIMER_SINCE_START,
            idle_minutes: 0,
            hidden_words: String::new(),
            btn1_label: String::new(),
            btn1_url: String::new(),
            btn2_label: String::new(),
            btn2_url: String::new(),
        }
    }

    /// The Discord application ID that is actually used.
    pub fn client_id(&self) -> String {
        if self.use_custom && valid_id(&self.custom_id) {
            self.custom_id.clone()
        } else {
            DEFAULT_CLIENT_ID.to_string()
        }
    }

    pub fn details_template(&self) -> &str {
        if self.details_tpl.trim().is_empty() { DEFAULT_DETAILS } else { &self.details_tpl }
    }

    pub fn state_template(&self) -> &str {
        if self.state_tpl.trim().is_empty() { DEFAULT_STATE } else { &self.state_tpl }
    }

    /// The buttons that are complete and valid (Discord shows at most two).
    pub fn buttons(&self) -> Vec<(String, String)> {
        [(&self.btn1_label, &self.btn1_url), (&self.btn2_label, &self.btn2_url)]
            .into_iter()
            .filter(|(l, u)| valid_button(l, u))
            .map(|(l, u)| (l.trim().to_string(), u.trim().to_string()))
            .collect()
    }
}

pub fn valid_id(s: &str) -> bool {
    (17..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}

/// Discord buttons: label 1-32 characters, link must be https.
pub fn valid_button(label: &str, url: &str) -> bool {
    let (label, url) = (label.trim(), url.trim());
    let n = label.chars().count();
    (1..=32).contains(&n)
        && url.len() <= 512
        && url.len() > "https://".len()
        && url.to_ascii_lowercase().starts_with("https://")
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// A button pair is fine when both fields are empty or both form a valid button.
pub fn button_pair_ok(label: &str, url: &str) -> bool {
    (label.trim().is_empty() && url.trim().is_empty()) || valid_button(label, url)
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
                "details_tpl" => c.details_tpl = v.to_string(),
                "state_tpl" => c.state_tpl = v.to_string(),
                "timer_mode" => c.timer_mode = v.parse().ok().filter(|m| *m <= TIMER_OFF).unwrap_or(0),
                "idle_minutes" => c.idle_minutes = v.parse().unwrap_or(0).min(1440),
                "hidden_words" => c.hidden_words = v.to_string(),
                "btn1_label" => c.btn1_label = v.to_string(),
                "btn1_url" => c.btn1_url = v.to_string(),
                "btn2_label" => c.btn2_label = v.to_string(),
                "btn2_url" => c.btn2_url = v.to_string(),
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
    // One value per line; edit controls are single-line, but be safe against stray line breaks.
    let one = |s: &str| s.replace(['\r', '\n'], " ");
    let text = format!(
        "enabled={}\nuse_custom={}\ncustom_id={}\nshow_filename={}\ncheck_updates={}\n\
         details_tpl={}\nstate_tpl={}\ntimer_mode={}\nidle_minutes={}\nhidden_words={}\n\
         btn1_label={}\nbtn1_url={}\nbtn2_label={}\nbtn2_url={}\n",
        c.enabled as u8, c.use_custom as u8, c.custom_id, c.show_filename as u8, c.check_updates as u8,
        one(&c.details_tpl), one(&c.state_tpl), c.timer_mode, c.idle_minutes, one(&c.hidden_words),
        one(&c.btn1_label), one(&c.btn1_url), one(&c.btn2_label), one(&c.btn2_url),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_rules() {
        assert!(valid_button("Website", "https://example.com/x"));
        assert!(valid_button("  Site ", " HTTPS://example.com "));
        assert!(!valid_button("", "https://example.com"));
        assert!(!valid_button("Site", "http://example.com"));
        assert!(!valid_button("Site", "https://"));
        assert!(!valid_button("Site", "https://exa mple.com"));
        assert!(!valid_button(&"x".repeat(33), "https://example.com"));
        assert!(button_pair_ok("", ""));
        assert!(!button_pair_ok("Only label", ""));
    }

    #[test]
    fn only_valid_buttons_are_used() {
        let mut c = Config::new();
        c.btn1_label = "Repo".into();
        c.btn1_url = "https://github.com/x/y".into();
        c.btn2_label = "Broken".into();
        c.btn2_url = "ftp://x".into();
        assert_eq!(c.buttons(), vec![("Repo".to_string(), "https://github.com/x/y".to_string())]);
    }
}
