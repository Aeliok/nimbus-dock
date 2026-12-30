//! Windows' own taskbar: hidden while the dock replaces it, put back exactly as it was afterwards
use crate::{log, shell, win};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::SeqCst};
use std::time::Duration;
use windows_sys::w;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_BINARY};
use winreg::{RegKey, RegValue};

pub static HIDDEN: AtomicBool = AtomicBool::new(false);
/// Windows is shutting down / signing out: leave things for the next start
pub static SESSION_ENDING: AtomicBool = AtomicBool::new(false);
static PREV: AtomicI32 = AtomicI32::new(-1);

fn all_of(class: &str) -> Vec<HWND> {
    let (cls, mut v, mut h) = (win::wide(class), Vec::new(), null_mut());
    loop {
        h = unsafe { FindWindowExW(null_mut(), h, cls.as_ptr(), null()) };
        if h.is_null() {
            return v;
        }
        v.push(h);
    }
}
/// Explorer's real taskbar (Nimbus registers its own Shell_TrayWnd for the tray)
pub fn primary() -> HWND {
    let me = unsafe { GetCurrentProcessId() };
    all_of("Shell_TrayWnd").into_iter().find(|&h| win::pid_of(h) != me).unwrap_or(null_mut())
}
fn all() -> Vec<HWND> {
    let mut v = all_of("Shell_SecondaryTrayWnd");
    let p = primary();
    if !p.is_null() {
        v.push(p);
    }
    v
}
pub fn bar_data(h: HWND) -> APPBARDATA {
    let mut d: APPBARDATA = unsafe { std::mem::zeroed() };
    d.cbSize = size_of::<APPBARDATA>() as u32;
    d.hWnd = h;
    d
}
fn state() -> i32 {
    let mut d = bar_data(primary());
    shell::to_explorer(|| unsafe { SHAppBarMessage(ABM_GETSTATE, &mut d) as i32 })
}
fn set_state(s: i32) {
    let mut d = bar_data(primary());
    d.lParam = s as isize;
    shell::to_explorer(|| unsafe { SHAppBarMessage(ABM_SETSTATE, &mut d) });
}
fn visible(show: bool) {
    for t in all() {
        unsafe {
            SetWindowRgn(t, if show { null_mut() } else { CreateRectRgn(0, 0, 0, 0) }, 1);
            ShowWindow(t, if show { SW_SHOW } else { SW_HIDE });
        }
    }
    // NimbusHook.dll, inside Explorer, gives it back if Nimbus and this helper are both ended by force
    let p = primary();
    if !p.is_null() {
        unsafe {
            if show {
                RemovePropW(p, w!("NimbusHid"));
            } else {
                SetPropW(p, w!("NimbusHid"), (PREV.load(SeqCst).max(0) + 1) as usize as _);
            }
        }
    }
}
// the user's own taskbar setting, saved once: auto-hide is left on across restarts (so Windows' taskbar
// barely shows at sign-in) and only this value is put back when Nimbus is closed for good
fn saved() -> i32 {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Nimbus").and_then(|k| k.get_value::<u32, _>("TaskbarState")).map_or(-1, |v| v as i32)
}
fn save(v: i32) {
    let Ok((k, _)) = RegKey::predef(HKEY_CURRENT_USER).create_subkey("Software\\Nimbus") else { return };
    let _ = if v < 0 { k.delete_value("TaskbarState") } else { k.set_value("TaskbarState", &(v as u32)) };
}
// what Explorer reads when it starts: with auto-hide written there, the taskbar isn't drawn at the next sign-in
fn at_next_start(auto_hide: bool) {
    const AT: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer";
    for key in ["StuckRects3", "MMStuckRects3"] {
        let Ok(k) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(format!(r"{AT}\{key}"), KEY_READ | KEY_SET_VALUE) else { continue };
        let vals: Vec<_> = k.enum_values().flatten().collect();
        for (name, v) in vals {
            let mut b = v.bytes.to_vec();
            if v.vtype != REG_BINARY || b.len() < 12 {
                continue;
            }
            let new = if auto_hide { b[8] | 1 } else { b[8] & !1 };
            if new != b[8] {
                b[8] = new;
                let _ = k.set_raw_value(&name, &RegValue { bytes: b, vtype: REG_BINARY });
            }
        }
    }
}
/// The first thing at sign-in (NimbusHelper --signin <Nimbus.exe>): starts Nimbus and, until its own helper is in charge,
/// hides the taskbar the moment Explorer makes it. If Nimbus doesn't come up, the taskbar is given back.
pub fn signin(exe: &str) {
    let started = !exe.is_empty() && std::process::Command::new(exe).arg("--autostart").spawn().is_ok();
    if saved() < 0 {
        return; // the taskbar isn't replaced (setting off, safe mode, or never used)
    }
    let begin = std::time::Instant::now();
    let mut seen: Option<std::time::Instant> = None;
    while started && saved() >= 0 {
        let ours = unsafe { FindWindowW(win::wide("NimbusHookTarget").as_ptr(), null()) };
        if !ours.is_null() {
            seen.get_or_insert_with(std::time::Instant::now);
        }
        if seen.is_some_and(|t| t.elapsed().as_secs() >= 8) {
            return; // Nimbus looks after it from here
        }
        if seen.is_none() && begin.elapsed().as_secs() >= 30 {
            break;
        }
        let own = if ours.is_null() { 0 } else { win::pid_of(ours) };
        for h in [all_of("Shell_TrayWnd"), all_of("Shell_SecondaryTrayWnd")].concat() {
            if win::pid_of(h) != own && unsafe { IsWindowVisible(h) } != 0 {
                unsafe { ShowWindowAsync(h, SW_HIDE) };
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let prev = saved();
    if prev >= 0 {
        set_state(prev);
        at_next_start(prev & 1 != 0);
        save(-1);
    }
    visible(true);
}
pub fn hide() {
    if !HIDDEN.load(SeqCst) {
        let (cur, was) = (state(), saved());
        PREV.store(if was >= 0 { was } else { cur }, SeqCst);
        if was < 0 {
            save(cur);
        }
        // "auto-hide": the taskbar takes no space. Explorer only applies it while the taskbar is visible,
        // so it's shown for a moment only when it isn't auto-hiding already
        if cur & 1 == 0 {
            visible(true);
            set_state(1);
            std::thread::sleep(Duration::from_millis(600));
        }
    }
    HIDDEN.store(true, SeqCst);
    visible(false);
    at_next_start(true);
}
pub fn show() {
    if !HIDDEN.swap(false, SeqCst) || SESSION_ENDING.load(SeqCst) {
        return;
    }
    let prev = PREV.load(SeqCst);
    if prev >= 0 {
        set_state(prev);
        at_next_start(prev & 1 != 0);
    }
    save(-1);
    visible(true);
}
pub fn keep_hidden() {
    if HIDDEN.load(SeqCst) && all().into_iter().any(|t| unsafe { IsWindowVisible(t) != 0 }) {
        visible(false);
    }
}
pub fn report() -> String {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut r as *mut _ as *mut _, 0) };
    let s = format!("taskbar: state={} work area={},{},{},{}", state(), r.left, r.top, r.right, r.bottom);
    log(s.clone());
    s
}
