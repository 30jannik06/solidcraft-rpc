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
static FONT: AtomicIsize = AtomicIsize::new(0);
static WORKER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

const MAIN_CLASS: &str = "SolidCraftRpcMain";
const SETTINGS_CLASS: &str = "SolidCraftRpcSettings";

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

        TASKBAR_CREATED.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), Ordering::Relaxed);

        let hwnd = CreateWindowExW(
            0, wide(MAIN_CLASS).as_ptr(), wide("SolidCraft RPC").as_ptr(), 0,
            0, 0, 0, 0, null_mut(), null_mut(), hinst, null(),
        );
        add_tray(hwnd);

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            let sw = SETTINGS_WND.load(Ordering::Relaxed);
            if sw != 0 && IsDialogMessageW(sw as HWND, &msg) != 0 {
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
            child(hwnd, "STATIC", "Create one at discord.com/developers and upload a Rich Presence art asset named \"solidcraft\".", 0, 36, 98, 340, 34, 0);
            child(hwnd, "BUTTON", "Show the file name in my status", BS_AUTOCHECKBOX | WS_TABSTOP, 16, 142, 368, 22, ID_SHOW_NAME);
            child(hwnd, "BUTTON", "Start with Windows", BS_AUTOCHECKBOX | WS_TABSTOP, 16, 168, 368, 22, ID_AUTOSTART);
            child(hwnd, "BUTTON", "Check for new versions (contacts github.com)", BS_AUTOCHECKBOX | WS_TABSTOP, 16, 194, 368, 22, ID_UPDATES);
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
