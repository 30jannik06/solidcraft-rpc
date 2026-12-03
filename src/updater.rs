//! Optional "new version available" check against the GitHub releases API (WinHTTP).
//!
//! It only asks for the latest release tag; it never downloads or installs anything.

use std::ptr::null;
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::thread::sleep;
use std::time::Duration;

use windows_sys::Win32::Networking::WinHttp::*;

use crate::{config, presence, wide};

const HOST: &str = "api.github.com";
const PATH: &str = "/repos/30jannik06/solidcraft-rpc/releases/latest";
pub const RELEASES_URL: &str = "https://github.com/30jannik06/solidcraft-rpc/releases/latest";

pub enum CheckResult {
    UpToDate,
    Available(String),
    Failed,
}

/// Newest version found so far (e.g. "v0.3.1"), if newer than this build.
static AVAILABLE: Mutex<Option<String>> = Mutex::new(None);
/// Result of the last manual check, handed to the UI thread.
static MANUAL: Mutex<Option<CheckResult>> = Mutex::new(None);

pub fn available() -> Option<String> {
    AVAILABLE.lock().unwrap().clone()
}

pub fn set_manual(r: CheckResult) {
    *MANUAL.lock().unwrap() = Some(r);
}

pub fn take_manual() -> Option<CheckResult> {
    MANUAL.lock().unwrap().take()
}

fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let mut it = s.trim().trim_start_matches('v').split('.');
    let mut part = || -> Option<u32> {
        let p = it.next()?;
        p.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().ok()
    };
    Some((part()?, part()?, part()?))
}

fn is_newer(tag: &str) -> bool {
    match (parse_version(tag), parse_version(env!("CARGO_PKG_VERSION"))) {
        (Some(latest), Some(current)) => latest > current,
        _ => false,
    }
}

/// Pulls `"tag_name": "..."` out of the release JSON.
fn tag_from_json(body: &str) -> Option<String> {
    let rest = &body[body.find("\"tag_name\"")? + 10..];
    let rest = &rest[rest.find(':')? + 1..];
    let start = rest.find('"')? + 1;
    let end = start + rest[start..].find('"')?;
    Some(rest[start..end].to_string())
}

pub fn fetch_latest_tag() -> Option<String> {
    unsafe {
        let ua = wide(&format!("solidcraft-rpc/{}", env!("CARGO_PKG_VERSION")));
        let session = WinHttpOpen(ua.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0);
        if session.is_null() {
            return None;
        }
        WinHttpSetTimeouts(session, 10_000, 10_000, 10_000, 10_000);
        let mut body = Vec::new();
        let conn = WinHttpConnect(session, wide(HOST).as_ptr(), INTERNET_DEFAULT_HTTPS_PORT as u16, 0);
        if !conn.is_null() {
            let req = WinHttpOpenRequest(
                conn, wide("GET").as_ptr(), wide(PATH).as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE,
            );
            if !req.is_null() {
                let headers = wide("Accept: application/vnd.github+json");
                if WinHttpSendRequest(req, headers.as_ptr(), u32::MAX, null(), 0, 0, 0) != 0
                    && WinHttpReceiveResponse(req, std::ptr::null_mut()) != 0
                {
                    let mut buf = [0u8; 8192];
                    loop {
                        let mut n = 0u32;
                        if WinHttpReadData(req, buf.as_mut_ptr() as *mut _, buf.len() as u32, &mut n) == 0 || n == 0 {
                            break;
                        }
                        body.extend_from_slice(&buf[..n as usize]);
                        if body.len() > 256 * 1024 {
                            break;
                        }
                    }
                }
                WinHttpCloseHandle(req);
            }
            WinHttpCloseHandle(conn);
        }
        WinHttpCloseHandle(session);
        tag_from_json(&String::from_utf8_lossy(&body))
    }
}

pub fn check_now() -> CheckResult {
    match fetch_latest_tag() {
        Some(tag) if is_newer(&tag) => {
            *AVAILABLE.lock().unwrap() = Some(tag.clone());
            CheckResult::Available(tag)
        }
        Some(_) => {
            *AVAILABLE.lock().unwrap() = None;
            CheckResult::UpToDate
        }
        None => CheckResult::Failed,
    }
}

fn sleep_unless_quit(secs: u64) {
    for _ in 0..secs {
        if presence::QUIT.load(Ordering::Relaxed) {
            return;
        }
        sleep(Duration::from_secs(1));
    }
}

/// Background loop: one check shortly after start, then once a day, only while enabled in the settings.
pub fn auto_run() {
    sleep_unless_quit(15);
    while !presence::QUIT.load(Ordering::Relaxed) {
        if config::get().check_updates {
            check_now();
        }
        sleep_unless_quit(24 * 60 * 60);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_versions() {
        assert_eq!(parse_version("v0.3.0"), Some((0, 3, 0)));
        assert_eq!(parse_version("1.12.7-beta"), Some((1, 12, 7)));
        assert_eq!(parse_version("nonsense"), None);
        assert!(parse_version("v0.10.0") > parse_version("v0.9.9"));
    }

    #[test]
    fn extracts_tag() {
        assert_eq!(tag_from_json(r#"{"id":1,"tag_name": "v0.4.2","name":"x"}"#), Some("v0.4.2".into()));
        assert_eq!(tag_from_json(r#"{"message":"Not Found"}"#), None);
    }
}
