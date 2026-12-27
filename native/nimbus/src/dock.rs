//! The dock's life: its windows on each screen, when they show and hide, what Windows and the helper report, the settings
use crate::app::*;
use crate::bar::Item;
use crate::config::Config;
use crate::gfx::*;
use crate::sys::log;
use crate::ui::*;
use crate::*;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};

pub const BASE_ZOOM: f32 = 1.2; // Nimbus at 100% stays readable on high-resolution screens too
const TALL: f32 = 690.0; // room for the tallest panel

/// an open window of some program
#[derive(Clone, Debug, Default, PartialEq)]
pub struct W {
    pub hwnd: i64,
    pub title: String,
    pub exe: String,
    pub active: bool,
    pub min: bool,
    pub mid: (i32, i32),
    /// 0 is the last one used
    pub z: usize,
}
/// the dock of one screen
#[derive(Default)]
pub struct Bar {
    pub win: usize,
    pub on: bool,
    pub hidden: bool,
    pub hover: bool,
    hover_t: u64,
    fs_t: u64,
    reveal: f64,
    pub items: Vec<Item>,
    /// the hover wave: growth, its speed, shift, its speed
    pub springs: RefCell<HashMap<String, [f32; 4]>>,
    /// where the bar will stand once it's still
    pub goal: Cell<R>,
    /// the wide bar, which stays while the panel is open beside it
    pub band: Cell<R>,
    pub rest: R,
    /// the panel has just closed under the mouse
    pub rests: bool,
    pub notch_t: u64,
}
#[derive(Default)]
pub struct Dock {
    pub bars: Vec<Bar>,
    pub windows: Vec<W>,
    pub real: Vec<W>,
    /// the window just asked for (0: minimized), and when
    pub pressed: Option<(i64, f64)>,
    pub active_t: u64,
    pub app_order: Vec<String>,
    pub win_order: Vec<i64>,
    /// programs behind the pinned shortcuts
    pub exe: Vec<String>,
    pub fresh: HashMap<String, u32>,
    pub known: HashSet<String>,
    pub attention: Vec<i64>,
    pub progress: HashMap<i64, (i64, f64)>,
    pub overlays: HashMap<i64, Img>,
    pub seen: HashMap<String, f64>,
    pub launched: HashMap<String, f64>,
    pub landed: HashMap<String, f64>,
    pub last_click: (String, f64),
    pub wheel_at: f64,
    pub drag: Option<bar::Drag>,
    pub tray: Vec<Value>,
    pub desks: (Vec<String>, i64),
    pub fullscreen: bool,
    pub covered: bool,
    pub battery: Option<(u32, bool)>,
    watch: Option<bool>,
    min_t: u64,
    band_tries: u32,
    minute: i32,
    /// the last press seen: when, where, and whether it was the second of two
    down: (f64, f32, f32),
    pub started: f64,
}
impl App {
    pub fn bar(&self, win: usize) -> Option<&Bar> {
        self.d.bars.iter().find(|b| b.win == win)
    }
    pub fn bar_mut(&mut self, win: usize) -> Option<&mut Bar> {
        self.d.bars.iter_mut().find(|b| b.win == win)
    }
    /// the main screen's dock
    pub fn main_win(&self) -> usize {
        self.d.bars.first().map_or(0, |b| b.win)
    }
    /// the cursor, in real pixels
    pub fn cursor(&self) -> (i32, i32) {
        if self.bench {
            let w = self.wins.iter().find_map(|w| w.mouse.map(|m| (w.at[0] as f32 + m.0 * w.z, w.at[1] as f32 + m.1 * w.z)));
            return w.map_or((-9999, -9999), |p| (p.0 as i32, p.1 as i32));
        }
        let mut p = Default::default();
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut p);
        }
        (p.x, p.y)
    }
    /// is a point of the screen over the visible part of a window?
    pub fn over(&self, win: usize, p: (i32, i32), margin: f32) -> bool {
        let w = &self.wins[win];
        let on = |h: &R| h.w > 0.0 && rect(w.at[0] as f32 + h.x * w.z, w.at[1] as f32 + h.y * w.z, h.w * w.z, h.h * w.z).grow(margin).has(p.0 as f32, p.1 as f32);
        w.shown && [w.hot, w.band].iter().any(on)
    }
    pub fn cursor_win(&self) -> usize {
        let (x, y) = self.cursor();
        let on = |b: &&Bar| {
            let r = self.screens[self.wins[b.win].screen].r;
            b.on && x >= r[0] && x < r[2] && y >= r[1] && y < r[3]
        };
        self.d.bars.iter().find(on).map_or(self.main_win(), |b| b.win)
    }
}

pub fn start(a: &mut App) {
    a.d.started = sys::now_ms();
    a.d.app_order = a.cfg.raw.get("appOrder").and_then(|v| v.as_array()).map(|v| v.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    look::retheme(a);
    icons::start(a);
    a.work.start_helper();
    screens(a);
    helper_started(a);
    pinned_changed(a);
    battery(a);
    a.work.every(250.0, |a| {
        poll(a);
        media::tick(a);
    });
    a.work.every(1000.0, |a| {
        let m = sys::When::now().min;
        if m != a.d.minute {
            a.d.minute = m;
            a.dirty();
        }
    });
    a.work.every(3000.0, |a| a.tell("ping", json!({})));
    a.work.every(20000.0, look::refresh);
    a.say_screens();
    a.work.every(4000.0, |a| a.watch_screens()); // HDR, and how bright Windows wants white
    a.work.every(30000.0, battery);
    island::start(a);
    media::start(a);
    panel::start(a);
    notes::start(a);
    calendar::start(a);
    startup::set(a);
    if !a.bench {
        a.after(15000.0, settings::check);
        a.work.every(6.0 * 3_600_000.0, settings::check);
    }
}
fn battery(a: &mut App) {
    use windows::Win32::System::Power::*;
    let mut s = SYSTEM_POWER_STATUS::default();
    let ok = unsafe { GetSystemPowerStatus(&mut s) }.is_ok();
    let b = (ok && s.BatteryFlag & 128 == 0 && s.BatteryFlag != 255 && s.BatteryLifePercent <= 100).then_some((s.BatteryLifePercent as u32, s.ACLineStatus == 1));
    if b != a.d.battery {
        a.d.battery = b;
        a.dirty();
    }
}

// ---------------------------------------------------------------- windows
/// one dock per screen: brought up to date when a monitor is plugged in, removed, or the settings change
pub fn screens(a: &mut App) {
    let n = if a.cfg.multi_monitor { a.screens.len() } else { 1 };
    for s in 0..n {
        if s >= a.d.bars.len() {
            let win = a.add_win(Kind::Dock, s);
            a.d.bars.push(Bar { win, ..Default::default() });
            drop::register(a, win);
        }
        let win = a.d.bars[s].win;
        a.d.bars[s].on = true;
        a.wins[win].screen = s;
        place(a, win);
    }
    for s in n..a.d.bars.len() {
        let win = a.d.bars[s].win;
        if a.panel.open == Some(win) {
            panel::close(a, "screen gone");
        }
        a.d.bars[s].on = false;
        a.show_win(win, false);
    }
    bar::refresh(a);
    update_all(a);
}
fn place(a: &mut App, win: usize) {
    let s = a.screens[a.wins[win].screen].clone();
    let z = a.cfg.scale * BASE_ZOOM * s.scale;
    let mut bottom = s.r[3];
    if !a.cfg.uses(a.cfg.hide_taskbar) && !a.bench {
        bottom = work_bottom(s.r).unwrap_or(bottom);
    }
    bottom -= a.lift;
    let h = ((TALL * z).round() as i32).min(((s.r[3] - s.r[1]) as f32 * 0.8) as i32);
    let y = if a.cfg.top() { s.r[1] + a.lift } else { bottom - h };
    a.place_win(win, [s.r[0], y, s.r[2] - s.r[0], h], z);
}
/// above Windows' own taskbar, when that is kept
fn work_bottom(r: [i32; 4]) -> Option<i32> {
    use windows::Win32::{Foundation::POINT, Graphics::Gdi::*};
    unsafe {
        let m = MonitorFromPoint(POINT { x: (r[0] + r[2]) / 2, y: (r[1] + r[3]) / 2 }, MONITOR_DEFAULTTONEAREST);
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(m, &mut i).as_bool().then_some(i.rcWork.bottom)
    }
}

// ---------------------------------------------------------------- showing and hiding
fn update_all(a: &mut App) {
    let all: Vec<usize> = a.d.bars.iter().filter(|b| b.on).map(|b| b.win).collect();
    all.into_iter().for_each(|w| update(a, w));
}
/// visible: smart (hidden while an app window reaches into the dock area), always, or only on hover; never over full-screen apps
pub fn update(a: &mut App, win: usize) {
    let now = a.now();
    let main = win == a.main_win();
    let open = a.panel.open == Some(win);
    let Some(b) = a.bar(win).filter(|b| b.on) else { return };
    let (hover, reveal, mut t) = (b.hover, b.reveal, b.fs_t);
    if a.d.fullscreen && !open {
        set_hidden(a, win, true);
        // once it has slid out the window goes too, so it doesn't sit on top of games
        if t == 0 && a.wins[win].shown {
            let id = a.after(300.0, move |a| {
                a.bar_mut(win).unwrap().fs_t = 0;
                if a.d.fullscreen && a.panel.open != Some(win) {
                    a.show_win(win, false);
                }
            });
            a.bar_mut(win).unwrap().fs_t = id;
        }
        return;
    }
    a.work.cancel(&mut t);
    a.bar_mut(win).unwrap().fs_t = 0;
    a.show_win(win, true);
    let how = a.cfg.shows();
    // the band is reserved on the main screen only: on the others the wide bar would cover the edge of windows
    let auto = how == "hover" || (how == "smart" && main && a.d.covered) || (a.cfg.full() && !main);
    let pop = a.pop.dock == win && a.pop.up();
    set_hidden(a, win, !(open || hover || !auto || pop || now < reveal));
}
fn set_hidden(a: &mut App, win: usize, on: bool) {
    let b = a.bar_mut(win).unwrap();
    if b.hidden == on {
        return;
    }
    b.hidden = on;
    if on && a.pop.dock == win {
        pop::hide(a);
    }
    a.dirty_win(win);
}
/// the cursor moved: which dock it is near, whether the panel or a popup is left behind
pub fn poll(a: &mut App) {
    let (p, now) = (a.cursor(), a.now());
    let over_pop = pop::over(a, p);
    let mut any = false;
    for n in 0..a.d.bars.len() {
        let (win, on, hidden) = (a.d.bars[n].win, a.d.bars[n].on, a.d.bars[n].hidden);
        if !on || !a.wins[win].shown {
            continue;
        }
        let s = a.screens[a.wins[win].screen].r;
        let edge = if a.cfg.top() { p.1 >= s[1] && p.1 < s[1] + 2 } else { p.1 >= s[3] - 2 && p.1 < s[3] };
        let edge = edge && p.0 >= s[0] && p.0 < s[2];
        let over = !hidden && a.over(win, p, 2.0);
        any |= over;
        let mut t = a.d.bars[n].hover_t;
        if edge || over || (over_pop && a.pop.dock == win) {
            a.work.cancel(&mut t);
            a.d.bars[n].hover_t = 0;
            if !a.d.bars[n].hover {
                a.d.bars[n].hover = true;
                update(a, win);
            }
        } else if a.d.bars[n].hover && t == 0 {
            a.d.bars[n].hover_t = a.after(700.0, move |a| {
                a.d.bars[n].hover_t = 0;
                a.d.bars[n].hover = false;
                update(a, win);
            });
        }
        if a.panel.open == Some(win) {
            panel::follow(a, over || over_pop, now);
        }
    }
    pop::follow(a, p, over_pop);
    let toast = a.toast.win.is_some_and(|w| a.over(w, p, 0.0));
    let watch = a.panel.open.is_some() || a.pop.stays() || any || over_pop || toast;
    if a.d.watch != Some(watch) {
        a.d.watch = Some(watch);
        a.tell("clickwatch", json!({ "on": watch }));
    }
}

// ---------------------------------------------------------------- the helper and Windows
/// commands one after the other, each once the previous has been answered
pub fn chain(a: &mut App, mut all: std::collections::VecDeque<(&'static str, Value)>) {
    let Some((cmd, args)) = all.pop_front() else { return };
    a.ask(cmd, args, move |a, r| {
        match r {
            Ok(Value::String(s)) if cmd == "taskbar" => log(&s),
            Ok(v) if cmd == "appbar" => band(a, &v),
            Err(e) => log(&format!("{cmd}: {e}")),
            _ => {}
        }
        chain(a, all);
    });
}
/// Windows puts the band beside its own taskbar when that is still there: asked again once it has gone
fn band(a: &mut App, v: &Value) {
    let w = &a.wins[a.main_win()];
    let off = if a.cfg.top() { v["top"] != w.at[1] } else { v["bottom"] != w.at[1] + w.at[3] };
    if !off {
        a.d.band_tries = 0;
    } else if a.d.band_tries < 5 {
        a.d.band_tries += 1;
        a.after(1000.0, |a| {
            let all = work_area(a);
            chain(a, all.into());
        });
    }
}
pub fn helper_started(a: &mut App) {
    let me = std::env::current_exe().unwrap_or_default().to_string_lossy().into_owned();
    let hwnd = a.wins[a.main_win()].vis.0 as isize as i64;
    a.d.watch = None;
    // a new helper only tells what changes from here on
    (a.d.covered, a.d.fullscreen) = (false, false);
    update_all(a);
    let mut all = vec![("init", json!({ "hwnd": hwnd, "exe": me, "pid": std::process::id() }))];
    all.extend(integration(a));
    all.extend(work_area(a));
    chain(a, all.into());
    a.ask("volget", json!({}), |a, r| {
        if let Ok(v) = r {
            a.sys.vol = v["vol"].as_f64().unwrap_or(50.0) as f32;
            a.sys.mute = v["mute"] == true;
            a.dirty();
        }
    });
    a.media.meter = false;
    sysctl::ask_flip(a, "dnd");
    min_rects(a);
    look::refresh(a);
}
/// Everything Nimbus changes in Windows, each part switchable. Safe mode turns them all off at once: Windows' own taskbar,
/// Start, keys, volume pop-up and banners work as if Nimbus weren't there, and the dock is just a dock.
fn integration(a: &App) -> Vec<(&'static str, Value)> {
    let c = &a.cfg;
    let u = |on: bool| c.uses(on);
    vec![
        ("taskbar", json!({ "show": !u(c.hide_taskbar) })),
        ("banners", json!({ "off": u(c.nimbus_banners) })),
        ("hotkeys", json!({ "on": u(c.win_keys) })),
        ("switch", json!({ "on": u(c.alt_tab) })),
        ("osd", json!({ "on": u(c.island) && u(c.osd) })),
        ("fly", json!({ "on": !c.safe_mode })), // minimized windows fly into their icon
        ("safe", json!({ "kb": u(c.kb_hook), "explorer": u(c.explorer_hook) })),
    ]
}
/// the band reserved for the dock (only if asked for) and the zone for hiding when a window reaches it
fn work_area(a: &App) -> Vec<(&'static str, Value)> {
    let i = a.main_win();
    let (w, s, r) = (&a.wins[i], a.screens[a.wins[i].screen].r, a.bar(i).unwrap().rest);
    if r.w <= 0.0 {
        return Vec::new();
    }
    // the side of the screen it stands on, and where it ends
    let top = a.cfg.top();
    let (edge, inner) = if top { (w.at[1], w.at[1] + (r.bottom() * w.z).round() as i32) } else { (w.at[1] + w.at[3], (w.at[1] as f32 + r.y * w.z).round() as i32) };
    let mut all = vec![
        if a.cfg.reserves() { ("appbar", json!({ "left": s[0], "right": s[2], "edge": edge, "height": (edge - inner).abs(), "top": top })) } else { ("appbarRemove", json!({})) },
        ("dockzone", json!({ "edge": inner, "left": s[0], "right": s[2], "top": top })),
    ];
    if a.bench {
        all.pop(); // drawn in memory: what is really in front has nothing to do with it
    }
    all
}
/// where minimized windows go: onto their app's icon
pub fn min_rects(a: &mut App) {
    let mut t = a.d.min_t;
    a.work.cancel(&mut t);
    a.d.min_t = a.after(300.0, |a| {
        a.d.min_t = 0;
        let (mut hw, mut r, mut def) = (Vec::new(), Vec::new(), None);
        for b in a.d.bars.iter().filter(|b| b.on && a.panel.open != Some(b.win) && b.rest.w > 0.0) {
            let w = &a.wins[b.win];
            let px = |q: R| [w.at[0] as f32 + q.x * w.z, w.at[1] as f32 + q.y * w.z, w.at[0] as f32 + q.right() * w.z, w.at[1] as f32 + q.bottom() * w.z].map(|v| v.round() as i64);
            def = def.or(Some(px(b.rest)));
            if a.cfg.notch() {
                continue;
            }
            for it in &b.items {
                let Some(e) = w.tree.as_ref().and_then(|t| t.find(&format!("app:{}", it.key))) else { continue };
                // the tree may have been drawn while the bar was sliding out
                let q = rect(e.rect.x, b.rest.y + (b.rest.h - e.rect.h) / 2.0, e.rect.w, e.rect.h);
                for x in &it.wins {
                    hw.push(x.hwnd);
                    r.extend(px(q));
                }
            }
        }
        if let Some(d) = def {
            a.tell("minrects", json!({ "hw": hw, "r": r, "d": d }));
        }
    });
}
pub fn event(a: &mut App, name: &str, data: Value) {
    let ids = |v: &Value| v.as_array().map(|x| x.iter().filter_map(|h| h.as_i64()).collect::<Vec<_>>()).unwrap_or_default();
    match name {
        "windows" => {
            let n = |v: &Value| v.as_f64().unwrap_or(0.0) as i32;
            let s = |v: &Value| v.as_str().unwrap_or("").to_string();
            let list = data.as_array().map(|x| {
                let one = |(z, w): (usize, &Value)| W { hwnd: w["hwnd"].as_i64().unwrap_or(0), title: s(&w["title"]), exe: s(&w["exe"]), active: w["active"] == true, min: w["min"] == true, mid: (n(&w["mx"]), n(&w["my"])), z };
                x.iter().enumerate().map(one).collect()
            });
            bar::windows(a, list.unwrap_or_default());
            bar::mark_seen(a);
            switch::windows(a);
        }
        "switch" => switch::key(a, data.as_str().unwrap_or("")),
        "tray" => {
            a.d.tray = data.as_array().cloned().unwrap_or_default();
            pop::tray_changed(a);
        }
        "media" => media::changed(a, data),
        "fullscreen" => {
            a.d.fullscreen = data == true;
            update_all(a);
        }
        "covered" => {
            a.d.covered = data == true;
            update_all(a);
        }
        "mousedown" => pressed_somewhere(a, &data),
        "cursor" => return poll(a), // comes with every movement: what it changes asks for its own frame
        "landed" => bar::landed(a, data.as_i64().unwrap_or(0)),
        "startkey" => {
            let w = a.cursor_win();
            panel::toggle(a, w, "start");
        }
        "appkey" => bar::nth(a, data.as_u64().unwrap_or(0) as usize),
        "winkey" => {
            let tab = match data.as_str() {
                Some("A") => "controls",
                Some("N") => "notifs",
                Some("V") => "clipboard",
                Some("S") => "start",
                _ => return,
            };
            let w = a.cursor_win();
            panel::toggle(a, w, tab);
        }
        "clip" => clips::changed(a),
        "drop" => drop::event(a, &data),
        "wallprogress" => walls::progress(a, &data),
        "desktops" => {
            let names = data["names"].as_array().map(|x| x.iter().map(|n| n.as_str().unwrap_or("").to_string()).collect());
            a.d.desks = (names.unwrap_or_default(), data["cur"].as_i64().unwrap_or(0));
        }
        "attention" => {
            // a dock hidden behind windows shows itself for a moment
            let now = ids(&data);
            let fresh = now.iter().any(|h| !a.d.attention.contains(h));
            a.d.attention = now;
            if fresh {
                let (w, t) = (a.main_win(), a.now() + 4000.0);
                a.bar_mut(w).unwrap().reveal = t;
                update(a, w);
                a.after(4100.0, move |a| update(a, w));
            }
        }
        "progress" => {
            let one = |p: &Value| Some((p["hwnd"].as_i64()?, (p["state"].as_i64().unwrap_or(0), p["value"].as_f64().unwrap_or(0.0))));
            a.d.progress = data.as_array().map(|x| x.iter().filter_map(one).collect()).unwrap_or_default();
        }
        "overlays" => {
            let all = data.as_array().cloned().unwrap_or_default();
            a.d.overlays.retain(|h, _| all.iter().any(|o| o["hwnd"].as_i64() == Some(*h)));
            for o in all {
                let h = o["hwnd"].as_i64().unwrap_or(0);
                icons::from_value(a, &o["icon"], move |a, p| {
                    match p {
                        Some(p) => a.d.overlays.insert(h, p),
                        None => a.d.overlays.remove(&h),
                    };
                    a.dirty();
                });
            }
        }
        "volume" => island::volume(a, data["vol"].as_f64().unwrap_or(0.0) as f32, data["mute"] == true),
        "peak" => return media::peak(a, data.as_f64().unwrap_or(0.0) as f32),
        _ => {}
    }
    a.dirty();
}
/// a press anywhere on the screen, as the helper sees it. Outside the open panel it closes it; over Nimbus, if the window
/// never got it (Windows swallows some), it's done again here.
fn pressed_somewhere(a: &mut App, d: &Value) {
    let n = |k: &str| d[k].as_f64().unwrap_or(0.0) as i32;
    let (p, b) = ((n("x"), n("y")), n("b"));
    if let Some(w) = a.panel.open {
        if !a.panel.tray_hold && !a.panel.dialog && !a.over(w, p, 2.0) && !pop::over(a, p) {
            panel::close(a, "click outside");
        }
    }
    if a.panel.open.is_none() && a.pop.up() && !pop::over(a, p) && !a.d.bars.iter().any(|b| a.over(b.win, p, 2.0)) {
        pop::hide(a);
    }
    if !a.cfg.uses(a.cfg.click_rescue) {
        return;
    }
    let order = a.pop.win.into_iter().chain(a.toast.win).chain(a.d.bars.iter().filter(|b| !b.hidden).map(|b| b.win));
    let Some(win) = order.into_iter().find(|&w| a.over(w, p, 0.0)) else { return };
    let at = a.now();
    a.after(180.0, move |a| {
        if a.d.down.0 > at - 400.0 || !a.over(win, p, 0.0) {
            return;
        }
        let w = &mut a.wins[win];
        let (x, y) = ((p.0 - w.at[0]) as f32 / w.z, (p.1 - w.at[1]) as f32 / w.z);
        w.mouse = Some((x, y));
        log(&format!("click rescued ({:?} {x:.0},{y:.0})", w.kind));
        if b & 1 != 0 {
            a.mouse_down(win);
            a.mouse_up(win);
        } else {
            a.mouse_other(win, b & 2 == 0);
        }
    });
}

// ---------------------------------------------------------------- what the windows report
pub fn entered(a: &mut App, i: usize, on: bool) {
    if !on {
        if let Some(b) = a.bar_mut(i) {
            b.rests = false;
            let mut t = std::mem::take(&mut b.notch_t);
            a.work.cancel(&mut t);
        }
        bar::hover(a, i, None);
    }
    poll(a);
}
pub fn moved(a: &mut App, i: usize) {
    if a.bar(i).is_some_and(|b| b.rests) && !shell::over_pill(a, i) {
        a.bar_mut(i).unwrap().rests = false;
    }
    if a.bar(i).is_some() {
        a.dirty_win(i); // the hover wave follows
    }
}
/// a button went down; false when the press must do nothing: the second of a double click that has just opened or closed the
/// panel would land on whatever came under the mouse, and so would one on a notch that hovering has just opened
pub fn pressed(a: &mut App, i: usize, left: bool) -> bool {
    let (now, (x, y)) = (a.now(), a.wins[i].mouse.unwrap_or_default());
    let (t, lx, ly) = std::mem::replace(&mut a.d.down, (now, x, y));
    if !left || a.wins[i].kind != Kind::Dock {
        return true;
    }
    let (second, dt) = (now - t < 500.0 && (x - lx).hypot(y - ly) < 6.0, now - a.panel.mode_at);
    if (second && dt < 500.0) || (a.panel.by_hover && a.panel.open.is_some() && dt < 350.0) {
        return false;
    }
    if a.panel.open == Some(i) {
        a.panel.sticky = true; // using a panel opened by hovering keeps it open
    }
    let keeps = a.wins[i].tree.as_ref().is_some_and(|t| pop::toggles(t, x, y));
    if !keeps {
        pop::hide(a);
    }
    true
}
pub fn key(a: &mut App, i: usize, vk: u16, again: bool) {
    if a.wins[i].kind == Kind::Dock {
        panel::key(a, i, vk, again);
    }
    a.dirty_win(i);
}
pub fn typed(a: &mut App, i: usize, c: u16) {
    if a.wins[i].kind == Kind::Dock {
        panel::typed(a, c);
        a.dirty_win(i);
    }
}
pub fn focus(a: &mut App, i: usize, on: bool) {
    if !on && a.panel.open == Some(i) && !a.panel.tray_hold && !a.panel.dialog && a.now() - a.panel.opened_at > 800.0 {
        panel::close(a, "focus lost");
    }
}
pub fn system(a: &mut App, msg: u32, _w: usize) {
    use windows::Win32::UI::WindowsAndMessaging::*;
    match msg {
        WM_SETTINGCHANGE => {
            let all: Vec<usize> = a.d.bars.iter().filter(|b| b.on).map(|b| b.win).collect();
            all.into_iter().for_each(|w| place(a, w));
        }
        WM_TIMECHANGE => a.dirty(),
        startup::WM_REVEAL => {
            let t = a.now() + 4000.0;
            a.d.bars.iter_mut().for_each(|b| b.reveal = t);
            update_all(a);
            a.after(4100.0, update_all);
        }
        _ => {}
    }
}
/// after each frame
pub fn drawn(a: &mut App, i: usize) {
    icons::flush(a);
    walls::flush(a);
    if a.wins[i].kind == Kind::Pop {
        return pop::drawn(a, i);
    }
    if a.wins[i].kind == Kind::Switch {
        return switch::drawn(a, i);
    }
    if let Some(b) = a.bar_mut(i) {
        let g = b.goal.get();
        if g != b.rest && g.w > 0.0 {
            b.rest = g;
            if i == a.main_win() {
                let w = work_area(a);
                chain(a, w.into());
            }
            min_rects(a);
        }
    }
}

// ---------------------------------------------------------------- settings
/// one of Nimbus's own notes, kept with the settings without being one
pub fn keep(a: &mut App, k: &str, v: Value) {
    a.cfg.raw.insert(k.into(), v);
    a.cfg.save(&a.dir);
}
fn pinned_changed(a: &mut App) {
    let all: Vec<String> = a.cfg.pinned.iter().map(|p| p.path.clone()).collect();
    a.job(move || all.iter().map(|p| sys::base_low(&sys::target(p))).collect::<Vec<_>>(), |a, v| {
        a.d.exe = v;
        bar::refresh(a);
    });
}
/// some settings change: saved, and everything that depends on them follows
pub fn save(a: &mut App, set: Value) {
    let mut raw = a.cfg.raw.clone();
    if let Value::Object(m) = set {
        raw.extend(m);
    }
    let old = std::mem::replace(&mut a.cfg, Config::checked(raw));
    a.cfg.save(&a.dir);
    let c = &a.cfg;
    let world = |c: &Config| [c.safe_mode, c.hide_taskbar, c.kb_hook, c.explorer_hook, c.win_keys, c.alt_tab, c.osd, c.island, c.nimbus_banners, c.click_rescue];
    let (w, pins) = (world(&old) != world(c), old.pinned != c.pinned);
    let (screens_, area) = (old.scale != c.scale || old.multi_monitor != c.multi_monitor || old.top() != c.top() || w, (old.shows(), old.reserves()) != (c.shows(), c.reserves()));
    let wall = old.accent != c.accent || old.accent_color != c.accent_color || old.theme != c.theme;
    look::retheme(a);
    if pins {
        // the names of the new ones are looked up in a moment: until then, those of the files themselves
        a.d.exe = a.cfg.pinned.iter().map(|p| old.pinned.iter().position(|q| q == p).and_then(|i| a.d.exe.get(i).cloned()).unwrap_or_else(|| sys::base_low(&p.path))).collect();
        pinned_changed(a);
    }
    if screens_ {
        screens(a);
    }
    if w {
        let all = integration(a);
        chain(a, all.into());
    }
    if area {
        let all = work_area(a);
        chain(a, all.into());
    }
    if wall {
        look::refresh(a);
    }
    if old.autostart != a.cfg.autostart {
        startup::set(a);
    }
    bar::refresh(a);
    update_all(a);
}

// ---------------------------------------------------------------- drawing
pub fn view(a: &App, i: usize, ui: &Ui) -> (El, R) {
    match a.wins[i].kind {
        Kind::Dock => shell::view(a, i, ui),
        Kind::Pop => pop::view(a, i, ui),
        Kind::Toast => toast::view(a, i, ui),
        Kind::Switch => switch::view(a, i, ui),
    }
}

// ---------------------------------------------------------------- for the checks
pub fn check(a: &mut App, what: &str, v: &Value) -> Value {
    match what {
        "state" => {
            let b = &a.d.bars[v["bar"].as_u64().unwrap_or(0) as usize];
            let items: Vec<Value> = b.items.iter().map(|i| json!({ "key": i.key, "name": i.name, "wins": i.wins.len(), "active": i.wins.iter().any(|w| w.active) })).collect();
            json!({
                "helper": a.work.helper_running(), "windows": a.d.windows.len(), "items": items, "icons": a.icons.loaded(), "hidden": b.hidden, "hover": b.hover, "covered": a.d.covered, "fullscreen": a.d.fullscreen,
                "shown": a.wins[b.win].shown, "panel": a.panel.open, "tab": a.panel.tab, "pop": a.pop.key, "accent": a.seed.to_hex(), "vol": a.sys.vol, "mute": a.sys.mute,
                "rest": [b.rest.x, b.rest.y, b.rest.w, b.rest.h], "hot": [a.wins[b.win].hot.x, a.wins[b.win].hot.y, a.wins[b.win].hot.w, a.wins[b.win].hot.h],
                "pending": a.icons.pending(), "media": a.media.now.as_ref().map(|m| m.title.clone()), "art": a.media.art.as_ref().map(|p| [p.w, p.h]), "moving": a.wins[b.win].ui.moving.get(), "island": island::up(a), "switch": switch::check(a), "band": [a.wins[b.win].band.x, a.wins[b.win].band.y, a.wins[b.win].band.w, a.wins[b.win].band.h],
            })
        }
        "tab" => {
            let w = a.main_win();
            let tab = v["name"].as_str().unwrap_or("home").to_string();
            if a.panel.open.is_some() { panel::select(a, &tab) } else { panel::open(a, w, &tab) }
            json!({ "ok": true })
        }
        "toast" => {
            let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
            toast::show(a, "Claude".into(), s("id"), s("title"), s("body"));
            json!({ "ok": true })
        }
        "frames" => {
            let (n, t, most) = std::mem::take(&mut a.frames);
            json!({ "n": n, "mean": t / (n as f64).max(1.0), "most": most })
        }
        "hwnd" => json!({ "vis": a.wins[0].vis.0 as i64, "inp": a.wins[0].inp.0 as i64, "at": a.wins[0].at, "hot": a.wins[0].hot.w }),
        "did" => json!({ "did": std::mem::take(&mut a.did) }),
        "sees" => {
            let t = a.wins[v["win"].as_u64().unwrap_or(0) as usize].tree.clone();
            json!({ "clips": a.clips.summary(), "toasts": a.toast.titles(), "text": t.as_ref().map(|t| t.words()), "keys": t.as_ref().map(|t| t.keys()) })
        }
        "eval" => json!({ "cfg": a.cfg.raw.get(v["name"].as_str().unwrap_or("")) }),
        _ => json!({ "error": "unknown" }),
    }
}
