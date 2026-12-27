//! Minimized windows fly into their icon in the dock, and out of it again.
//! A pane of glass over the screen, there only while something moves, shows the picture of the window that DWM keeps; the
//! window itself goes away underneath. One thread owns it all; the others ask through `minimize` and `restore`.
use crate::{event, lock, log, shell, win};
use serde_json::json;
use std::collections::HashMap;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::w;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL};
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

const IN_MS: f64 = 300.0;
const OUT_MS: f64 = 240.0;

static ON: AtomicBool = AtomicBool::new(false);
static STAGE: AtomicIsize = AtomicIsize::new(0);
static REQUESTS: Mutex<Vec<(i64, Way)>> = Mutex::new(Vec::new());
/// what is in the air, and where it's going
static AIR: Mutex<Option<HashMap<i64, Way>>> = Mutex::new(None);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Way {
    In,
    Out,
}

// ---------------------------------------------------------------- on and off
/// Windows' own minimize and maximize animation. Changed for this session only, never written to the user's settings:
/// the registry always holds what the user chose.
fn windows_animation(on: bool) {
    let mut a = ANIMATIONINFO { cbSize: size_of::<ANIMATIONINFO>() as u32, iMinAnimate: on as i32 };
    unsafe { SystemParametersInfoW(SPI_SETANIMATION, a.cbSize, &mut a as *mut _ as _, 0) };
}
fn wanted_by_user() -> bool {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey("Control Panel\\Desktop\\WindowMetrics").and_then(|k| k.get_value::<String, _>("MinAnimate")).map_or(true, |v| v != "0")
}
pub fn set(on: bool) {
    if !wanted_by_user() {
        ON.store(false, SeqCst); // animations are off in Windows: ours too
        return;
    }
    let on = on && STAGE.load(SeqCst) != 0;
    if ON.swap(on, SeqCst) != on {
        windows_animation(!on);
        log(format!("windows fly into the dock: {on}"));
    }
}

// ---------------------------------------------------------------- asking
pub fn state(h: i64) -> Option<Way> {
    lock(&AIR).as_ref().and_then(|a| a.get(&h).copied())
}
fn ask(h: i64, way: Way) -> bool {
    if !ON.load(SeqCst) || (state(h).is_none() && (shell::icon_of(h).is_none() || !flies(win::hwnd(h)))) {
        return false;
    }
    lock(&AIR).get_or_insert_with(HashMap::new).insert(h, way);
    lock(&REQUESTS).push((h, way));
    unsafe { PostMessageW(STAGE.load(SeqCst) as HWND, WM_NULL, 0, 0) };
    true
}
/// false: not animated, do it the plain way
pub fn minimize(h: i64) -> bool {
    ask(h, Way::In)
}
pub fn restore(h: i64) -> bool {
    ask(h, Way::Out)
}
/// not over a game: a window as large as its screen (and not simply maximized) is left alone
fn flies(h: HWND) -> bool {
    let r = win::rect_of(h);
    let full = unsafe { IsIconic(h) == 0 && IsZoomed(h) == 0 } && win::monitor_of(h).is_some_and(|m| r.left <= m.rcMonitor.left && r.top <= m.rcMonitor.top && r.right >= m.rcMonitor.right && r.bottom >= m.rcMonitor.bottom);
    !full
}

// ---------------------------------------------------------------- where a window is
/// the window as it's seen, and the invisible border around it (left, top, right, bottom)
#[derive(Clone, Copy)]
struct Place {
    seen: RECT,
    border: [i32; 4],
}
fn place(h: HWND) -> Option<Place> {
    let (mut s, w) = (RECT { left: 0, top: 0, right: 0, bottom: 0 }, win::rect_of(h));
    let ok = unsafe { IsIconic(h) == 0 && DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS as u32, &mut s as *mut _ as _, 16) == 0 };
    (ok && s.right - s.left > 20 && s.bottom - s.top > 20).then_some(Place { seen: s, border: [s.left - w.left, s.top - w.top, w.right - s.right, w.bottom - s.bottom].map(|v| v.max(0)) })
}
/// minimized before Nimbus ever saw it: where Windows will put it back
fn place_when_back(h: HWND) -> Option<Place> {
    unsafe {
        let mut p: WINDOWPLACEMENT = std::mem::zeroed();
        p.length = size_of::<WINDOWPLACEMENT>() as u32;
        if GetWindowPlacement(h, &mut p) == 0 {
            return None;
        }
        let m = win::monitor_of(h)?;
        if p.flags & WPF_RESTORETOMAXIMIZED != 0 {
            return Some(Place { seen: m.rcWork, border: [0; 4] });
        }
        let (r, dx, dy) = (p.rcNormalPosition, m.rcWork.left - m.rcMonitor.left, m.rcWork.top - m.rcMonitor.top);
        (r.right - r.left > 20 && r.bottom - r.top > 20).then_some(Place { seen: RECT { left: r.left + dx, top: r.top + dy, right: r.right + dx, bottom: r.bottom + dy }, border: [0; 4] })
    }
}

// ---------------------------------------------------------------- the movement
fn ease(t: f64) -> f64 {
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (2.0 - 2.0 * t).powi(3) / 2.0 }
}
/// p: 0 = on the window, 1 = in the icon. Gives left, top, width, height and opacity
fn shape(from: &RECT, icon: &RECT, p: f64) -> ([f64; 4], u8) {
    let (w, h) = ((from.right - from.left) as f64, (from.bottom - from.top) as f64);
    let end = ((icon.right - icon.left).min(icon.bottom - icon.top) as f64 * 0.8 / w.max(h)).clamp(0.005, 0.9);
    // the same proportion is lost every instant: to the eye the size changes evenly
    let s = end.powf(ease(p));
    let along = (1.0 - s) / (1.0 - end);
    let mid = |a: i32, b: i32| (a + b) as f64 / 2.0;
    let (x0, y0, x1, y1) = (mid(from.left, from.right), mid(from.top, from.bottom), mid(icon.left, icon.right), mid(icon.top, icon.bottom));
    // sideways a little earlier than down: it curves into the bar
    let (x, y) = (x0 + (x1 - x0) * along, y0 + (y1 - y0) * along.powf(1.25));
    ([x - w * s / 2.0, y - h * s / 2.0, w * s, h * s], (255.0 * (1.0 - ((p - 0.72) / 0.28).clamp(0.0, 1.0))) as u8)
}

/// A browser throws its picture away while minimized and shows black until it has painted again. What's on screen at the
/// end of the flight is copied and held still over the window for that moment, then fades.
struct Curtain(HWND);
const HOLD_MS: f64 = 130.0;
const FADE_MS: f64 = 80.0;
impl Curtain {
    unsafe fn new(r: &RECT) -> Option<Curtain> {
        let (at, size) = (POINT { x: r.left, y: r.top }, SIZE { cx: r.right - r.left, cy: r.bottom - r.top });
        let h = CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("NimbusFlight"), w!(""), WS_POPUP, at.x, at.y, size.cx, size.cy, null_mut(), null_mut(), GetModuleHandleW(null()), null());
        if h.is_null() {
            return None;
        }
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, size.cx, size.cy);
        let old = SelectObject(dc, bmp as _);
        let b = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: 0 };
        let ok = BitBlt(dc, 0, 0, size.cx, size.cy, screen, at.x, at.y, SRCCOPY) != 0 && UpdateLayeredWindow(h, screen, &at, &size, dc, &POINT { x: 0, y: 0 }, 0, &b, ULW_ALPHA) != 0;
        SelectObject(dc, old);
        DeleteObject(bmp as _);
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
        let c = Curtain(h); // dropped, and so closed, if it didn't work
        if !ok {
            return None;
        }
        ShowWindow(h, SW_SHOWNOACTIVATE);
        Some(c)
    }
    unsafe fn fade(&self, a: f64) {
        let b = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: (255.0 * a) as u8, AlphaFormat: 0 };
        UpdateLayeredWindow(self.0, null_mut(), null(), null(), null_mut(), null(), 0, &b, ULW_ALPHA);
    }
}
impl Drop for Curtain {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.0) };
    }
}

struct Flight {
    h: i64,
    thumb: isize,
    src: SIZE,
    place: Place,
    icon: RECT,
    p: f64,
    way: Way,
    /// arrived back on the window: waiting for the real one to show underneath
    landing: Option<Instant>,
    /// when the real one was first there
    shown: Option<Instant>,
    curtain: Option<Curtain>,
    told: bool,
}
impl Drop for Flight {
    fn drop(&mut self) {
        unsafe { DwmUnregisterThumbnail(self.thumb) };
    }
}
impl Flight {
    unsafe fn new(stage: HWND, h: i64, place: Place, way: Way) -> Option<Flight> {
        let icon = shell::icon_of(h)?;
        let mut thumb = 0isize;
        if DwmRegisterThumbnail(stage, win::hwnd(h), &mut thumb) != 0 {
            return None;
        }
        let mut src = SIZE { cx: 0, cy: 0 };
        DwmQueryThumbnailSourceSize(thumb, &mut src);
        if src.cx < 20 || src.cy < 20 {
            DwmUnregisterThumbnail(thumb);
            return None;
        }
        Some(Flight { h, thumb, src, place, icon, p: if way == Way::In { 0.0 } else { 1.0 }, way, landing: None, shown: None, curtain: None, told: false })
    }
    unsafe fn draw(&self, origin: POINT) {
        let ([l, t, w, h], opacity) = shape(&self.place.seen, &self.icon, self.p);
        let (l, t) = (l - origin.x as f64, t - origin.y as f64);
        // only the part that's seen, when the picture includes the invisible border
        let b = if self.src.cx > self.place.seen.right - self.place.seen.left + 2 { self.place.border } else { [0; 4] };
        let mut d: DWM_THUMBNAIL_PROPERTIES = std::mem::zeroed();
        d.dwFlags = DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | DWM_TNP_VISIBLE;
        d.rcDestination = RECT { left: l.round() as i32, top: t.round() as i32, right: (l + w).round() as i32, bottom: (t + h).round() as i32 };
        d.rcSource = RECT { left: b[0], top: b[1], right: self.src.cx - b[2], bottom: self.src.cy - b[3] };
        d.opacity = opacity;
        d.fVisible = 1;
        DwmUpdateThumbnailProperties(self.thumb, &d);
    }
    /// one step; false: over
    unsafe fn step(&mut self, ms: f64) -> bool {
        let h = win::hwnd(self.h);
        if IsWindow(h) == 0 {
            return false;
        }
        if let Some(t) = self.landing {
            if IsIconic(h) == 0 && self.shown.is_none() {
                self.shown = Some(Instant::now());
            }
            let Some(s) = self.shown else { return t.elapsed() < Duration::from_millis(500) };
            let Some(c) = &self.curtain else { return s.elapsed() < Duration::from_millis(40) };
            let over = s.elapsed().as_secs_f64() * 1000.0 - HOLD_MS;
            if over > 0.0 {
                c.fade((1.0 - over / FADE_MS).max(0.0));
            }
            return over < FADE_MS;
        }
        match self.way {
            Way::In => {
                self.p = (self.p + ms / IN_MS).min(1.0);
                if self.p > 0.85 && !self.told {
                    self.told = true;
                    event("landed", json!(self.h));
                }
                self.p < 1.0
            }
            Way::Out => {
                let there = self.p <= 0.0; // drawn there in the frame before
                self.p = (self.p - ms / OUT_MS).max(0.0);
                if there {
                    // the last frame, exactly on the window, is on screen by now: hold it there
                    self.curtain = Curtain::new(&self.place.seen);
                    if self.curtain.is_some() {
                        DwmFlush();
                        let mut d: DWM_THUMBNAIL_PROPERTIES = std::mem::zeroed();
                        d.dwFlags = DWM_TNP_VISIBLE; // the moving picture would turn black with the window
                        DwmUpdateThumbnailProperties(self.thumb, &d);
                    }
                    self.landing = Some(Instant::now());
                    ShowWindowAsync(h, SW_RESTORE);
                    let v = self.h;
                    // on its own thread: a program that doesn't answer must not freeze the picture
                    std::thread::spawn(move || {
                        let t = Instant::now();
                        while IsIconic(win::hwnd(v)) != 0 && t.elapsed() < Duration::from_millis(400) {
                            std::thread::sleep(Duration::from_millis(4));
                        }
                        if state(v) != Some(Way::In) {
                            win::force_foreground(v);
                        }
                    });
                }
                true
            }
        }
    }
}

// ---------------------------------------------------------------- the thread
static EVENTS: Mutex<Vec<(i64, bool)>> = Mutex::new(Vec::new());
unsafe extern "system" fn on_event(_: HWINEVENTHOOK, ev: u32, h: HWND, obj: i32, _child: i32, _thread: u32, _time: u32) {
    if obj == 0 && !h.is_null() {
        lock(&EVENTS).push((h as i64, ev == EVENT_SYSTEM_MINIMIZESTART));
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    DefWindowProcW(h, m, w, l)
}
pub fn start() {
    std::thread::spawn(|| unsafe { run() });
}
unsafe fn run() {
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
    let inst = GetModuleHandleW(null());
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = Some(proc);
    wc.hInstance = inst;
    wc.lpszClassName = w!("NimbusFlight");
    RegisterClassW(&wc);
    // the mouse goes through it, and it has no surface of its own: only what DWM draws in it
    let stage = CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP, w!("NimbusFlight"), w!(""), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), inst, null());
    if stage.is_null() {
        return log("flight: no window");
    }
    SetLayeredWindowAttributes(stage, 0, 255, LWA_ALPHA);
    let off = 1i32;
    DwmSetWindowAttribute(stage, DWMWA_TRANSITIONS_FORCEDISABLED as u32, &off as *const _ as _, 4);
    SetWinEventHook(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND, null_mut(), Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
    STAGE.store(stage as isize, SeqCst);

    let mut places: HashMap<i64, Place> = HashMap::new();
    let mut air: Vec<Flight> = Vec::new();
    let mut origin = POINT { x: 0, y: 0 };
    let mut last = Instant::now();
    loop {
        if air.is_empty() {
            MsgWaitForMultipleObjects(0, null(), 0, 100, QS_ALLINPUT);
        }
        let mut m: MSG = std::mem::zeroed();
        while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
            DispatchMessageW(&m);
        }
        let on = ON.load(SeqCst);
        let was_empty = air.is_empty();
        let (mut hide_after_draw, mut lifted) = (Vec::new(), Vec::new());

        // minimized or brought back by something else (its own button, Alt+Tab, Win+D): Windows tells just after
        for (h, down) in std::mem::take(&mut *lock(&EVENTS)) {
            let i = air.iter().position(|f| f.h == h);
            match (i, down) {
                (None, true) if on && win::is_app(win::hwnd(h)) => {
                    let to = places.get(&h).copied().or_else(|| place_when_back(win::hwnd(h)));
                    let full = to.is_some_and(|p| covers_screen(win::hwnd(h), &p.seen));
                    if let Some(f) = to.filter(|_| !full).and_then(|p| Flight::new(stage, h, p, Way::In)) {
                        air.push(f);
                    }
                }
                // back on screen by another road while its picture was still moving
                (Some(i), false) if air[i].landing.is_none() => {
                    air.remove(i);
                }
                _ => {}
            }
        }
        for (h, way) in std::mem::take(&mut *lock(&REQUESTS)) {
            if let Some(f) = air.iter_mut().find(|f| f.h == h) {
                // turned round in mid-air
                if way == Way::In && f.landing.take().is_some() {
                    f.shown = None;
                    lifted.extend(f.curtain.take()); // once the moving picture is back in its place
                    hide_after_draw.push(h);
                }
                f.told &= way == Way::In;
                f.way = way;
                continue;
            }
            let hw = win::hwnd(h);
            let to = match way {
                Way::In => place(hw).inspect(|p| {
                    places.insert(h, *p);
                }),
                Way::Out => places.get(&h).copied().or_else(|| place_when_back(hw)),
            };
            if let Some(f) = to.and_then(|p| Flight::new(stage, h, p, way)) {
                air.push(f);
                if way == Way::In {
                    hide_after_draw.push(h);
                }
            } else {
                ShowWindowAsync(hw, if way == Way::In { SW_MINIMIZE } else { SW_RESTORE });
            }
        }

        if air.is_empty() {
            *lock(&AIR) = None;
            if on {
                // where the window in use is: when its own button minimizes it, it's too late to ask
                let h = GetForegroundWindow();
                if !h.is_null() {
                    if let Some(p) = place(h) {
                        places.insert(h as i64, p);
                    }
                }
                if places.len() > 200 {
                    places.retain(|&h, _| IsWindow(win::hwnd(h)) != 0);
                }
            }
            continue;
        }
        if was_empty {
            let g = |i| GetSystemMetrics(i);
            origin = POINT { x: g(SM_XVIRTUALSCREEN), y: g(SM_YVIRTUALSCREEN) };
            for f in &air {
                f.draw(origin);
            }
            SetWindowPos(stage, HWND_TOPMOST, origin.x, origin.y, g(SM_CXVIRTUALSCREEN), g(SM_CYVIRTUALSCREEN), SWP_NOACTIVATE | SWP_SHOWWINDOW);
            last = Instant::now();
        }
        for f in air.iter().filter(|f| f.curtain.is_none()) {
            f.draw(origin);
        }
        DwmFlush(); // in step with the screen
        lifted.clear();
        for h in hide_after_draw {
            ShowWindowAsync(win::hwnd(h), SW_MINIMIZE); // the picture lies exactly on it by now
        }
        let ms = (last.elapsed().as_secs_f64() * 1000.0).min(40.0);
        last = Instant::now();
        air.retain_mut(|f| f.step(ms));
        {
            // requests still waiting keep their place in the list
            let waiting = lock(&REQUESTS).clone();
            *lock(&AIR) = Some(air.iter().map(|f| (f.h, f.way)).chain(waiting).collect());
        }
        if air.is_empty() {
            ShowWindow(stage, SW_HIDE); // nothing left over the screen: games keep their direct way to it
        }
    }
}
fn covers_screen(h: HWND, r: &RECT) -> bool {
    let mut p: WINDOWPLACEMENT = unsafe { std::mem::zeroed() };
    p.length = size_of::<WINDOWPLACEMENT>() as u32;
    let max = unsafe { GetWindowPlacement(h, &mut p) } != 0 && p.flags & WPF_RESTORETOMAXIMIZED != 0;
    !max && win::monitor_of(h).is_some_and(|m| r.left <= m.rcMonitor.left && r.top <= m.rcMonitor.top && r.right >= m.rcMonitor.right && r.bottom >= m.rcMonitor.bottom)
}

#[cfg(test)]
mod tests {
    use super::*;
    const WINDOW: RECT = RECT { left: 100, top: 200, right: 1700, bottom: 1100 };
    const ICON: RECT = RECT { left: 1900, top: 2100, right: 1940, bottom: 2140 };
    #[test]
    fn starts_exactly_on_the_window() {
        assert_eq!(shape(&WINDOW, &ICON, 0.0), ([100.0, 200.0, 1600.0, 900.0], 255));
    }
    #[test]
    fn ends_inside_the_icon_and_gone() {
        let ([l, t, w, h], o) = shape(&WINDOW, &ICON, 1.0);
        assert!(l >= 1900.0 && t >= 2100.0 && l + w <= 1940.0 && t + h <= 2140.0, "{l} {t} {w} {h}");
        assert_eq!(o, 0);
    }
    #[test]
    fn always_shrinks_on_the_way_in() {
        let mut was = f64::MAX;
        for i in 0..=100 {
            let w = shape(&WINDOW, &ICON, i as f64 / 100.0).0[2];
            assert!(w <= was);
            was = w;
        }
    }
}
