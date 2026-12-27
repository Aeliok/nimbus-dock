//! The windows on the desktop: listing, activating, closing, keys
use crate::{explorer, fly, lock, shell};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicI64, Ordering::SeqCst};
use std::sync::Mutex;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmGetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::keybd_event;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub fn hwnd(v: i64) -> HWND {
    v as isize as HWND
}
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
/// text up to the first zero
pub fn text(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())])
}
pub fn foreground() -> i64 {
    unsafe { GetForegroundWindow() as i64 }
}
pub fn class_of(h: HWND) -> String {
    let mut b = [0u16; 128];
    let n = unsafe { GetClassNameW(h, b.as_mut_ptr(), 128) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}
fn is_shell_class(h: HWND) -> bool {
    matches!(class_of(h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}
pub fn pid_of(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, &mut pid) };
    pid
}
static EXES: Mutex<Option<HashMap<u32, String>>> = Mutex::new(None);
pub fn exe_path(pid: u32) -> String {
    let mut g = lock(&EXES);
    let cache = g.get_or_insert_with(HashMap::new);
    if let Some(p) = cache.get(&pid) {
        return p.clone();
    }
    if cache.len() > 500 {
        cache.clear();
    }
    let mut p = String::new();
    unsafe {
        let ph = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if !ph.is_null() {
            let mut b = [0u16; 1024];
            let mut n = b.len() as u32;
            if QueryFullProcessImageNameW(ph, 0, b.as_mut_ptr(), &mut n) != 0 {
                p = String::from_utf16_lossy(&b[..n as usize]);
            }
            CloseHandle(ph);
        }
    }
    cache.insert(pid, p.clone());
    p
}
pub fn same_text(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || a.to_lowercase() == b.to_lowercase()
}

pub static LAST_FG: AtomicI64 = AtomicI64::new(0);
static SELF_EXE: Mutex<String> = Mutex::new(String::new());
pub fn set_self_exe(s: &str) {
    *lock(&SELF_EXE) = s.to_string();
}
/// Nimbus's own windows (docks, popups) are not user apps
pub fn ours(h: HWND) -> bool {
    if h as i64 == shell::SELF.load(SeqCst) {
        return true;
    }
    let me = lock(&SELF_EXE).clone();
    !me.is_empty() && same_text(&exe_path(pid_of(h)), &me)
}
pub fn track() {
    let h = unsafe { GetForegroundWindow() };
    if !h.is_null() && !ours(h) {
        LAST_FG.store(h as i64, SeqCst);
    }
}

pub fn monitor_of(h: HWND) -> Option<MONITORINFO> {
    unsafe { monitor_info(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)) }
}
pub unsafe fn monitor_info(m: HMONITOR) -> Option<MONITORINFO> {
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    (GetMonitorInfoW(m, &mut mi) != 0).then_some(mi)
}
pub fn rect_of(h: HWND) -> RECT {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe { GetWindowRect(h, &mut r) };
    r
}

/// The same windows the Windows taskbar shows (Alt+Tab rules)
pub fn list() -> Value {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let list = &mut *(l as *mut Vec<Value>);
        if let Some(v) = describe(h) {
            list.push(v);
        }
        1
    }
    let mut v: Vec<Value> = Vec::new();
    unsafe { EnumWindows(Some(each), &mut v as *mut _ as LPARAM) };
    Value::Array(v)
}
pub fn is_app(h: HWND) -> bool {
    unsafe { describe(h).is_some() }
}
unsafe fn describe(h: HWND) -> Option<Value> {
    if IsWindowVisible(h) == 0 || !GetWindow(h, GW_OWNER).is_null() || ours(h) {
        return None;
    }
    let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
    if ex & WS_EX_TOOLWINDOW != 0 || (ex & WS_EX_NOACTIVATE != 0 && ex & WS_EX_APPWINDOW == 0) {
        return None;
    }
    let mut cloaked = 0i32;
    if DwmGetWindowAttribute(h, 14, &mut cloaked as *mut _ as *mut _, 4) == 0 && cloaked != 0 {
        return None;
    }
    let len = GetWindowTextLengthW(h);
    if len == 0 || is_shell_class(h) {
        return None;
    }
    let pid = pid_of(h);
    let mut exe = exe_path(pid);
    if exe.to_ascii_lowercase().ends_with("applicationframehost.exe") {
        // a Store app inside its frame: the program is the one that owns the window within
        unsafe extern "system" fn child(ch: HWND, l: LPARAM) -> BOOL {
            let (pid, exe) = &mut *(l as *mut (u32, String));
            let cp = pid_of(ch);
            if cp == *pid {
                return 1;
            }
            *exe = exe_path(cp);
            0
        }
        let mut found = (pid, exe);
        EnumChildWindows(h, Some(child), &mut found as *mut _ as LPARAM);
        exe = found.1;
    }
    let mut t = vec![0u16; len as usize + 1];
    let n = GetWindowTextW(h, t.as_mut_ptr(), len + 1).max(0) as usize;
    // corner of the monitor the window is on (even when minimized): used by the multi-screen docks
    let (mx, my) = monitor_of(h).map_or((0, 0), |m| (m.rcMonitor.left, m.rcMonitor.top));
    Some(json!({ "hwnd": h as i64, "title": String::from_utf16_lossy(&t[..n]), "exe": exe, "min": IsIconic(h) != 0, "active": h as i64 == LAST_FG.load(SeqCst), "mx": mx, "my": my }))
}

pub fn tap(vk: u8) {
    unsafe {
        keybd_event(vk, 0, 0, 0);
        keybd_event(vk, 0, 2, 0);
    }
}
pub fn force_foreground(v: i64) {
    let h = hwnd(v);
    if h.is_null() {
        return;
    }
    unsafe {
        let (ft, ct) = (GetWindowThreadProcessId(GetForegroundWindow(), null_mut()), GetCurrentThreadId());
        AttachThreadInput(ct, ft, 1);
        BringWindowToTop(h);
        SetForegroundWindow(h);
        AttachThreadInput(ct, ft, 0);
        if GetForegroundWindow() != h {
            tap(0x12);
            SetForegroundWindow(h);
        }
        if GetForegroundWindow() != h {
            SwitchToThisWindow(h, 1); // last resort, like Alt+Tab
        }
    }
}
/// panel closed: bring back the last used app (if focus stayed on Nimbus)
pub fn refocus() {
    let (fg, last) = (unsafe { GetForegroundWindow() }, LAST_FG.load(SeqCst));
    if (fg.is_null() || ours(fg)) && last != 0 && unsafe { IsWindowVisible(hwnd(last)) != 0 && IsIconic(hwnd(last)) == 0 } {
        force_foreground(last);
    }
}
/// icon click: bring to front, restore if minimized, minimize if already active
pub fn activate(v: i64, toggle: bool) {
    let h = hwnd(v);
    unsafe {
        // pressed again while it's still flying: it turns round
        let flying = fly::state(v);
        if flying == Some(fly::Way::Out) && !toggle {
            // already on its way
        } else if flying == Some(fly::Way::In) || (flying.is_none() && IsIconic(h) != 0) {
            if !fly::restore(v) {
                ShowWindow(h, SW_RESTORE);
                force_foreground(v);
            }
        } else if flying.is_some() || (toggle && v == LAST_FG.load(SeqCst)) {
            if !fly::minimize(v) {
                ShowWindow(h, SW_MINIMIZE);
            }
        } else {
            force_foreground(v);
        }
    }
    LAST_FG.store(v, SeqCst);
}
pub fn close(v: i64) {
    unsafe { PostMessageW(hwnd(v), WM_CLOSE, 0, 0) };
}
pub fn keys(ks: &[u8]) {
    if matches!(ks.first(), Some(0x5B | 0x5C)) {
        shell::allow_start(3000); // Nimbus asked for Windows' Start
        explorer::claim(false);
    }
    unsafe {
        for &k in ks {
            keybd_event(k, 0, 0, 0);
        }
        for &k in ks.iter().rev() {
            keybd_event(k, 0, 2, 0);
        }
    }
}
pub fn fullscreen() -> bool {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_null() || ours(h) || IsZoomed(h) != 0 || IsWindowVisible(h) == 0 {
            return false;
        }
        if GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0 || is_shell_class(h) {
            return false;
        }
        let r = rect_of(h);
        monitor_of(h).is_some_and(|m| r.left <= m.rcMonitor.left && r.top <= m.rcMonitor.top && r.right >= m.rcMonitor.right && r.bottom >= m.rcMonitor.bottom)
    }
}
/// any foreground app window reaching down into the dock area (the desktop and the shell don't count)
pub fn covers(zone: Option<[i32; 3]>) -> bool {
    let Some([top, left, right]) = zone else { return false };
    unsafe {
        let h = GetForegroundWindow();
        if h.is_null() || ours(h) || IsWindowVisible(h) == 0 || IsIconic(h) != 0 || is_shell_class(h) {
            return false;
        }
        let r = rect_of(h);
        r.bottom > top + 2 && r.top < top && r.right > left && r.left < right
    }
}
