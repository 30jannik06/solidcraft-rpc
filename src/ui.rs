//! Tray icon, context menu and the small settings window (plain Win32).

use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{CreateFontW, COLOR_BTNFACE, HBRUSH, HFONT};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows_sys::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::{config, presence, updater, wide};

const WM_TRAY: u32 = WM_APP + 1;
const ID_TOGGLE: usize = 1001;
const ID_SETTINGS: usize = 1002;
const ID_QUIT: usize = 1003;
const ID_CHECK: usize = 1004;
const ID_OPEN_UPDATE: usize = 1005;
const WM_CHECK_DONE: u32 = WM_APP + 2;

const ID_RADIO_DEFAULT: i32 = 101;
const ID_RADIO_CUSTOM: i32 = 102;
const ID_EDIT: i32 = 103;
const ID_SHOW_NAME: i32 = 105;
const ID_AUTOSTART: i32 = 106;
const ID_UPDATES: i32 = 107;
const ID_CUSTOMIZE: i32 = 110;

const ID_C_DETAILS: i32 = 201;
const ID_C_STATE: i32 = 202;
const ID_C_TIMER: i32 = 203;
const ID_C_IDLE: i32 = 204;
const ID_C_WORDS: i32 = 205;
const ID_C_B1L: i32 = 206;
const ID_C_B1U: i32 = 207;
const ID_C_B2L: i32 = 208;
const ID_C_B2U: i32 = 209;

const CB_ADDSTRING: u32 = 0x0143;
const CB_GETCURSEL: u32 = 0x0147;
const CB_SETCURSEL: u32 = 0x014E;
const CBS_DROPDOWNLIST: u32 = 3;
const EM_SETCUEBANNER: u32 = 0x1501;

const EM_SETLIMITTEXT: u32 = 0x00C5;
const BM_GETCHECK: u32 = 0x00F0;
const BM_SETCHECK: u32 = 0x00F1;
const BST_CHECKED: usize = 1;
const BS_PUSHBUTTON: u32 = 0;
const BS_DEFPUSHBUTTON: u32 = 1;
const BS_AUTOCHECKBOX: u32 = 3;
const BS_AUTORADIOBUTTON: u32 = 9;
const ES_AUTOHSCROLL: u32 = 0x80;
const ES_NUMBER: u32 = 0x2000;

static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static SETTINGS_WND: AtomicIsize = AtomicIsize::new(0);
static CUSTOM_WND: AtomicIsize = AtomicIsize::new(0);
static FONT: AtomicIsize = AtomicIsize::new(0);
static WORKER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

const MAIN_CLASS: &str = "SolidCraftRpcMain";
const SETTINGS_CLASS: &str = "SolidCraftRpcSettings";
const CUSTOM_CLASS: &str = "SolidCraftRpcCustom";

fn dpi() -> i32 {
    unsafe { GetDpiForSystem() as i32 }
}

fn sc(v: i32) -> i32 {
    v * dpi() / 96
}

fn make_int_resource(id: u16) -> *const u16 {
    id as usize as *const u16
}

/// Runs the whole app: creates the tray window and pumps messages until quit.
pub fn run(worker: JoinHandle<()>) {
    *WORKER.lock().unwrap() = Some(worker);
    unsafe {
        let hinst = GetModuleHandleW(null());
        let icon = LoadIconW(hinst, make_int_resource(1));
        register_class(hinst, MAIN_CLASS, Some(main_proc), icon);
        register_class(hinst, SETTINGS_CLASS, Some(settings_proc), icon);
        register_class(hinst, CUSTOM_CLASS, Some(custom_proc), icon);

        TASKBAR_CREATED.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), Ordering::Relaxed);

        let hwnd = CreateWindowExW(
            0, wide(MAIN_CLASS).as_ptr(), wide("SolidCraft RPC").as_ptr(), 0,
            0, 0, 0, 0, null_mut(), null_mut(), hinst, null(),
        );
        add_tray(hwnd);

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            let mut handled = false;
            for w in [&SETTINGS_WND, &CUSTOM_WND] {
                let h = w.load(Ordering::Relaxed);
                if h != 0 && IsDialogMessageW(h as HWND, &msg) != 0 {
                    handled = true;
                    break;
                }
            }
            if handled {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe fn register_class(
    hinst: *mut core::ffi::c_void,
    name: &str,
    proc_: WNDPROC,
    icon: *mut core::ffi::c_void,
) {
    let mut wc: WNDCLASSW = zeroed();
    wc.lpfnWndProc = proc_;
    wc.hInstance = hinst;
    wc.hIcon = icon;
    wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
    wc.hbrBackground = (COLOR_BTNFACE + 1) as usize as HBRUSH;
    let class = wide(name);
    wc.lpszClassName = class.as_ptr();
    RegisterClassW(&wc);
}

// ------------------------------------------------------------------------ tray

unsafe fn tray_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = zeroed();
    nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    nid.hIcon = LoadIconW(GetModuleHandleW(null()), make_int_resource(1));
    for (i, c) in wide("SolidCraft RPC").iter().take(127).enumerate() {
        nid.szTip[i] = *c;
    }
    nid
}

unsafe fn add_tray(hwnd: HWND) {
    let nid = tray_data(hwnd);
    Shell_NotifyIconW(NIM_ADD, &nid);
}

unsafe fn remove_tray(hwnd: HWND) {
    let nid = tray_data(hwnd);
    Shell_NotifyIconW(NIM_DELETE, &nid);
}

unsafe fn show_menu(hwnd: HWND) {
    let cfg = config::get();
    let menu = CreatePopupMenu();
    AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, wide(&presence::status()).as_ptr());
    if let Some(v) = updater::available() {
        AppendMenuW(menu, MF_STRING, ID_OPEN_UPDATE, wide(&format!("Update available: {v} (open download page)")).as_ptr());
    }
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    let checked = if cfg.enabled { MF_CHECKED } else { 0 };
    AppendMenuW(menu, MF_STRING | checked, ID_TOGGLE, wide("Show presence").as_ptr());
    AppendMenuW(menu, MF_STRING, ID_SETTINGS, wide("Settings\u{2026}").as_ptr());
    AppendMenuW(menu, MF_STRING, ID_CHECK, wide("Check for updates").as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING, ID_QUIT, wide("Quit").as_ptr());

    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, null());
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(menu);
}

unsafe fn open_release_page() {
    ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(updater::RELEASES_URL).as_ptr(), null(), null(), SW_SHOWNORMAL);
}

unsafe fn quit(hwnd: HWND) {
    presence::QUIT.store(true, Ordering::Relaxed);
    remove_tray(hwnd);
    // Give the worker a moment to clear the presence.
    if let Some(h) = WORKER.lock().unwrap().take() {
        let t = Instant::now();
        while !h.is_finished() && t.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    DestroyWindow(hwnd);
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY => {
            match (lp as u32) & 0xFFFF {
                WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd),
                WM_LBUTTONDBLCLK => open_settings(),
                _ => {}
            }
            0
        }
        WM_COMMAND => {
            match wp & 0xFFFF {
                ID_TOGGLE => {
                    let mut c = config::get();
                    c.enabled = !c.enabled;
                    config::set(c);
                    config::save();
                    presence::DIRTY.store(true, Ordering::Relaxed);
                }
                ID_SETTINGS => open_settings(),
                ID_OPEN_UPDATE => open_release_page(),
                ID_CHECK => {
                    let h = hwnd as isize;
                    std::thread::spawn(move || {
                        updater::set_manual(updater::check_now());
                        PostMessageW(h as HWND, WM_CHECK_DONE, 0, 0);
                    });
                }
                ID_QUIT => quit(hwnd),
                _ => {}
            }
            0
        }
        WM_CHECK_DONE => {
            let title = wide("SolidCraft RPC");
            match updater::take_manual() {
                Some(updater::CheckResult::Available(v)) => {
                    let text = wide(&format!("Version {v} is available (you have v{}).\n\nOpen the download page?", env!("CARGO_PKG_VERSION")));
                    if MessageBoxW(hwnd, text.as_ptr(), title.as_ptr(), MB_YESNO | MB_ICONINFORMATION) == 6 {
                        open_release_page();
                    }
                }
                Some(updater::CheckResult::UpToDate) => {
                    let text = wide(&format!("You are up to date (v{}).", env!("CARGO_PKG_VERSION")));
                    MessageBoxW(hwnd, text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONINFORMATION);
                }
                Some(updater::CheckResult::Failed) => {
                    let text = wide("Could not reach GitHub to check for updates.");
                    MessageBoxW(hwnd, text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONWARNING);
                }
                None => {}
            }
            0
        }
        // Installer / shutdown asks us to close: clean up like "Quit" does.
        WM_CLOSE | WM_ENDSESSION => {
            quit(hwnd);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        m if m != 0 && m == TASKBAR_CREATED.load(Ordering::Relaxed) => {
            add_tray(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

// -------------------------------------------------------------------- settings

unsafe fn font() -> HFONT {
    let f = FONT.load(Ordering::Relaxed);
    if f != 0 {
        return f as HFONT;
    }
    let f = CreateFontW(
        -(9 * dpi() / 72), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr(),
    );
    FONT.store(f as isize, Ordering::Relaxed);
    f
}

unsafe fn child(
    parent: HWND, class: &str, text: &str, style: u32, x: i32, y: i32, w: i32, h: i32, id: i32,
) -> HWND {
    let hwnd = CreateWindowExW(
        0, wide(class).as_ptr(), wide(text).as_ptr(), WS_CHILD | WS_VISIBLE | style,
        sc(x), sc(y), sc(w), sc(h), parent, id as usize as *mut core::ffi::c_void,
        GetModuleHandleW(null()), null(),
    );
    SendMessageW(hwnd, WM_SETFONT, font() as usize, 1);
    hwnd
}

unsafe fn open_settings() {
    let existing = SETTINGS_WND.load(Ordering::Relaxed);
    if existing != 0 {
        SetForegroundWindow(existing as HWND);
        return;
    }
    let style = WS_CAPTION | WS_SYSMENU;
    let mut rc = RECT { left: 0, top: 0, right: sc(400), bottom: sc(280) };
    AdjustWindowRectEx(&mut rc, style, 0, 0);
    let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
    let x = (GetSystemMetrics(SM_CXSCREEN) - w) / 2;
    let y = (GetSystemMetrics(SM_CYSCREEN) - h) / 3;
    let hwnd = CreateWindowExW(
        0, wide(SETTINGS_CLASS).as_ptr(), wide("SolidCraft RPC \u{2013} Settings").as_ptr(), style,
        x, y, w, h, null_mut(), null_mut(), GetModuleHandleW(null()), null(),
    );
    SETTINGS_WND.store(hwnd as isize, Ordering::Relaxed);
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
}

unsafe fn checked(hwnd: HWND, id: i32) -> bool {
    SendMessageW(GetDlgItem(hwnd, id), BM_GETCHECK, 0, 0) as usize == BST_CHECKED
}

unsafe fn set_checked(hwnd: HWND, id: i32, on: bool) {
    SendMessageW(GetDlgItem(hwnd, id), BM_SETCHECK, on as usize, 0);
}

unsafe fn apply(hwnd: HWND) -> bool {
    let use_custom = checked(hwnd, ID_RADIO_CUSTOM);
    let mut buf = [0u16; 64];
    let n = GetWindowTextW(GetDlgItem(hwnd, ID_EDIT), buf.as_mut_ptr(), buf.len() as i32);
    let id = String::from_utf16_lossy(&buf[..n.max(0) as usize]).trim().to_string();
    if use_custom && !config::valid_id(&id) {
        MessageBoxW(
            hwnd,
            wide("A Discord application ID is a number with 17\u{2013}20 digits.").as_ptr(),
            wide("SolidCraft RPC").as_ptr(),
            MB_OK | MB_ICONWARNING,
        );
        return false;
    }
    let mut c = config::get();
    c.use_custom = use_custom;
    c.custom_id = id;
    c.show_filename = checked(hwnd, ID_SHOW_NAME);
    c.check_updates = checked(hwnd, ID_UPDATES);
    config::set(c);
    config::save();
    config::set_autostart(checked(hwnd, ID_AUTOSTART));
    presence::DIRTY.store(true, Ordering::Relaxed);
    true
}

unsafe extern "system" fn settings_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            let c = config::get();
            child(hwnd, "BUTTON", "Use the default SolidCraft RPC application", BS_AUTORADIOBUTTON | WS_GROUP | WS_TABSTOP, 16, 16, 368, 22, ID_RADIO_DEFAULT);
            child(hwnd, "BUTTON", "Use my own Discord application ID:", BS_AUTORADIOBUTTON, 16, 42, 368, 22, ID_RADIO_CUSTOM);
            let edit = child(hwnd, "EDIT", &c.custom_id, WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL | ES_NUMBER, 36, 68, 340, 24, ID_EDIT);
            SendMessageW(edit, EM_SETLIMITTEXT, 20, 0);
            child(hwnd, "STATIC", "Create one at discord.com/developers and upload a Rich Presence art asset named \"solidcraft-rpc-logo\".", 0, 36, 98, 340, 34, 0);
            child(hwnd, "BUTTON", "Show the file name in my status", BS_AUTOCHECKBOX | WS_TABSTOP, 16, 142, 368, 22, ID_SHOW_NAME);
            child(hwnd, "BUTTON", "Start with Windows", BS_AUTOCHECKBOX | WS_TABSTOP, 16, 168, 368, 22, ID_AUTOSTART);
            child(hwnd, "BUTTON", "Check for new versions (contacts github.com)", BS_AUTOCHECKBOX | WS_TABSTOP, 16, 194, 368, 22, ID_UPDATES);
            child(hwnd, "BUTTON", "Customize status\u{2026}", BS_PUSHBUTTON | WS_TABSTOP, 16, 240, 150, 26, ID_CUSTOMIZE);
            child(hwnd, "BUTTON", "OK", BS_DEFPUSHBUTTON | WS_TABSTOP, 212, 240, 80, 26, 1);
            child(hwnd, "BUTTON", "Cancel", BS_PUSHBUTTON | WS_TABSTOP, 300, 240, 80, 26, 2);

            set_checked(hwnd, if c.use_custom { ID_RADIO_CUSTOM } else { ID_RADIO_DEFAULT }, true);
            set_checked(hwnd, ID_SHOW_NAME, c.show_filename);
            set_checked(hwnd, ID_AUTOSTART, config::autostart_enabled());
            set_checked(hwnd, ID_UPDATES, c.check_updates);
            EnableWindow(edit, c.use_custom as i32);
            0
        }
        WM_COMMAND => {
            match (wp & 0xFFFF) as i32 {
                ID_RADIO_DEFAULT | ID_RADIO_CUSTOM => {
                    let custom = checked(hwnd, ID_RADIO_CUSTOM);
                    let edit = GetDlgItem(hwnd, ID_EDIT);
                    EnableWindow(edit, custom as i32);
                    if custom {
                        SetFocus(edit);
                    }
                }
                ID_CUSTOMIZE => open_customize(),
                1 => {
                    if apply(hwnd) {
                        DestroyWindow(hwnd);
                    }
                }
                2 => {
                    DestroyWindow(hwnd);
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            SETTINGS_WND.store(0, Ordering::Relaxed);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

// ------------------------------------------------------------ customize window

unsafe fn get_text(hwnd: HWND, id: i32) -> String {
    let mut buf = [0u16; 600];
    let n = GetWindowTextW(GetDlgItem(hwnd, id), buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..n.max(0) as usize]).trim().to_string()
}

unsafe fn limit_cue(edit: HWND, max: usize, cue: &str) {
    SendMessageW(edit, EM_SETLIMITTEXT, max, 0);
    if !cue.is_empty() {
        let c = wide(cue);
        SendMessageW(edit, EM_SETCUEBANNER, 1, c.as_ptr() as isize);
    }
}

unsafe fn open_customize() {
    let existing = CUSTOM_WND.load(Ordering::Relaxed);
    if existing != 0 {
        SetForegroundWindow(existing as HWND);
        return;
    }
    let style = WS_CAPTION | WS_SYSMENU;
    let mut rc = RECT { left: 0, top: 0, right: sc(440), bottom: sc(420) };
    AdjustWindowRectEx(&mut rc, style, 0, 0);
    let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
    let x = (GetSystemMetrics(SM_CXSCREEN) - w) / 2 + sc(30);
    let y = (GetSystemMetrics(SM_CYSCREEN) - h) / 4;
    let hwnd = CreateWindowExW(
        0, wide(CUSTOM_CLASS).as_ptr(), wide("SolidCraft RPC \u{2013} Customize status").as_ptr(), style,
        x, y, w, h, null_mut(), null_mut(), GetModuleHandleW(null()), null(),
    );
    CUSTOM_WND.store(hwnd as isize, Ordering::Relaxed);
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
}

unsafe fn apply_custom(hwnd: HWND) -> bool {
    let warn = |text: &str| {
        MessageBoxW(hwnd, wide(text).as_ptr(), wide("SolidCraft RPC").as_ptr(), MB_OK | MB_ICONWARNING);
    };
    let (b1l, b1u) = (get_text(hwnd, ID_C_B1L), get_text(hwnd, ID_C_B1U));
    let (b2l, b2u) = (get_text(hwnd, ID_C_B2L), get_text(hwnd, ID_C_B2U));
    for (n, l, u) in [(1, &b1l, &b1u), (2, &b2l, &b2u)] {
        if !config::button_pair_ok(l, u) {
            warn(&format!("Button {n} needs a text (1\u{2013}32 characters) and a link that starts with https://"));
            return false;
        }
    }
    let sel = SendMessageW(GetDlgItem(hwnd, ID_C_TIMER), CB_GETCURSEL, 0, 0);
    let mut c = config::get();
    c.details_tpl = get_text(hwnd, ID_C_DETAILS);
    c.state_tpl = get_text(hwnd, ID_C_STATE);
    c.timer_mode = if (0..=2).contains(&sel) { sel as u8 } else { 0 };
    c.idle_minutes = get_text(hwnd, ID_C_IDLE).parse::<u32>().unwrap_or(0).min(1440);
    c.hidden_words = get_text(hwnd, ID_C_WORDS);
    (c.btn1_label, c.btn1_url, c.btn2_label, c.btn2_url) = (b1l, b1u, b2l, b2u);
    config::set(c);
    config::save();
    presence::DIRTY.store(true, Ordering::Relaxed);
    true
}

unsafe extern "system" fn custom_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            let c = config::get();
            let edit = WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL;

            child(hwnd, "STATIC", "Line 1 (details):", 0, 16, 20, 120, 20, 0);
            let e = child(hwnd, "EDIT", &c.details_tpl, edit, 140, 16, 284, 24, ID_C_DETAILS);
            limit_cue(e, 128, config::DEFAULT_DETAILS);
            child(hwnd, "STATIC", "Line 2 (state):", 0, 16, 54, 120, 20, 0);
            let e = child(hwnd, "EDIT", &c.state_tpl, edit, 140, 50, 284, 24, ID_C_STATE);
            limit_cue(e, 128, config::DEFAULT_STATE);
            child(hwnd, "STATIC", "Placeholders: {file} = file name, {state} = Unsaved changes / Parametric 3D CAD / Idle. Leave a line empty for the default.", 0, 16, 80, 408, 34, 0);

            child(hwnd, "STATIC", "Timer:", 0, 16, 128, 120, 20, 0);
            let combo = child(hwnd, "COMBOBOX", "", CBS_DROPDOWNLIST | WS_TABSTOP | WS_VSCROLL, 140, 124, 284, 120, ID_C_TIMER);
            for item in ["Since SolidCraft started", "Since this file was opened", "Don't show a timer"] {
                let w = wide(item);
                SendMessageW(combo, CB_ADDSTRING, 0, w.as_ptr() as isize);
            }
            SendMessageW(combo, CB_SETCURSEL, c.timer_mode as usize, 0);

            child(hwnd, "STATIC", "Show \"Idle\" after (minutes, 0 = off):", 0, 16, 162, 250, 20, 0);
            let e = child(hwnd, "EDIT", &c.idle_minutes.to_string(), edit | ES_NUMBER, 270, 158, 60, 24, ID_C_IDLE);
            limit_cue(e, 4, "");

            child(hwnd, "STATIC", "Hide the file name if it contains one of these words (comma-separated):", 0, 16, 194, 408, 34, 0);
            let e = child(hwnd, "EDIT", &c.hidden_words, edit, 16, 230, 408, 24, ID_C_WORDS);
            limit_cue(e, 256, "e.g. customer, secret");

            child(hwnd, "STATIC", "Buttons on your profile (other people can click them, you won't see them yourself). The link must start with https://", 0, 16, 266, 408, 34, 0);
            let e = child(hwnd, "EDIT", &c.btn1_label, edit, 16, 304, 130, 24, ID_C_B1L);
            limit_cue(e, 32, "Button text");
            let e = child(hwnd, "EDIT", &c.btn1_url, edit, 154, 304, 270, 24, ID_C_B1U);
            limit_cue(e, 512, "https://\u{2026}");
            let e = child(hwnd, "EDIT", &c.btn2_label, edit, 16, 336, 130, 24, ID_C_B2L);
            limit_cue(e, 32, "Button text");
            let e = child(hwnd, "EDIT", &c.btn2_url, edit, 154, 336, 270, 24, ID_C_B2U);
            limit_cue(e, 512, "https://\u{2026}");

            child(hwnd, "BUTTON", "OK", BS_DEFPUSHBUTTON | WS_TABSTOP, 252, 380, 80, 26, 1);
            child(hwnd, "BUTTON", "Cancel", BS_PUSHBUTTON | WS_TABSTOP, 344, 380, 80, 26, 2);
            0
        }
        WM_COMMAND => {
            match (wp & 0xFFFF) as i32 {
                1 => {
                    if apply_custom(hwnd) {
                        DestroyWindow(hwnd);
                    }
                }
                2 => {
                    DestroyWindow(hwnd);
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            CUSTOM_WND.store(0, Ordering::Relaxed);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
