//! Nimbus's place in the Windows shell: tray host, keyboard hook, minimize animation, reserved band.
//! One thread owns the windows and hooks; the rest of the helper talks to it through the statics below.
use crate::{explorer, live, lock, log, switch, taskbar, tray, win};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicIsize, AtomicU32, AtomicU64, Ordering::SeqCst};
use std::sync::Mutex;
use windows_sys::w;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{keybd_event, GetAsyncKeyState};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const WM_NIMBUS_START: u32 = WM_APP + 1;
/// the main dock window
pub static SELF: AtomicI64 = AtomicI64::new(0);
pub static HOTKEYS_ON: AtomicBool = AtomicBool::new(true);
pub static KBHOOK_ON: AtomicBool = AtomicBool::new(true);
pub static START_PRESSES: AtomicI32 = AtomicI32::new(0);
pub static APPKEY_SEQ: AtomicI32 = AtomicI32::new(0);
pub static APPKEY: AtomicI32 = AtomicI32::new(0);
pub static HOTKEYS: Mutex<VecDeque<&'static str>> = Mutex::new(VecDeque::new());
static ME: AtomicIsize = AtomicIsize::new(0);
static BAND: AtomicIsize = AtomicIsize::new(0);
static HOOK_TARGET: AtomicIsize = AtomicIsize::new(0);
static KB_HOOK: AtomicIsize = AtomicIsize::new(0);
static LOWERED: AtomicI32 = AtomicI32::new(0);
static SHELL_MSG: AtomicU32 = AtomicU32::new(0);
static TICKS: AtomicU32 = AtomicU32::new(0);

// Windows' own Start may open until this moment, because Nimbus itself asked for it
static ALLOW_UNTIL: AtomicU64 = AtomicU64::new(0);
pub fn allow_start(ms: u64) {
    ALLOW_UNTIL.store(unsafe { GetTickCount64() } + ms, SeqCst);
}
pub fn start_allowed() -> bool {
    unsafe { GetTickCount64() < ALLOW_UNTIL.load(SeqCst) }
}

pub fn start() {
    std::thread::spawn(|| unsafe { run() });
}
unsafe fn make(class: *const u16, ex: u32, style: u32) -> HWND {
    let inst = GetModuleHandleW(null());
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = Some(wndproc);
    wc.hInstance = inst;
    wc.lpszClassName = class;
    RegisterClassW(&wc);
    CreateWindowExW(ex, class, w!(""), style, 0, 0, 0, 0, null_mut(), null_mut(), inst, null())
}
unsafe fn ask_for_tray_icons() {
    PostMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("TaskbarCreated")), 0, 0);
}
unsafe fn run() {
    crate::com::init_sta();
    let me = make(w!("Shell_TrayWnd"), WS_EX_TOPMOST | WS_EX_TOOLWINDOW, WS_POPUP);
    ME.store(me as isize, SeqCst);
    keep_on_top();
    SetTimer(me, 1, 2000, None);
    // ITaskbarList3 (progress on taskbar buttons) talks to the window named in the tray's "TaskbandHWND" property
    let band = make(w!("MSTaskSwWClass"), WS_EX_TOOLWINDOW, 0);
    BAND.store(band as isize, SeqCst);
    if !band.is_null() {
        SetPropW(me, w!("TaskbandHWND"), band as _);
    }
    // NimbusHook.dll, inside Explorer, sends the Windows key here (see explorer.rs)
    let target = make(w!("NimbusHookTarget"), WS_EX_TOOLWINDOW, 0);
    HOOK_TARGET.store(target as isize, SeqCst);
    explorer::init(target as isize);
    // when Nimbus runs with more rights than an app (started by the installer as administrator), Windows drops the app's
    // tray and taskbar-button messages unless they're allowed explicitly
    for m in [WM_COPYDATA, WM_USER + 64, WM_USER + 65, WM_USER + 79, WM_USER + 85] {
        ChangeWindowMessageFilterEx(me, m, MSGFLT_ALLOW, null_mut());
        ChangeWindowMessageFilterEx(band, m, MSGFLT_ALLOW, null_mut());
    }
    SHELL_MSG.store(RegisterWindowMessageW(w!("SHELLHOOK")), SeqCst);
    RegisterShellHookWindow(me);
    // window shown; foreground change; lock screen, UAC prompt, Ctrl+Alt+Del
    for ev in [EVENT_OBJECT_SHOW, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_DESKTOPSWITCH] {
        SetWinEventHook(ev, ev, null_mut(), Some(on_win_event), 0, 0, WINEVENT_SKIPOWNPROCESS);
    }
    install_kb_hook();
    // apps register their tray icons again: now we receive them (and forward them to Explorer)
    ask_for_tray_icons();
    let mut m: MSG = std::mem::zeroed();
    while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
        TranslateMessage(&m);
        DispatchMessageW(&m);
    }
}

fn place(after: HWND) {
    let me = ME.load(SeqCst);
    if me != 0 {
        unsafe { SetWindowPos(me as _, after, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE) };
    }
}
/// Shell_NotifyIcon and SHAppBarMessage go to the first Shell_TrayWnd in Z order
fn keep_on_top() {
    place(HWND_TOPMOST);
}
/// runs `f` while Explorer's own taskbar is the first one, so shell calls reach it
pub fn to_explorer<T>(f: impl FnOnce() -> T) -> T {
    LOWERED.fetch_add(1, SeqCst);
    place(HWND_BOTTOM);
    let r = f();
    if LOWERED.fetch_sub(1, SeqCst) == 1 {
        keep_on_top();
    }
    r
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_TIMER {
        on_timer();
        return 0;
    }
    let sm = SHELL_MSG.load(SeqCst);
    if sm != 0 && m == sm {
        match w & 0xFFFF {
            0x8006 => live::attention(l as i64, true), // HSHELL_FLASH: the app wants attention
            4 | 0x8004 => live::attention(l as i64, false), // activated
            _ => {}
        }
        return min_rect(w, l);
    }
    if !h.is_null() && h as isize == HOOK_TARGET.load(SeqCst) {
        if m == WM_NIMBUS_START && taskbar::HIDDEN.load(SeqCst) {
            START_PRESSES.fetch_add(1, SeqCst); // Windows key or Ctrl+Esc, caught inside Explorer
        }
        return DefWindowProcW(h, m, w, l);
    }
    if !h.is_null() && h as isize == BAND.load(SeqCst) {
        const VALUE: u32 = WM_USER + 64;
        const STATE: u32 = WM_USER + 65;
        const OVERLAY: u32 = WM_USER + 79;
        match m {
            VALUE => live::set_progress(w as i64, None, Some(l as i64)),
            STATE => live::set_progress(w as i64, Some(l as i32), None),
            OVERLAY => live::set_overlay(w as i64, l), // SetOverlayIcon (+85 brings its description): Discord's unread badge, etc.
            m if m >= WM_USER => live::note(m),
            _ => {}
        }
        return 0;
    }
    if m == WM_COPYDATA {
        tray::from_copy_data(l);
        let ex = taskbar::primary();
        let mut res = 0usize;
        if !ex.is_null() && SendMessageTimeoutW(ex, m, w, l, SMTO_ABORTIFHUNG, 2000, &mut res) != 0 {
            return res as isize;
        }
        return 1;
    }
    DefWindowProcW(h, m, w, l)
}
unsafe fn on_timer() {
    if LOWERED.load(SeqCst) == 0 {
        keep_on_top();
    }
    tray::cleanup();
    explorer::update();
    let t = TICKS.fetch_add(1, SeqCst) + 1;
    // apps that were still starting when Nimbus asked for their tray icons get asked once more
    if t == 6 {
        ask_for_tray_icons();
    }
    // Windows quietly drops a keyboard hook that was slow to answer (often while a game is running): put it back every
    // 20 s; in safe mode it's removed
    let (on, old) = (KBHOOK_ON.load(SeqCst) || switch::ON.load(SeqCst), KB_HOOK.load(SeqCst));
    if !on && old != 0 {
        UnhookWindowsHookEx(old as _);
        KB_HOOK.store(0, SeqCst);
        log("keyboard hook off");
    } else if on && (old == 0 || t % 10 == 0) {
        install_kb_hook();
        if old != 0 {
            UnhookWindowsHookEx(old as _);
        }
    }
}
unsafe fn install_kb_hook() {
    KB_HOOK.store(SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb_hook), GetModuleHandleW(null()), 0) as isize, SeqCst);
}

/// Windows' own Start or Search opened anyway (the key went to an app running as administrator, which the keyboard
/// hook can't see): close it and open Nimbus instead. Not when Nimbus itself asked for Windows' Start.
fn start_fallback(h: HWND) {
    if !KBHOOK_ON.load(SeqCst) || start_allowed() {
        return; // in safe mode the Windows key belongs to Windows again
    }
    let exe = win::exe_path(win::pid_of(h)).rsplit('\\').next().unwrap_or("").to_ascii_lowercase();
    let start = exe == "startmenuexperiencehost.exe";
    let search = (exe == "searchhost.exe" || exe == "searchapp.exe") && HOTKEYS_ON.load(SeqCst);
    if !start && !search {
        return;
    }
    win::tap(0x1B); // Esc closes it
    log(format!("Windows {} opened behind Nimbus's back: showing Nimbus instead", if start { "Start" } else { "Search" }));
    if start {
        START_PRESSES.fetch_add(1, SeqCst);
    } else {
        lock(&HOTKEYS).push_back("S");
    }
}
unsafe extern "system" fn on_win_event(_: HWINEVENTHOOK, ev: u32, h: HWND, obj: i32, _child: i32, _thread: u32, _time: u32) {
    if ev == EVENT_SYSTEM_DESKTOPSWITCH {
        switch::give_up();
        *lock(&KEYS) = Keys { win_down: false, alone: false }; // keys released over there never reach the keyboard hook
        return;
    }
    if !taskbar::HIDDEN.load(SeqCst) || obj != 0 {
        return;
    }
    if ev == EVENT_SYSTEM_FOREGROUND {
        start_fallback(h);
    }
    if ev == EVENT_OBJECT_SHOW && !matches!(win::class_of(h).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
        return;
    }
    taskbar::keep_hidden();
}

// Windows key alone → Nimbus Start; Win+1…9 → dock apps; Win+A/N/V/S → panels. Other combinations go to Windows.
#[derive(Debug, PartialEq, Clone, Copy)]
enum Act {
    /// not ours: Windows gets the key
    Pass,
    /// ours, nothing more to do (a key going back up)
    Swallow,
    Start,
    App(i32),
    Panel(&'static str),
}
/// what the keyboard hook remembers between one key and the next
struct Keys {
    win_down: bool,
    alone: bool,
}
impl Keys {
    fn press(&mut self, vk: u32, down: bool, win_held: bool, mods: bool, hotkeys: bool) -> Act {
        let is_win = vk == 0x5B || vk == 0x5C;
        // the release of the Windows key can be missed (Win+L, an app running as administrator): never trust win_down alone,
        // or plain digits and letters would keep opening Nimbus. During the first press Windows doesn't report it as held yet
        if self.win_down && !is_win && !win_held {
            *self = Keys { win_down: false, alone: false };
        }
        if is_win {
            if down {
                if !self.win_down || !win_held {
                    *self = Keys { win_down: true, alone: true };
                }
            } else if std::mem::take(&mut self.win_down) && self.alone {
                return Act::Start;
            }
            return Act::Pass;
        }
        let ours = match vk {
            _ if !self.win_down => None,
            0x31..=0x39 => Some(Act::App(vk as i32 - 0x30)),
            _ if !hotkeys || mods => None,
            0x41 => Some(Act::Panel("A")),
            0x4E => Some(Act::Panel("N")),
            0x56 => Some(Act::Panel("V")),
            0x53 | 0x51 => Some(Act::Panel("S")), // Win+S and Win+Q: search
            _ => None,
        };
        if down || ours.is_some() {
            self.alone = false;
        }
        match ours {
            Some(a) if down => a,
            Some(_) => Act::Swallow,
            None => Act::Pass,
        }
    }
}
static KEYS: Mutex<Keys> = Mutex::new(Keys { win_down: false, alone: false });
fn held(vk: i32) -> bool {
    unsafe { GetAsyncKeyState(vk) as u16 & 0x8000 != 0 }
}
/// a neutral key: Windows sees a combination and doesn't open its own Start
fn mask() {
    win::tap(0xE8);
}
unsafe extern "system" fn kb_hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        let k = &*(l as *const KBDLLHOOKSTRUCT);
        let down = w as u32 == WM_KEYDOWN || w as u32 == WM_SYSKEYDOWN;
        if switch::ON.load(SeqCst) && switch::key(k.vkCode, down, k.flags & LLKHF_ALTDOWN != 0) {
            return 1;
        }
        if taskbar::HIDDEN.load(SeqCst) && KBHOOK_ON.load(SeqCst) && on_key(k, w as u32) {
            return 1;
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}
/// true: the key is Nimbus's and Windows doesn't get it
fn on_key(k: &KBDLLHOOKSTRUCT, msg: u32) -> bool {
    let vk = k.vkCode;
    let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    if live::OSD.load(SeqCst) && (0xAD..=0xAF).contains(&vk) {
        // volume keys: Nimbus changes the volume and shows it, Windows' own pop-up doesn't appear.
        // Injected ones too: keyboard software (Logitech G Hub, Razer…) sends the volume keys that way
        if down {
            live::volume_key(vk);
        }
        return true;
    }
    if k.flags & LLKHF_INJECTED != 0 {
        return false;
    }
    let (win_held, mods) = (held(0x5B) || held(0x5C), held(0x10) || held(0x11) || held(0x12));
    // the lock is released before sending keys: they come back through this same hook
    let act = lock(&KEYS).press(vk, down, win_held, mods, HOTKEYS_ON.load(SeqCst));
    match act {
        Act::Pass => return false,
        Act::Swallow => {}
        Act::Start => {
            mask();
            unsafe { keybd_event(vk as u8, 0, 2, 0) };
            START_PRESSES.fetch_add(1, SeqCst);
        }
        Act::App(n) => {
            mask();
            APPKEY.store(n, SeqCst);
            APPKEY_SEQ.fetch_add(1, SeqCst);
        }
        Act::Panel(p) => {
            mask();
            lock(&HOTKEYS).push_back(p);
        }
    }
    true
}

// minimize animation towards the app's icon in the dock
struct MinRects {
    of: Option<HashMap<i64, RECT>>,
    default: Option<RECT>,
}
static MIN_RECTS: Mutex<MinRects> = Mutex::new(MinRects { of: None, default: None });
fn rect(r: &[i64]) -> RECT {
    RECT { left: r[0] as i32, top: r[1] as i32, right: r[2] as i32, bottom: r[3] as i32 }
}
pub fn set_min_rects(hws: &[i64], r: &[i64], d: &[i64]) {
    let mut m = lock(&MIN_RECTS);
    m.of = Some(hws.iter().zip(r.chunks_exact(4)).map(|(&h, r)| (h, rect(r))).collect());
    m.default = (d.len() == 4).then(|| rect(d));
}
/// where a window goes when minimized: its icon, or the whole dock if it has none there
pub fn icon_of(h: i64) -> Option<RECT> {
    let m = lock(&MIN_RECTS);
    m.of.as_ref().and_then(|x| x.get(&h).copied()).or(m.default)
}
/// what HSHELL_GETMINRECT points to: the rectangle is made of 16-bit numbers, whatever SHELLHOOKINFO's declaration says
/// (with 32-bit ones Windows read a spot of no height at the top of the screen, and windows vanished where they were)
#[repr(C)]
struct ShellHookInfo {
    hwnd: HWND,
    rc: [i16; 4],
}
unsafe fn min_rect(w: WPARAM, l: LPARAM) -> LRESULT {
    if w & 0x7FFF != 5 || l == 0 {
        return 0; // only HSHELL_GETMINRECT
    }
    let info = &mut *(l as *mut ShellHookInfo);
    match icon_of(info.hwnd as i64) {
        Some(r) => {
            info.rc = [r.left, r.top, r.right, r.bottom].map(|v| v.clamp(i16::MIN as i32, i16::MAX as i32) as i16);
            1
        }
        None => 0,
    }
}

// reserved band at the bottom (like the taskbar) or at the top: maximized windows stop at the dock
static APPBAR: AtomicBool = AtomicBool::new(false);
pub fn appbar(left: i32, right: i32, edge: i32, height: i32, top: bool) -> Value {
    let mut d = taskbar::bar_data(win::hwnd(SELF.load(SeqCst)));
    d.uCallbackMessage = WM_APP + 77;
    to_explorer(|| unsafe {
        if !APPBAR.swap(true, SeqCst) {
            SHAppBarMessage(ABM_NEW, &mut d);
        }
        d.uEdge = if top { ABE_TOP } else { ABE_BOTTOM };
        d.rc = if top { RECT { left, top: edge, right, bottom: edge + height } } else { RECT { left, top: edge - height, right, bottom: edge } };
        SHAppBarMessage(ABM_QUERYPOS, &mut d);
        if top {
            d.rc.bottom = d.rc.top + height;
        } else {
            d.rc.top = d.rc.bottom - height;
        }
        SHAppBarMessage(ABM_SETPOS, &mut d);
    });
    json!({ "top": d.rc.top, "bottom": d.rc.bottom })
}
pub fn appbar_remove() {
    let me = SELF.load(SeqCst);
    if me != 0 && APPBAR.swap(false, SeqCst) {
        let mut d = taskbar::bar_data(win::hwnd(me));
        to_explorer(|| unsafe { SHAppBarMessage(ABM_REMOVE, &mut d) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const WIN: u32 = 0x5B;
    /// keys as (code, down), with what Windows says is held at that moment
    fn play(keys: &[(u32, bool, bool)], mods: bool, hotkeys: bool) -> Vec<Act> {
        let mut k = Keys { win_down: false, alone: false };
        keys.iter().map(|&(vk, down, held)| k.press(vk, down, held, mods, hotkeys)).collect()
    }
    #[test]
    fn windows_key_alone_opens_start_once() {
        assert_eq!(play(&[(WIN, true, false), (WIN, true, true), (WIN, true, true), (WIN, false, true)], false, true), [Act::Pass, Act::Pass, Act::Pass, Act::Start]);
    }
    #[test]
    fn digits_open_apps_and_not_start() {
        assert_eq!(play(&[(WIN, true, false), (0x31, true, true), (0x31, false, true), (WIN, false, true)], false, true), [Act::Pass, Act::App(1), Act::Swallow, Act::Pass]);
    }
    #[test]
    fn letters_open_panels_unless_modified_or_off() {
        let k = [(WIN, true, false), (0x56, true, true), (0x56, false, true), (WIN, false, true)];
        assert_eq!(play(&k, false, true), [Act::Pass, Act::Panel("V"), Act::Swallow, Act::Pass]);
        assert_eq!(play(&k, true, true), [Act::Pass; 4]);
        assert_eq!(play(&k, false, false), [Act::Pass; 4]);
    }
    #[test]
    fn other_combinations_go_to_windows() {
        assert_eq!(play(&[(WIN, true, false), (0x45, true, true), (0x45, false, true), (WIN, false, true)], false, true), [Act::Pass; 4]);
    }
    #[test]
    fn typing_after_a_missed_release_is_left_alone() {
        // Win+L: the release happens on the lock screen, then digits and letters are typed
        assert_eq!(play(&[(WIN, true, false), (0x4C, true, true), (0x31, true, false), (0x31, false, false), (0x56, true, false)], false, true), [Act::Pass; 5]);
        // and the Windows key works again afterwards
        assert_eq!(play(&[(WIN, true, false), (0x4C, true, true), (WIN, true, false), (WIN, false, true)], false, true).last(), Some(&Act::Start));
    }
    #[test]
    fn plain_typing_is_never_touched() {
        assert_eq!(play(&[(0x31, true, false), (0x31, false, false), (0x41, true, false), (0x41, false, false)], false, true), [Act::Pass; 4]);
    }
}
