//! Live state: attention, progress, badges, volume, audio meter, window snapping
use crate::{apps, audio, event, icons, lock, log, win};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub static OSD: AtomicBool = AtomicBool::new(false);
pub static METER: AtomicBool = AtomicBool::new(false);

/// what apps show on their taskbar button; `dirty` lists are sent at the next tick
struct Buttons {
    attention: Vec<i64>,
    progress: BTreeMap<i64, (i32, i64)>, // hwnd → (state, value 0..1000)
    overlays: BTreeMap<i64, String>,
    noted: Vec<u32>,
    dirty: [bool; 3],
}
static B: Mutex<Buttons> = Mutex::new(Buttons { attention: Vec::new(), progress: BTreeMap::new(), overlays: BTreeMap::new(), noted: Vec::new(), dirty: [true; 3] });

pub fn attention(hw: i64, on: bool) {
    let mut b = lock(&B);
    let has = b.attention.contains(&hw);
    if on && !has {
        b.attention.push(hw);
        b.dirty[0] = true;
    } else if !on && has {
        b.attention.retain(|&h| h != hw);
        b.dirty[0] = true;
    }
}
pub fn set_progress(hw: i64, state: Option<i32>, value: Option<i64>) {
    let mut b = lock(&B);
    let p = b.progress.entry(hw).or_insert((2, 0));
    if let Some(s) = state {
        p.0 = s;
    }
    if let Some(v) = value.filter(|&v| v >= 0) {
        p.1 = (v.saturating_mul(1000) / 0xFFFE).min(1000);
    }
    if p.0 == 0 {
        b.progress.remove(&hw);
    }
    b.dirty[1] = true;
}
/// badge icons apps put on their taskbar button (ITaskbarList3::SetOverlayIcon)
pub fn set_overlay(hw: i64, icon: isize) {
    let png = if icon == 0 { None } else { icons::from_handle(icon as _) };
    let mut b = lock(&B);
    match png {
        Some(p) => b.overlays.insert(hw, p),
        None => b.overlays.remove(&hw),
    };
    b.dirty[2] = true;
}
pub fn note(m: u32) {
    let mut b = lock(&B);
    if !b.noted.contains(&m) {
        b.noted.push(m);
        log(format!("taskbar message {} (WM_USER+n)", m - WM_USER));
    }
}

/// one thread applies the volume keys in order, so the keyboard hook answers at once
pub fn volume_key(vk: u32) {
    static TX: OnceLock<Mutex<Sender<u32>>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for vk in rx {
                if let Err(e) = apply_volume_key(vk) {
                    log(format!("volume key: {e}"));
                }
            }
        });
        Mutex::new(tx)
    });
    let _ = lock(tx).send(vk);
}
fn apply_volume_key(vk: u32) -> crate::Res<()> {
    let (v, m) = audio::state()?;
    // told at once, and also when there is nothing more to change: at the top or the bottom one still wants to see it
    let say = |v: f32, m: bool| event("volume", json!({ "vol": (v * 100.0).round_ties_even() as i64, "mute": m, "key": true }));
    if vk == 0xAD {
        audio::set_mute(!m)?;
        say(v, !m);
        return Ok(());
    }
    let v = (v + if vk == 0xAF { 0.02 } else { -0.02 }).clamp(0.0, 1.0);
    let v = (v * 50.0).round_ties_even() / 50.0;
    audio::set_volume(v)?;
    if m {
        audio::set_mute(false)?;
    }
    say(v, false);
    Ok(())
}

/// called by the watcher every 120 ms
#[derive(Default)]
pub struct Ticker {
    vol: Option<(i64, bool)>,
    uses: Value,
}
impl Ticker {
    pub fn tick(&mut self, tick: u64) {
        let alive = |h: i64| unsafe { IsWindow(win::hwnd(h)) != 0 };
        let fg = win::foreground();
        let mut out: Vec<(&str, Value)> = Vec::new();
        {
            let mut b = lock(&B);
            let n = b.attention.len();
            b.attention.retain(|&h| h != fg && alive(h));
            b.dirty[0] |= b.attention.len() != n;
            if tick % 8 == 0 {
                let n = b.progress.len();
                b.progress.retain(|&h, _| alive(h));
                b.dirty[1] |= b.progress.len() != n;
            }
            let dirty = std::mem::take(&mut b.dirty);
            if dirty[0] {
                out.push(("attention", json!(b.attention)));
            }
            if dirty[1] {
                out.push(("progress", b.progress.iter().map(|(h, p)| json!({ "hwnd": h, "state": p.0, "value": p.1 })).collect()));
            }
            if dirty[2] {
                b.overlays.retain(|&h, _| alive(h));
                out.push(("overlays", b.overlays.iter().map(|(h, i)| json!({ "hwnd": h, "icon": i })).collect()));
            }
        }
        for (name, data) in out {
            event(name, data);
        }
        if tick % 12 == 0 {
            let v = apps::listening();
            if v != self.uses {
                self.uses = v.clone();
                event("listening", v);
            }
        }
        if tick % 2 == 0 {
            if let Ok((v, m)) = audio::state() {
                let now = ((v * 100.0).round_ties_even() as i64, m);
                if self.vol.is_some_and(|w| w != now) {
                    event("volume", json!({ "vol": now.0, "mute": now.1 }));
                }
                self.vol = Some(now);
            }
        }
    }
}

/// level of what's playing, ~20 times a second while the dock shows a visualizer
pub fn start_meter() {
    std::thread::spawn(|| {
        let (mut meter, mut fails) = (None, 0);
        loop {
            if !METER.load(SeqCst) {
                meter = None;
                std::thread::sleep(Duration::from_millis(250));
                continue;
            }
            if meter.is_none() {
                meter = audio::meter().ok();
            }
            match meter.as_ref().map(audio::peak) {
                Some(Ok(p)) => {
                    event("peak", json!((p as f64 * 1000.0).round() / 1000.0));
                    fails = 0;
                }
                _ => {
                    meter = None;
                    fails += 1;
                    if fails > 5 {
                        std::thread::sleep(Duration::from_secs(2));
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    });
}

/// snap a window: left / right half, maximize, or move it to the next screen
pub fn snap(hw: i64, place: &str) {
    let h = win::hwnd(hw);
    unsafe {
        if IsWindow(h) == 0 {
            return;
        }
        let was_max = IsZoomed(h) != 0;
        if place == "max" {
            ShowWindow(h, SW_MAXIMIZE);
            win::force_foreground(hw);
            return;
        }
        let Some(mi) = win::monitor_of(h) else { return };
        const QUIET: u32 = SWP_NOZORDER | SWP_NOACTIVATE;
        let a = mi.rcWork;
        if place == "next" {
            let mons = monitors();
            if mons.len() < 2 {
                return;
            }
            let i = mons.iter().position(|m| m.rcMonitor.left == mi.rcMonitor.left && m.rcMonitor.top == mi.rcMonitor.top).unwrap_or(mons.len() - 1);
            let to = mons[(i + 1) % mons.len()].rcWork;
            ShowWindow(h, SW_RESTORE);
            let r = win::rect_of(h);
            // same relative place on the other screen
            let fit = |lo: i32, hi: i32, from: i32, from_hi: i32, pos: i32, size: i32| {
                let s = size.min(hi - lo);
                let at = lo as i64 + (pos - from) as i64 * (hi - lo - s) as i64 / (from_hi - from - s).max(1) as i64;
                (at.max(lo as i64) as i32, s)
            };
            let (x, w) = fit(to.left, to.right, a.left, a.right, r.left, r.right - r.left);
            let (y, ht) = fit(to.top, to.bottom, a.top, a.bottom, r.top, r.bottom - r.top);
            SetWindowPos(h, std::ptr::null_mut(), x, y, w, ht, QUIET);
            if was_max {
                ShowWindow(h, SW_MAXIMIZE);
            }
        } else {
            let half = (a.right - a.left) / 2;
            ShowWindow(h, SW_RESTORE);
            SetWindowPos(h, std::ptr::null_mut(), if place == "left" { a.left } else { a.left + half }, a.top, half, a.bottom - a.top, QUIET);
        }
        win::force_foreground(hw);
    }
}
unsafe fn monitors() -> Vec<MONITORINFO> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        if let Some(mi) = win::monitor_info(m) {
            (*(l as *mut Vec<MONITORINFO>)).push(mi);
        }
        1
    }
    let mut v: Vec<MONITORINFO> = Vec::new();
    EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(each), &mut v as *mut _ as LPARAM);
    v
}
