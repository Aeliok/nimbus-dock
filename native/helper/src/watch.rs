//! Watchers: windows, full screen, tray, keys, clipboard, mouse
use crate::{event, live, lock, shell, sys, taskbar, tray, win};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::Duration;
use windows_sys::Win32::Foundation::POINT;
use windows_sys::w;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

/// the dock's strip: its inner edge, left, right, and whether it is at the top of the screen
pub static ZONE: Mutex<Option<([i32; 3], bool)>> = Mutex::new(None);
/// report mouse presses (a panel is open, or the cursor is over the dock)
pub static CLICKS: AtomicBool = AtomicBool::new(false);

/// the main loop has gone round since this was last looked at
pub static ALIVE: AtomicBool = AtomicBool::new(false);

fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}
fn cursor() -> Option<(i32, i32)> {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) != 0 }.then_some((p.x, p.y))
}

pub fn start() {
    std::thread::spawn(clicks);
    std::thread::spawn(moves);
    live::start_meter();
    std::thread::spawn(main_loop);
}

/// mouse buttons pressed anywhere while a Nimbus panel is open, so a click outside closes it
/// (polled, not hooked: a low-level mouse hook can make the cursor stutter)
fn clicks() {
    let mut was = 0;
    loop {
        pause(if CLICKS.load(SeqCst) { 10 } else { 150 });
        // 1 = left, 2 = right, 4 = middle
        let down = [(1, 1), (2, 2), (4, 4)].iter().filter(|(vk, _)| unsafe { GetAsyncKeyState(*vk) as u16 & 0x8000 != 0 }).fold(0, |a, (_, b)| a | b);
        let pressed = down & !was;
        if CLICKS.load(SeqCst) && pressed != 0 {
            let (x, y) = cursor().unwrap_or((0, 0));
            event("mousedown", json!({ "x": x, "y": y, "b": pressed }));
        }
        was = down;
    }
}
/// the cursor moved: Nimbus's main process checks where it is only then, instead of polling all the time
fn moves() {
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL) };
    let mut last = None;
    loop {
        pause(16);
        let p = cursor();
        if p.is_some() && p != last {
            last = p;
            event("cursor", Value::Null);
        }
    }
}

/// password managers mark what they copy: Windows' own history leaves it out, and so does Nimbus
fn clip_private() -> bool {
    unsafe {
        let has = |name| IsClipboardFormatAvailable(RegisterClipboardFormatW(name)) != 0;
        if has(w!("ExcludeClipboardContentFromMonitorProcessing")) || has(w!("Clipboard Viewer Ignore")) {
            return true;
        }
        // this one holds a number: 0 = keep it out
        let id = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
        if IsClipboardFormatAvailable(id) == 0 {
            return false;
        }
        // another program may have it open for a moment; if it can't be read, it's treated as private
        for _ in 0..10 {
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                let h = GetClipboardData(id);
                let p = if h.is_null() || GlobalSize(h) < 4 { std::ptr::null_mut() } else { GlobalLock(h) };
                let keep = !p.is_null() && (p as *const u32).read_unaligned() != 0;
                if !p.is_null() {
                    GlobalUnlock(h);
                }
                CloseClipboard();
                return !keep;
            }
            pause(10);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GMEM_MOVEABLE};
    #[link(name = "user32", kind = "raw-dylib")]
    extern "system" {
        fn CreateWindowStationW(name: *const u16, flags: u32, access: u32, security: *const u8) -> HANDLE;
        fn SetProcessWindowStation(station: HANDLE) -> i32;
    }
    unsafe fn put(formats: &[(*const u16, u32)]) {
        assert!(OpenClipboard(std::ptr::null_mut()) != 0);
        EmptyClipboard();
        for &(name, value) in formats {
            let h = GlobalAlloc(GMEM_MOVEABLE, 4);
            *(GlobalLock(h) as *mut u32) = value;
            GlobalUnlock(h);
            assert!(!SetClipboardData(RegisterClipboardFormatW(name), h).is_null());
        }
        CloseClipboard();
    }
    /// on a window station of its own, which has its own clipboard: the user's is never touched
    #[test]
    fn copied_passwords_are_left_out() {
        unsafe {
            let station = CreateWindowStationW(std::ptr::null(), 0, 0x37F, std::ptr::null());
            assert!(!station.is_null() && SetProcessWindowStation(station) != 0);
            put(&[(w!("Something else"), 1)]);
            assert!(!clip_private());
            put(&[(w!("ExcludeClipboardContentFromMonitorProcessing"), 0)]);
            assert!(clip_private());
            put(&[(w!("CanIncludeInClipboardHistory"), 0)]);
            assert!(clip_private());
            put(&[(w!("CanIncludeInClipboardHistory"), 1)]);
            assert!(!clip_private());
        }
    }
}

/// true when the value changed
struct Changes<T: PartialEq>(T);
impl<T: PartialEq> Changes<T> {
    fn set(&mut self, v: T) -> bool {
        let c = self.0 != v;
        self.0 = v;
        c
    }
}
fn main_loop() {
    let (mut fs, mut cov) = (Changes(false), Changes(false));
    let (mut wins, mut desk) = (Changes(Value::Null), Changes(Value::Null));
    let (mut tray_ver, mut start_ver, mut app_ver) = (Changes(-1), Changes(0), Changes(0));
    let mut clip = Changes(unsafe { GetClipboardSequenceNumber() });
    let (mut ticker, mut tick) = (live::Ticker::default(), 0u64);
    loop {
        ALIVE.store(true, SeqCst);
        taskbar::keep_hidden();
        win::track();
        let f = win::fullscreen();
        if fs.set(f) {
            event("fullscreen", json!(f));
        }
        let c = win::covers(*lock(&ZONE));
        if cov.set(c) {
            event("covered", json!(c));
        }
        let w = win::list();
        if wins.set(w) {
            event("windows", wins.0.clone());
        }
        if tray_ver.set(tray::VERSION.load(SeqCst)) {
            event("tray", tray::list());
        }
        if start_ver.set(shell::START_PRESSES.load(SeqCst)) {
            event("startkey", Value::Null);
        }
        if app_ver.set(shell::APPKEY_SEQ.load(SeqCst)) {
            event("appkey", json!(shell::APPKEY.load(SeqCst)));
        }
        let keys: Vec<_> = lock(&shell::HOTKEYS).drain(..).collect();
        for k in keys {
            event("winkey", json!(k));
        }
        if clip.set(unsafe { GetClipboardSequenceNumber() }) && !clip_private() {
            event("clip", Value::Null);
        }
        ticker.tick(tick);
        tick += 1;
        if tick % 6 == 0 && desk.set(sys::desktops()) {
            event("desktops", desk.0.clone());
        }
        pause(120);
    }
}
