//! The row of apps: its order, the hover wave, clicks, dragging, and the buttons beside it
use crate::app::*;
use crate::color::*;
use crate::config::Pin;
use crate::dock::{Bar, W};
use crate::gfx::*;
use crate::sys::{base_low, cap, now_ms, stem};
use crate::theme::Corners;
use crate::ui::*;
use crate::*;
use serde_json::json;
use std::rc::Rc;

pub const ICON: f32 = 30.0;
/// the floating dock
pub const HIGH: f32 = 52.0;
const STEP: f32 = 38.0;
// peak growth, wave radius, room made by the neighbours, spring speed
const MAG: f32 = 0.22;
const REACH: f32 = 58.0;
const PUSH: f32 = 2.0;
const STIFF: f32 = 24.0;

#[derive(Clone, Debug, Default)]
pub struct Item {
    pub key: String,
    pub pinned: bool,
    pub name: String,
    pub path: String,
    pub wins: Vec<W>,
}
/// an icon being moved
pub struct Drag {
    pub win: usize,
    pub key: String,
    pin: Pin,
    x: f32,
    /// from the pointer to the middle of the icon
    grab: f32,
    pub on: bool,
    pub at: f32,
    pub pins: Vec<Pin>,
}

// ---------------------------------------------------------------- what is in the row
pub fn windows(a: &mut App, list: Vec<W>) {
    a.d.real = list;
    let now = a.now();
    match a.d.pressed {
        Some((h, at)) if now - at < 300.0 => {
            a.d.windows = with_active(&a.d.real, h);
            settle(a, 300.0);
        }
        _ => {
            let mut t = a.d.active_t;
            a.work.cancel(&mut t);
            a.d.active_t = 0;
            a.d.pressed = None;
            a.d.windows = a.d.real.clone();
        }
    }
    refresh(a);
}
fn with_active(list: &[W], hwnd: i64) -> Vec<W> {
    let mut v: Vec<W> = list.to_vec();
    v.sort_by_key(|w| w.hwnd != hwnd); // stable: the others keep their order
    v.iter_mut().enumerate().for_each(|(z, w)| (w.active, w.z) = (w.hwnd == hwnd, z));
    v
}
fn settle(a: &mut App, ms: f64) {
    let mut t = a.d.active_t;
    a.work.cancel(&mut t);
    a.d.active_t = a.after(ms, |a| {
        a.d.active_t = 0;
        a.d.pressed = None;
        a.d.windows = a.d.real.clone();
        refresh(a);
    });
}
/// the icon answers the press at once; Windows confirms a moment later (or, if nothing happened, it goes back)
fn mark_active(a: &mut App, hwnd: i64) {
    a.d.pressed = Some((hwnd, a.now()));
    a.d.windows = with_active(&a.d.windows, hwnd);
    refresh(a);
    settle(a, 1200.0);
}
/// Windows lists the windows from the last one used. The dock doesn't follow that: every app keeps the place where it first
/// appeared (also when it is closed and opened again, and after a restart), and so do the windows of an app.
pub fn refresh(a: &mut App) {
    let d = &mut a.d;
    d.win_order.retain(|h| d.windows.iter().any(|w| w.hwnd == *h));
    let mut added = false;
    for w in &d.windows {
        if !d.win_order.contains(&w.hwnd) {
            d.win_order.push(w.hwnd);
        }
        let k = base_low(&w.exe);
        if !k.is_empty() && !d.app_order.contains(&k) {
            d.app_order.push(k);
            added = true;
        }
    }
    let mut ws: Vec<W> = d.windows.iter().filter(|w| !w.exe.is_empty()).cloned().collect();
    let at = |v: &[String], k: &str| v.iter().position(|x| x == k);
    ws.sort_by_key(|w| (at(&d.app_order, &base_low(&w.exe)), d.win_order.iter().position(|h| *h == w.hwnd)));
    if added {
        let v = json!(a.d.app_order);
        dock::keep(a, "appOrder", v);
    }
    let on: Vec<[i32; 4]> = a.d.bars.iter().filter(|b| b.on).map(|b| a.screens[a.wins[b.win].screen].r).collect();
    // the screen a window is on: the one its middle is in, or the nearest
    let far = |r: &[i32; 4], p: (i32, i32)| {
        let d = |v: i32, lo: i32, hi: i32| (lo - v).max(v - hi + 1).max(0) as i64;
        d(p.0, r[0], r[2]).pow(2) + d(p.1, r[1], r[3]).pow(2)
    };
    let pins = a.d.drag.as_ref().filter(|d| d.on).map_or_else(|| a.cfg.pinned.clone(), |d| d.pins.clone());
    for n in 0..a.d.bars.len() {
        let mine: Vec<W> = ws.iter().filter(|w| on.len() < 2 || (0..on.len()).min_by_key(|&k| far(&on[k], w.mid)) == Some(n)).cloned().collect();
        a.d.bars[n].items = items(a, &pins, mine);
    }
    // a newcomer grows into its place, unless the whole row is new
    let keys: Vec<String> = a.d.bars.iter().flat_map(|b| b.items.iter().map(|i| i.key.clone())).collect();
    let first = a.d.known.is_empty();
    for k in &keys {
        if a.d.known.insert(k.clone()) && !first {
            *a.d.fresh.entry(k.clone()).or_insert(0) += 1;
        }
    }
    a.d.known.retain(|k| keys.contains(k));
    pop::windows_changed(a);
    dock::min_rects(a);
    a.dirty();
}
/// pinned apps, then the others that are open, grouped by program
fn items(a: &App, pins: &[Pin], ws: Vec<W>) -> Vec<Item> {
    let mut groups: Vec<(String, Vec<W>)> = Vec::new();
    for w in ws {
        let k = base_low(&w.exe);
        match groups.iter_mut().find(|g| g.0 == k) {
            Some(g) => g.1.push(w),
            None => groups.push((k, vec![w])),
        }
    }
    let mut out: Vec<Item> = pins
        .iter()
        .map(|p| {
            let known = a.cfg.pinned.iter().position(|q| q == p).and_then(|i| a.d.exe.get(i).cloned());
            let k = known.unwrap_or_else(|| base_low(&p.path));
            let wins = groups.iter().position(|g| g.0 == k).map_or(Vec::new(), |i| groups.remove(i).1);
            Item { key: format!("p:{}", p.path), pinned: true, name: p.name.clone(), path: p.path.clone(), wins }
        })
        .collect();
    out.extend(groups.into_iter().map(|(k, wins)| {
        let exe = wins[0].exe.clone();
        Item { key: format!("r:{k}"), pinned: false, name: cap(sys::base(&exe).trim_end_matches(".exe").trim_end_matches(".EXE")), path: exe, wins }
    }));
    out
}
pub fn item(a: &App, i: usize, key: &str) -> Option<Item> {
    a.bar(i)?.items.iter().find(|x| x.key == key).cloned()
}

// ---------------------------------------------------------------- what the row does
fn activate(a: &mut App, hwnd: i64, toggle: bool) {
    a.tell("winact", json!({ "hwnd": hwnd, "toggle": toggle }));
}
fn launch(a: &mut App, it: &Item) {
    let now = a.now();
    a.d.launched.insert(it.key.clone(), now);
    let p = it.path.clone();
    a.open(&p);
}
pub fn click(a: &mut App, i: usize, key: &str, shift: bool, ctrl: bool) {
    let Some(it) = item(a, i, key) else { return };
    if shift && ctrl && pop::can_admin(&it.path) {
        hover(a, i, None);
        return a.open_admin(&it.path);
    }
    let now = a.now();
    let twice = a.d.last_click.0 == key && now - a.d.last_click.1 < 500.0;
    a.d.last_click = (key.into(), now);
    hover(a, i, None);
    if it.wins.is_empty() || shift {
        if !twice {
            launch(a, &it); // a double click opens it once
        }
        return;
    }
    let ws = &it.wins;
    match ws.iter().position(|w| w.active) {
        Some(n) if ws.len() > 1 => {
            let h = ws[(n + 1) % ws.len()].hwnd;
            activate(a, h, false);
            mark_active(a, h);
        }
        Some(n) => {
            activate(a, ws[n].hwnd, true);
            mark_active(a, 0);
        }
        None => {
            let h = ws.iter().min_by_key(|w| w.z).unwrap().hwnd;
            activate(a, h, true);
            mark_active(a, h);
        }
    }
    if a.panel.open.is_some() {
        panel::close(a, "app");
    }
}
/// closes the app's windows, or starts it if it has none
fn middle(a: &mut App, i: usize, key: &str) {
    let Some(it) = item(a, i, key) else { return };
    if it.wins.is_empty() {
        return launch(a, &it);
    }
    let h: Vec<i64> = it.wins.iter().map(|w| w.hwnd).collect();
    a.tell("winclose", json!({ "hwnds": h }));
    pop::hide(a);
}
/// Win+1…9
pub fn nth(a: &mut App, n: usize) {
    let i = a.main_win();
    if let Some(k) = a.bar(i).and_then(|b| b.items.get(n.wrapping_sub(1))).map(|x| x.key.clone()) {
        click(a, i, &k, false, false);
    }
}
/// the wheel over an app goes round its windows
fn cycle(a: &mut App, i: usize, key: &str, delta: f32) {
    let now = a.now();
    let Some(it) = item(a, i, key).filter(|x| !x.wins.is_empty()) else { return };
    if now - a.d.wheel_at < 220.0 {
        return;
    }
    a.d.wheel_at = now;
    let (n, dir) = (it.wins.len() as i64, if delta < 0.0 { 1 } else { -1 });
    let cur = it.wins.iter().position(|w| w.active).map_or(if dir > 0 { -1 } else { 0 }, |c| c as i64);
    let h = it.wins[(cur + dir).rem_euclid(n) as usize].hwnd;
    activate(a, h, false);
    mark_active(a, h);
}
pub fn volume(a: &mut App, i: usize, delta: f32, r: R) {
    let v = (a.sys.vol + if delta > 0.0 { 2.0 } else { -2.0 }).clamp(0.0, 100.0);
    sysctl::set_volume(a, v);
    if !a.cfg.island {
        pop::tip(a, i, format!("Volume {v:.0}%"), r); // otherwise the island shows it
    }
}
/// a minimized window has just gone into its icon: it takes the hit
pub fn landed(a: &mut App, hwnd: i64) {
    let now = a.now();
    let k = a.d.bars.iter().flat_map(|b| &b.items).find(|x| x.wins.iter().any(|w| w.hwnd == hwnd)).map(|x| x.key.clone());
    a.d.landed.insert(if a.cfg.notch() { "pill".into() } else { k.unwrap_or_default() }, now);
}
/// 0 to 1 along the hit: how it moves and how large it is
pub fn bounce(t: f32, icon: bool) -> (f32, f32) {
    let k: [(f32, f32, f32); 4] = if icon { [(0.0, 0.0, 1.0), (0.3, 2.0, 0.88), (0.65, -1.0, 1.07), (1.0, 0.0, 1.0)] } else { [(0.0, 0.0, 1.0), (0.3, 0.0, 0.97), (0.65, 0.0, 1.015), (1.0, 0.0, 1.0)] };
    let j = (1..3).find(|&j| t < k[j].0).unwrap_or(3);
    let (p, q) = (k[j - 1], k[j]);
    let e = 1.0 - (1.0 - ((t - p.0) / (q.0 - p.0)).clamp(0.0, 1.0)).powi(2);
    (p.1 + (q.1 - p.1) * e, p.2 + (q.2 - p.2) * e)
}
/// previews of the app's windows, a moment after the pointer stops on it
pub fn hover(a: &mut App, i: usize, key: Option<(&str, R)>) {
    match key {
        Some((k, r)) if a.d.drag.is_none() => {
            let has = item(a, i, k).is_some_and(|x| !x.wins.is_empty());
            pop::hover(a, i, k, r, has);
        }
        _ => pop::unhover(a),
    }
}

// ---------------------------------------------------------------- moving icons
fn drag(a: &mut App, key: &str, e: &Ev) {
    let i = e.win;
    match e.phase {
        Phase::Down => {
            let Some(it) = item(a, i, key) else { return };
            a.d.drag = Some(Drag { win: i, key: key.into(), pin: Pin { name: it.name, path: it.path }, x: e.x, grab: e.rect.mid().0 - e.x, on: false, at: e.rect.mid().0, pins: a.cfg.pinned.clone() });
        }
        Phase::Move => {
            let Some(d) = &mut a.d.drag else { return };
            if !d.on && (e.x - d.x).abs() < 6.0 {
                return;
            }
            let first = !std::mem::replace(&mut d.on, true);
            d.at = e.x + d.grab;
            let (at, pin, from) = (d.at, d.pin.clone(), d.pins.clone());
            if first {
                pop::hide(a);
                a.panel.typing = true;
            }
            // its place among the pinned ones: before the first whose middle is further right
            let pre = if a.panel.open == Some(i) { "papp:" } else { "app:" };
            let Some(t) = a.wins[i].tree.clone() else { return };
            let mids: Vec<f32> = a.bar(i).unwrap().items.iter().filter_map(|x| Some(t.find(&format!("{pre}{}", x.key))?.rect.mid().0)).collect();
            let was = a.bar(i).unwrap().items.iter().position(|x| x.key == key).unwrap_or(0);
            let to = mids.iter().enumerate().filter(|(n, m)| if *n < was { **m < at } else { *n > was && **m < at + STEP * 0.5 }).count();
            let pinned = from.contains(&pin);
            let mut pins: Vec<Pin> = from.iter().filter(|p| **p != pin).cloned().collect();
            if to <= pins.len().saturating_sub(!pinned as usize) || pinned {
                pins.insert(to.min(pins.len()), pin); // an open app dragged among the pinned ones gets pinned
            }
            if pins != from {
                // the same app under a new key keeps moving from where it is
                if !pinned {
                    let k = format!("p:{}", pins.iter().find(|p| !from.contains(p)).unwrap().path);
                    a.d.known.insert(k.clone());
                    a.d.drag.as_mut().unwrap().key = k;
                }
                a.d.drag.as_mut().unwrap().pins = pins;
                refresh(a);
            }
        }
        Phase::Up => {
            let Some(d) = a.d.drag.take() else { return };
            if d.on {
                a.panel.typing = false;
                a.d.last_click = ("dragged".into(), a.now());
                if d.pins != a.cfg.pinned {
                    let v: Vec<_> = d.pins.iter().map(|p| json!({ "name": p.name, "path": p.path })).collect();
                    dock::save(a, json!({ "pinned": v }));
                }
                refresh(a);
            }
        }
    }
}
/// programs join the pinned ones
pub fn add_apps(a: &mut App, paths: &[String]) {
    let mut all = a.cfg.pinned.clone();
    for p in paths {
        if matches!(sys::ext(p).as_str(), "exe" | "lnk") && !all.iter().any(|q| q.path.eq_ignore_ascii_case(p)) {
            let n = sys::base(p);
            all.push(Pin { name: cap(&n[..n.len() - 4]), path: p.clone() });
        }
    }
    if all != a.cfg.pinned {
        let v: Vec<_> = all.iter().map(|p| json!({ "name": p.name, "path": p.path })).collect();
        dock::save(a, json!({ "pinned": v }));
    }
}

// ---------------------------------------------------------------- the wave
/// Every icon is a critically damped spring: it speeds up and lands softly, never overshoots, and keeps its momentum when the
/// pointer changes direction. Growth and sideways shift of one icon, one frame further.
fn swell(b: &Bar, ui: &Ui, key: &str, far: Option<f32>, held: bool) -> (f32, f32) {
    let mut all = b.springs.borrow_mut();
    let near = far.map(|d| d / REACH).filter(|d| d.abs() < 1.0);
    let (s1, t1) = near.map_or((0.0, 0.0), |d| (MAG * ((std::f32::consts::PI * d).cos() + 1.0) / 2.0 * if held { 0.25 } else { 1.0 }, -PUSH * (std::f32::consts::PI * d).sin()));
    if s1 == 0.0 && t1 == 0.0 && !all.contains_key(key) {
        return (0.0, 0.0);
    }
    let v = all.entry(key.to_string()).or_default();
    let dt = (ui.dt() / 1000.0).clamp(0.001, 0.032);
    let e = (-STIFF * dt).exp();
    for (n, goal) in [(0, s1), (2, t1)] {
        let k = (v[n + 1] + STIFF * (v[n] - goal)) * dt;
        v[n] = goal + (v[n] - goal + k) * e;
        v[n + 1] = (v[n + 1] - STIFF * k) * e;
    }
    let out = (v[0], v[2]);
    if (v[0] - s1).abs() < 0.0005 && (v[2] - t1).abs() < 0.02 && v[1].abs() < 0.01 && v[3].abs() < 0.4 {
        *v = [s1, 0.0, t1, 0.0];
        if s1 == 0.0 && t1 == 0.0 {
            all.remove(key);
        }
        return (s1, t1);
    }
    ui.keep();
    out
}

// ---------------------------------------------------------------- how it looks
/// whole real pixels
pub fn px(z: f32, v: f32) -> f32 {
    (v * z).round().max(1.0) / z
}
/// a square with a picture made for the size it's shown at, and another for the top of the wave
fn picture(a: &App, src: &str, z: f32, icon: f32, s: f32, fallback: impl FnOnce() -> El) -> El {
    let n = (icon * z).round();
    let lo = a.icons.get(src, n as u32, true);
    let hi = a.icons.get(src, (n * (1.0 + MAG)).round() as u32, true);
    let size = px(z, icon);
    match if s > 0.02 { hi.or(lo) } else { lo } {
        Some(p) => pic(&p, size, size),
        None => fallback(),
    }
}
struct Row<'a> {
    a: &'a App,
    i: usize,
    ui: &'a Ui,
    z: f32,
    /// in the panel's strip, not in the bar
    strip: bool,
    /// in the wide bar: small, and they grow where they are
    icon: f32,
    wide: bool,
    mouse: Option<f32>,
    last: Option<Rc<El>>,
    scrolls: bool,
}
impl Row<'_> {
    fn far(&self, k: &str) -> Option<f32> {
        Some(self.mouse? - self.last.as_ref()?.find(k)?.rect.mid().0)
    }
    /// in the wave they rise from the line they stand on
    fn lift(&self, s: f32, size: f32) -> f32 {
        -s * size * if self.wide { 0.3 } else { 0.5 }
    }
    fn app(&self, it: &Item, n: usize, gap: f32) -> El {
        let (a, t, ui, z, i) = (self.a, &self.a.theme, self.ui, self.z, self.i);
        let k = format!("{}{}", if self.strip { "papp:" } else { "app:" }, it.key);
        let b = a.bar(i).unwrap();
        let held = ui.pressed(hash(&k) << 3);
        let dragged = a.d.drag.as_ref().filter(|d| d.on && d.win == i && d.key == it.key);
        let (s, dx) = swell(b, ui, &k, self.far(&k).filter(|_| a.d.drag.as_ref().is_none_or(|d| !d.on)), held);
        let size = px(z, self.icon);
        // sliding to its new place when others come, go or move
        let gen = a.d.fresh.get(&it.key).copied().unwrap_or(0);
        let (ak, home) = (format!("ax{gen}{k}"), n as f32 * (size + gap));
        let mut slide = if self.wide { ui.to(&ak, home, 360.0, Ease::Settle) } else { ui.spring(&ak, home, shell::BACK.0, shell::BACK.1) } - home;
        if let (Some(d), Some(e)) = (dragged, self.last.as_ref().and_then(|l| l.find(&k))) {
            // the place it had in the last frame may be another one: count from the first icon
            let first = self.last.as_ref().and_then(|l| l.find(&format!("{}{}", if self.strip { "papp:" } else { "app:" }, b.items[0].key)));
            let x0 = first.map_or(e.rect.x, |f| f.rect.x);
            slide = d.at - (x0 + home + size / 2.0);
            if self.wide { ui.set(&ak, home + slide) } else { ui.jump(&ak, home + slide) }
        }
        let mut el = stack(vec![{
            let ph = || stack(vec![text(it.name.chars().next().unwrap_or('?').to_string()).bold().mid()]).center().sq(size).radius(size * 0.26).bg(t.card_hi);
            let now = a.now();
            let mut p = picture(a, &it.path, z, self.icon, s, ph);
            if let Some(at) = a.d.launched.get(&it.key).map(|t0| ((now - t0) / 1100.0) as f32).filter(|v| *v < 1.0) {
                // starting up: a soft pulse
                ui.keep();
                p = p.opacity(1.0 - 0.55 * ((at.min(1.0 - at) / 0.3).min(1.0) * std::f32::consts::FRAC_PI_2).sin());
            }
            if let Some(at) = a.d.landed.get(&it.key).map(|t0| ((now - t0) / 340.0) as f32).filter(|v| *v < 1.0) {
                ui.keep();
                let (dy, k) = bounce(at, true);
                p = p.shift(0.0, dy, k);
            }
            p
        }]);
        el = el.push(self.dot(it, &k));
        if let Some(d) = self.badge(it) {
            el = el.push(d);
        }
        if let Some(p) = it.wins.iter().find_map(|w| a.d.progress.get(&w.hwnd)) {
            el = el.push(self.progress(&k, p.0, p.1));
        }
        let mut scale = 1.0 + s;
        if gen > 0 {
            let e = Ease::Glide.at(ui.since(hash(&("in", gen, &k)), 0.0, 340.0));
            scale *= 0.5 + 0.5 * e;
            el = el.opacity(e);
        }
        if a.drop.over.as_ref() == Some(&k) {
            // files are over it: they open with this app
            let (c, q) = (t.accent, t.radius(size * 0.26));
            el = el.push(draw(move |p, r, _, _| p.stroke(r.grow(2.5), (q, q), 2.0, c)).at(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert(true));
        }
        el = el.named(match it.wins.len() {
            0 => it.name.clone(),
            1 => format!("{}, open", it.name),
            n => format!("{}, {n} windows", it.name),
        });
        let (k1, k2, k3, k4, k5, k6) = (it.key.clone(), it.key.clone(), it.key.clone(), it.key.clone(), it.key.clone(), it.key.clone());
        el = el
            .sq(size)
            .key(k)
            .shift(dx + slide, self.lift(s, size), if dragged.is_some() { 1.12 } else { scale })
            .click(move |a, e| {
                if a.d.last_click.0 != "dragged" || a.now() - a.d.last_click.1 > 50.0 {
                    click(a, e.win, &k1, e.shift, e.ctrl)
                }
            })
            .middle(move |a, e| middle(a, e.win, &k2))
            .right(move |a, e| pop::app_menu(a, e.win, &k3, e.rect))
            .drag(move |a, e| drag(a, &k4, e))
            .hover(move |a, e, on| hover(a, e.win, on.then_some((k5.as_str(), e.rect))));
        if !self.scrolls {
            el = el.wheel(move |a, e| cycle(a, e.win, &k6, e.delta));
        }
        el
    }
    /// a thin line at the edge of the bar, away from the icon: open, more than one window, in front (it lights up), asking for attention
    fn dot(&self, it: &Item, k: &str) -> El {
        let (a, t, ui, z) = (self.a, &self.a.theme, self.ui, self.z);
        let on = !it.wins.is_empty();
        let active = it.wins.iter().any(|w| w.active);
        let attn = it.wins.iter().any(|w| a.d.attention.contains(&w.hwnd));
        let w = self.icon * if active || attn { 0.58 } else if it.wins.len() > 1 { 0.36 } else { 0.2 };
        let (w, hot, seen) = (ui.to(&format!("dw{k}"), px(z, w), 250.0, Ease::Glide), ui.to(&format!("dc{k}"), active as u8 as f32, 250.0, Ease::Linear), ui.to(&format!("do{k}"), on as u8 as f32, 160.0, Ease::Linear));
        let mut c = t.run_dot.mix(t.active_dot, hot);
        if attn {
            ui.keep();
            c = rgb(0xff9f0a).fade(0.675 + 0.325 * ((a.now() / 1100.0) as f32 * std::f32::consts::TAU).cos());
        }
        let h = px(z, 1.6);
        let (q, light) = (if t.square() { 0.0 } else { h / 2.0 }, 0.6 * if attn { 1.0 } else { hot });
        let below = if self.strip { 5.0 } else if self.wide { (a.cfg.thick().0 - self.icon) / 2.0 - 1.0 } else { (HIGH - self.icon) / 2.0 - 3.0 };
        draw(move |p, r, _, _| {
            // the light goes up from it, never over what is below the bar
            let (x, y) = r.mid();
            p.glow(rect(r.x - 5.0, y - 7.0, r.w + 10.0, 7.0 + r.h), (0.0, 0.0), (x, y), (r.w / 2.0 + 5.0, 7.0), c.a(light * c.a));
            p.fill(r, q, c);
        })
        .w(w)
        .h(h)
        .opacity(seen)
        .at(None, None, Some(-px(z, below)), None)
    }
    /// the app's own badge (Discord's unread count…) wins over the one counted from notifications
    fn badge(&self, it: &Item) -> Option<El> {
        let (a, t) = (self.a, &self.a.theme);
        let at = |e: El| e.at(Some(-4.0), Some(-5.0), None, None);
        if let Some(p) = it.wins.iter().find_map(|w| a.d.overlays.get(&w.hwnd)) {
            return Some(at(pic(p, 15.0, 15.0)));
        }
        let n = unread(a, it);
        if n == 0 {
            return None;
        }
        let s = if n > 99 { "99+".into() } else { n.to_string() };
        Some(at(row(vec![text(s).size(9.5).weight(700).lh(1.58).color(white(1.0)).mid().grow(1.0)]).h(15.0).min_w(15.0).pad(0.0, 4.0).radius(t.radius(7.5)).bg(rgb(0xff3b30)).shade(1.0, 4.0, 0.4)))
    }
    fn progress(&self, k: &str, state: i64, v: f64) -> El {
        let (ui, r) = (self.ui, self.a.theme.radius(2.0));
        let c = rgb(match state {
            4 => 0xff453a,
            8 => 0xffd60a,
            _ => 0x30d158,
        });
        let busy = state == 1;
        let w = ui.to(&format!("pr{k}"), (v as f32 / 1000.0).clamp(0.03, 1.0), 300.0, Ease::Linear);
        let at = if busy {
            ui.keep();
            ((self.a.now() % 1200.0) / 1200.0) as f32
        } else {
            0.0
        };
        draw(move |p, q, _, _| {
            p.fill(q, r, black(0.55));
            let e = Ease::Glide.at(at);
            let bar = if busy { rect(q.x + q.w * 0.4 * (-1.0 + 3.5 * e), q.y, q.w * 0.4, q.h) } else { rect(q.x, q.y, q.w * w, q.h) };
            p.fill(bar.and(&q), r, c);
        })
        .h(4.0)
        .at(None, Some(3.0), Some(-1.0), Some(3.0))
    }
    /// a folder in the dock
    fn stack(&self, path: &str) -> El {
        let (a, ui, z) = (self.a, self.ui, self.z);
        let k = format!("{}{path}", if self.strip { "pstack:" } else { "stack:" });
        let (s, dx) = swell(a.bar(self.i).unwrap(), ui, &k, self.far(&k), ui.pressed(hash(&k) << 3));
        let size = px(z, self.icon);
        let over = a.drop.over.as_deref() == Some(path);
        let up = ui.to(&format!("over{k}"), over as u8 as f32, 200.0, Ease::Glide);
        let ph = || stack(vec![ico("folder", 20.0)]).center().sq(size).radius(size * 0.26).bg(a.theme.card_hi);
        let (p1, p2, p3) = (path.to_string(), path.to_string(), path.to_string());
        stack(vec![picture(a, path, z, self.icon, s, ph)])
            .sq(size)
            .key(k)
            .shift(dx, self.lift(s, size) - 2.0 * up, 1.0 + s + 0.12 * up)
            .click(move |a, e| pop::folder(a, e.win, &p1, e.rect))
            .right(move |a, e| pop::folder(a, e.win, &p2, e.rect))
            .hover(move |a, e, on| pop::name(a, e.win, sys::base(&p3), e.rect, on))
    }
}
pub fn unread(a: &App, it: &Item) -> usize {
    if it.wins.iter().any(|w| w.active) {
        return 0;
    }
    let (st, nm) = (stem(it.wins.first().map_or(&it.path, |w| &w.exe)), it.name.to_lowercase().replace(char::is_whitespace, ""));
    let since = a.d.started.max(a.d.seen.get(&it.key).copied().unwrap_or(0.0));
    let mine = |id: &str| {
        let id = id.to_lowercase();
        (st.len() > 2 && id.contains(&st)) || (nm.len() > 2 && id.replace(char::is_whitespace, "").contains(&nm))
    };
    a.notes.all.iter().filter(|n| n.time > since && mine(&n.app_id)).count()
}
/// opening an app clears its badge
pub fn mark_seen(a: &mut App) {
    let t = now_ms();
    let keys: Vec<String> = a.d.bars.iter().flat_map(|b| &b.items).filter(|x| x.wins.iter().any(|w| w.active)).map(|x| x.key.clone()).collect();
    keys.into_iter().for_each(|k| {
        a.d.seen.insert(k, t);
    });
}

fn button(a: &App, key: &str, kids: Vec<El>) -> El {
    let t = &a.theme;
    let r = if t.glass { 17.0 } else { 11.0 };
    row(kids).center().h(34.0).min_w(34.0).radius(t.radius(r)).hbg(t.card_hi).color(t.btn_ico).press(0.95).key(key).hover(|a, _, on| {
        if on {
            pop::unhover_now(a)
        }
    })
}
/// what a button without words is, once the pointer has stayed on it
fn told(e: El, says: impl Fn(&App) -> String + 'static) -> El {
    e.hover(move |a, e, on| {
        pop::unhover_now(a);
        if on && a.panel.open.is_none() {
            let s = says(a);
            pop::name(a, e.win, s, e.rect, true);
        }
    })
}
/// Start, from its button. The wide bar is still there with the panel open: the same button closes it
fn tap_start(a: &mut App, e: &Ev) {
    if a.cfg.full() && a.panel.open == Some(e.win) { panel::toggle(a, e.win, "start") } else { panel::open(a, e.win, "start") }
}
/// the island of a button; with its section already open the button closes it
pub fn tap(a: &mut App, e: &Ev, card: &'static str, tab: &str) {
    if a.panel.open == Some(e.win) {
        let same = a.panel.tab == tab;
        panel::close(a, "button of the bar");
        if same {
            return;
        }
    }
    pop::card(a, e.win, card, e.rect)
}
/// lit while its island or its section is open
fn lit(a: &App, i: usize, e: El, card: &str, tab: &str) -> El {
    let on = (a.pop.dock == i && a.pop.card() == card) || (a.panel.open == Some(i) && a.panel.tab == tab);
    e.when(on, |e| e.bg(a.theme.card_hi))
}
/// The same pill and dot as the switches, where GNOME has its own: under the pointer the pill starts to give way, and with
/// Start open the two have traded places
fn sign(a: &App, i: usize) -> El {
    let open = a.panel.open == Some(i) && a.panel.tab == "start";
    draw(move |p, r, c, ui| {
        let over = ui.hovered(hash("start") << 3);
        let v = ui.to("start/v", if open { 1.0 } else if over { 0.32 } else { 0.0 }, 380.0, Ease::Glide);
        kit::pill_and_dot(p, r, v, c, c.fade(0.5));
    })
    .w(31.0)
    .h(16.0)
}
fn start(a: &App, i: usize) -> El {
    told(button(a, "start", vec![sign(a, i)]).named("Start"), |_| "Start".into()).pad(0.0, 8.0).click(|a, e| tap_start(a, e)).right(|a, e| pop::quick(a, e.win, e.rect))
}
/// there only while a program listens or watches; a press closes the microphone
pub fn listening(a: &App) -> Option<El> {
    let (s, t) = (&a.sys, &a.theme);
    if s.mic.is_empty() && s.cam.is_empty() {
        return None;
    }
    let off = s.mic_mute == Some(true);
    let mut v = Vec::new();
    let mut say = Vec::new();
    if !s.cam.is_empty() {
        v.push(ico("cam", 17.0).color(t.green));
        say.push(format!("Camera: {}", s.cam.join(", ")));
    }
    if !s.mic.is_empty() {
        v.push(ico(if off { "micoff" } else { "mic" }, 17.0).color(if off { t.red } else { rgb(0xff9f0a) }));
        say.push(format!("Microphone{}: {}", if off { " off" } else { "" }, s.mic.join(", ")));
    }
    let say = say.join("  \u{b7}  ");
    let e = row(v).gap(6.0).h(28.0).pad(0.0, 6.0).radius(t.radius(10.0)).hbg(t.card_hi).key("mic").named(&say);
    Some(e.hover(move |a, e, on| pop::name(a, e.win, say.clone(), e.rect, on)).click(|a, _| if !a.sys.mic.is_empty() { sysctl::flip_mic(a) }))
}
/// network, volume, battery: a button each
fn quick(a: &App, i: usize) -> Vec<El> {
    let t = &a.theme;
    let mut v: Vec<El> = listening(a).into_iter().collect();
    v.push(ico(if a.sys.mute { "mute" } else { "vol" }, 17.0));
    if a.cfg.bar_vol {
        v.push(text(format!("{:.0}%", a.sys.vol)).size(12.5).color(if a.sys.mute { t.faint } else { t.fg }).mar(0.0, 0.0, 0.0, -2.0));
    }
    let says = |a: &App| if a.sys.mute { "Volume off".into() } else { format!("Volume {:.0}%", a.sys.vol) };
    let cable = a.sys.stats.as_ref().is_some_and(|s| s.ethernet);
    let net = |a: &App| if a.sys.stats.as_ref().is_some_and(|s| s.ethernet) { "Ethernet".into() } else if a.sys.ssid.is_empty() { "Network".into() } else { a.sys.ssid.clone() };
    let net = told(button(a, "net", vec![ico(if cable { "eth" } else { "wifi" }, 17.0)]).named("Network"), net).click(|a, e| tap(a, e, "net", "controls"));
    let vol = told(button(a, "quick", v).named("Volume"), says).gap(7.0).pad(0.0, 8.0).click(|a, e| tap(a, e, "vol", "controls")).wheel(|a, e| volume(a, e.win, e.delta, e.rect));
    let mut all = vec![lit(a, i, net, "net", ""), lit(a, i, vol, "vol", "controls")];
    if let Some((p, charging)) = a.d.battery {
        let e = button(a, "bat", vec![ico("battery", 18.0).when(charging, |e| e.color(t.green)), text(format!("{p}%")).size(11.0)]).named(format!("Battery {p}%")).gap(3.0).pad(0.0, 6.0).color(t.dim);
        all.push(lit(a, i, told(e, move |_| format!("Battery {p}%")).click(|a, e| tap(a, e, "bat", "controls")), "bat", ""));
    }
    all
}
fn bell(a: &App, i: usize, z: f32) -> El {
    let mut v = vec![ico(if a.sys.dnd == Some(true) { "belloff" } else { "bell" }, 18.0)];
    if a.notes.badge {
        v.push(el(Dir::Stack).sq(px(z, 6.0)).radius(3.0).bg(a.theme.red).at(Some(-3.0), None, None, Some(14.0)));
    }
    let e = told(button(a, "notif", vec![stack(v).sq(18.0)]).named(if a.notes.badge { "Notifications, new" } else { "Notifications" }), |a| if a.sys.dnd == Some(true) { "Do not disturb" } else { "Notifications" }.into()).click(|a, e| tap(a, e, "notifs", "notifs")).right(|a, _| sysctl::hush(a));
    lit(a, i, e, "notifs", "notifs")
}
fn desktop(a: &App) -> El {
    let e = el(Dir::Stack).w(7.0).h(28.0).mar(0.0, 0.0, 0.0, 4.0).radius(a.theme.radius(4.0)).hbg(a.theme.card_hi).key("desktop").named("Show desktop");
    told(e, |_| "Show desktop".into()).click(|a, _| a.tell("keys", json!({ "vks": [0x5b, 0x44] })))
}
/// a free place of the bar, pressed with the right button
pub fn own_menu(a: &mut App, e: &Ev) {
    if a.panel.open.is_some() && a.cfg.full() {
        panel::close(a, "menu of the bar");
    }
    pop::of_bar(a, e)
}
/// something dragged from Explorer is over the bar
fn dropping(a: &App, bar: El, q: f32) -> El {
    if a.drop.over.as_deref() != Some("bar") {
        return bar;
    }
    bar.push(draw(move |p, r, _, _| p.stroke(r.grow(-4.0), (q, q), 2.0, white(0.25))).at(Some(0.0), Some(0.0), Some(0.0), Some(0.0)))
}
fn sep() -> El {
    el(Dir::Stack).w(0.0).mar(0.0, 5.0, 0.0, 5.0)
}
/// the tray's arrow turns while it's open
fn arrow(a: &App, ui: &Ui, key: &str) -> El {
    let open = a.pop.key == "tray";
    // it points to where the tray comes out
    let deg = ui.to(&format!("turn{key}"), if open != a.cfg.top() { 180.0 } else { 0.0 }, 350.0, Ease::Glide);
    let e = button(a, key, vec![draw(move |p, r, c, _| p.turned(deg, r.mid().0, r.mid().1, || p.icon("up", 17.0, r.mid().0, r.mid().1, c))).sq(20.0)]);
    e.when(open, |e| e.bg(a.theme.card_hi)).click(|a, e| pop::tray(a, e.win, e.rect)).hover(|_, _, _| {})
}
/// virtual desktops: a dot each, the one in use longer
fn desks(a: &App, ui: &Ui, pre: &str) -> Option<El> {
    let (t, (names, cur)) = (&a.theme, &a.d.desks);
    if names.len() < 2 {
        return None;
    }
    let mut v: Vec<El> = (0..names.len())
        .map(|n| {
            let on = n as i64 == *cur;
            let w = ui.to(&format!("{pre}desk{n}"), if on { 18.0 } else { 8.0 }, 250.0, Ease::Glide);
            el(Dir::Stack).w(w).h(8.0).radius(t.radius(4.0)).bg(if on { t.desk_on } else { t.faint }).hbg(if on { t.desk_on } else { t.dim }).key(format!("{pre}desk:{n}")).click(move |a, _| a.tell("desktopgo", json!({ "index": n })))
        })
        .collect();
    v.push(row(vec![ico("plus", 12.0)]).center().sq(14.0).radius(t.radius(5.0)).hbg(t.card_hi).color(t.dim).on_hover().key(format!("{pre}desknew")).click(|a, _| a.tell("desktopnew", json!({}))));
    Some(row(v).gap(4.0).pad(0.0, 6.0).hover(|_, _, _| {}))
}
/// a sign on a round plate looks smaller than a full picture: those take more of the bar
fn size_of_icons(a: &App) -> f32 {
    let (wide, themed) = (a.cfg.full(), a.cfg.icon_theme == "themed");
    match if wide { a.cfg.thick().1 } else { ICON } {
        s if !themed => s,
        s if wide => (s * 1.25).round().min(a.cfg.thick().0 - 6.0),
        s => s + 7.0,
    }
}
fn maker<'a>(a: &'a App, i: usize, ui: &'a Ui, strip: bool, live: bool) -> Row<'a> {
    let w = &a.wins[i];
    let name = if strip { "strip" } else { "apps" };
    let last = w.tree.clone();
    // the wave only wakes over the bar, or over the strip
    let zone = last.as_ref().and_then(|l| l.find(if strip { "pdock" } else { "bar" })).map(|e| e.rect);
    let mouse = w.mouse.filter(|m| live && zone.is_some_and(|z| z.has(m.0, m.1))).map(|m| m.0);
    let wide = a.cfg.full();
    Row { a, i, ui, z: w.z, strip, icon: size_of_icons(a), wide, mouse, last, scrolls: ui.scroll_state(name).1 > 2.0 }
}
/// the bar of the floating dock
pub fn face(a: &App, i: usize, ui: &Ui, live: bool) -> El {
    let (t, z) = (&a.theme, a.wins[i].z);
    let vw = a.wins[i].at[2] as f32 / z;
    let r = maker(a, i, ui, false, live);
    let b = a.bar(i).unwrap();
    let song_out = island::has_place(a, i);
    let told = values(a, i, 45.0);
    let apps: Vec<El> = b.items.iter().enumerate().map(|(n, x)| r.app(x, n, 8.0)).collect();
    let mut apps = row(apps).gap(8.0).pads(12.0, 6.0, 10.0, 6.0).mar(-12.0, -4.0, -10.0, -4.0).max_w((vw - if song_out { 900.0 } else { 640.0 } - 90.0 * told.len() as f32).max(200.0)).scroll_x("apps");
    apps.fade = true;
    apps.clip = r.scrolls;
    let mut v = vec![
        start(a, i),
        sep(),
        apps,
    ];
    if !a.cfg.stacks.is_empty() {
        v.push(row(a.cfg.stacks.iter().map(|p| r.stack(p)).collect()).gap(8.0).pads(0.0, 0.0, 0.0, 16.0));
    }
    let split = v.len();
    v.push(sep());
    v.extend(desks(a, ui, ""));
    if song_out {
        v.push(el(Dir::Stack).w(island::song_w(a)).h(1.0).mar(0.0, 5.0, 0.0, 3.0).key("songplace"));
    }
    v.extend(told);
    v.extend(quick(a, i));
    v.push(bell(a, i, z));
    let now = sys::When::now();
    let mut clock = col(vec![text(now.hm()).size(13.0).bold().lh(1.25), text(now.short()).size(10.5).lh(1.25).color(t.dim)]);
    (clock.align, clock.justify) = (Al::End, Ju::Center);
    v.extend(island::beside(a, i, 34.0));
    v.push(lit(a, i, clock.h(38.0).pad(0.0, 9.0).radius(t.radius(if t.glass { 19.0 } else { 12.0 })).hbg(t.card_hi).press(0.95).key("clock").click(|a, e| tap(a, e, "clock", "calendar")).hover(|a, _, on| {
        if on {
            pop::unhover_now(a)
        }
    }), "clock", "calendar"));
    if !a.d.tray.is_empty() {
        v.push(arrow(a, ui, "trayBtn"));
    }
    v.push(desktop(a));
    // when the bar changes width, what is on the left stays with its left side and what is on the right with the right one
    let bar = row(v).gap(3.0).h(HIGH).pad(0.0, 9.0).key("bar").right(own_menu).wheel(|a, e| volume(a, e.win, e.delta, e.rect)).hover(|_, _, _| {});
    let full = bar.natural(&Cx { g: &a.g, z, ui });
    let half = full.0 / 2.0;
    let d = ui.spring("half", half, shell::BACK.0, shell::BACK.1) - half;
    let mut bar = bar;
    for (n, k) in bar.kids.iter_mut().enumerate() {
        k.shift.0 += if n < split { -d } else { d };
    }
    dropping(a, bar, 18.0)
}
/// what the bar tells at a glance: each has its own switch, and its section behind it
fn values(a: &App, i: usize, high: f32) -> Vec<El> {
    let (t, c, l) = (&a.theme, &a.cfg, &a.d.load);
    let one = |card: &'static str, tab: &'static str, key: &str, icon: El, says: String, name: String, least: f32| {
        let e = button(a, key, vec![icon, text(says).size(12.5).color(t.fg).min_w(least)]).gap(6.0).pad(0.0, 7.0).h(high - 7.0).named(&name);
        lit(a, i, told(e, move |_| name.clone()).click(move |a, e| tap(a, e, card, tab)), card, tab)
    };
    let mut v = Vec::new();
    if c.bar_weather {
        let (icon, says) = weather::small(a);
        v.push(one("weather", "weather", "val:weather", icon, says.clone(), format!("Weather {says}"), 0.0));
    }
    if c.bar_cpu {
        let says = l.cpu.map_or("\u{2013}".into(), |v| format!("{v:.0}%"));
        v.push(one("cpu", "monitor", "val:cpu", ico("cpu", 16.0).color(t.dim), says.clone(), format!("Processor {says}"), 27.0));
    }
    if c.bar_ram {
        let says = if l.mem > 0.0 { format!("{:.1} GB", l.mem) } else { "\u{2013}".into() };
        v.push(one("ram", "monitor", "val:ram", ico("ram", 16.0).color(t.dim), says.clone(), format!("Memory in use {says}"), 0.0));
    }
    v
}
/// the bar as wide as the screen: apps on the left, date and time in the middle, the rest on the right.
/// Also where each of the three is, from its start: for when they are islands
pub fn wide(a: &App, i: usize, ui: &Ui, live: bool, vw: f32, high: f32) -> (El, [(f32, f32); 3]) {
    let (t, z) = (&a.theme, a.wins[i].z);
    let r = maker(a, i, ui, false, live);
    let tab = if a.panel.open == Some(i) { a.panel.tab.as_str() } else { "" };
    // the button of the open section stays lit
    let low = |e: El, on: bool| e.h(high - 7.0).when(on, |e| e.bg(t.card_hi));
    let apps: Vec<El> = a.bar(i).unwrap().items.iter().enumerate().map(|(n, x)| r.app(x, n, 9.0)).collect();
    let mut apps = row(apps).gap(9.0).pads(7.0, 6.0, 7.0, 6.0).max_w((vw / 2.0 - 300.0).max(160.0)).scroll_x("apps");
    apps.fade = true;
    apps.clip = r.scrolls;
    let mut left = vec![low(start(a, i), tab == "start")];
    left.extend(desks(a, ui, ""));
    left.push(sep());
    left.push(apps);
    if !a.cfg.stacks.is_empty() {
        left.push(row(a.cfg.stacks.iter().map(|p| r.stack(p)).collect()).gap(9.0).pads(0.0, 0.0, 0.0, 12.0));
    }
    let now = sys::When::now();
    let words = vec![text(now.short()).size(13.0).color(t.dim), text(now.hm()).size(13.5).bold()];
    let clock = lit(a, i, button(a, "clock", words).gap(9.0).pad(0.0, 14.0).h(high - 7.0), "clock", "calendar").color(t.fg).click(|a, e| tap(a, e, "clock", "calendar"));
    // what is going on stands on both sides of the time
    let mut going = island::beside(a, i, high - 9.0);
    let after = if going.len() > 1 { going.split_off(1) } else { vec![] };
    going.push(clock);
    going.extend(after);
    let seen = island::seen(a, i, ui);
    let clock = row(going).gap(6.0).key("middle").opacity((1.0 - seen * 1.6).max(0.012));
    let mut right = Vec::new();
    let room = ui.to("songw", island::has_place(a, i) as u8 as f32, 380.0, Ease::Glide);
    if a.cfg.bar_islands {
        // what grows there can be wider than the song, and has to stand on its island
        let air = ui.to("songair", if island::grows(a) { 58.0 } else if island::has_place(a, i) { 8.0 } else { 0.0 }, 360.0, Ease::Glide);
        right.push(el(Dir::Stack).w(air).h(1.0));
    }
    if room > 0.0 {
        right.push(el(Dir::Stack).w(island::song_w(a) * room).h(1.0).mar(0.0, 5.0 * room, 0.0, 0.0).key("songplace"));
    }
    let at_values = right.len();
    if !a.d.tray.is_empty() {
        right.push(arrow(a, ui, "trayBtn").h(high - 7.0));
    }
    right.extend(quick(a, i).into_iter().map(|e| e.h(high - 7.0)));
    right.push(bell(a, i, z).h(high - 7.0));
    right.push(lit(a, i, told(button(a, "powerBtn", vec![ico("power", 17.0)]), |_| "Power".into()).click(|a, e| tap(a, e, "power", "power")), "power", "power").h(high - 7.0));
    right.push(desktop(a).h(high - 10.0));
    let side = |v: Vec<El>| row(v).gap(3.0).h(high);
    // away from the round ends
    let end = if t.corners == Corners::Rounder { high * 0.28 } else { 5.0 };
    let cx = Cx { g: &a.g, z, ui };
    let (left, mut right, clock) = (side(left), side(right), clock);
    let (lw, rw, mw) = (left.natural(&cx).0, right.natural(&cx).0, clock.natural(&cx).0);
    // on a small screen what doesn't fit beside the time stays out
    let free = |w: f32| vw / 2.0 - mw / 2.0 - w - end - 34.0;
    let mut told = values(a, i, high);
    while !told.is_empty() && told.iter().map(|e| e.natural(&cx).0 + 3.0).sum::<f32>() > free(rw) {
        told.remove(0);
    }
    right.kids.splice(at_values..at_values, told);
    let rw = right.natural(&cx).0;
    let title = a.d.windows.iter().find(|w| w.active && !w.min).map(|w| w.title.trim()).filter(|s| a.cfg.bar_title && !s.is_empty());
    let words = title.map(|s| (s.to_string(), text(s).size(12.8).natural(&cx).0 + 1.0));
    let most = free(lw).min(300.0);
    let tw = ui.to("titlew", words.as_ref().filter(|_| most > 90.0).map_or(0.0, |w| w.1.min(most - 21.0) + 21.0), 320.0, Ease::Glide);
    let mut left = left;
    if tw > 0.5 {
        let (s, all) = words.unwrap_or_default();
        let (cut, says) = (all > most - 21.0, s.clone());
        let new = Ease::Glide.at(ui.since(hash(&("title", &s)), 0.0, 240.0));
        let e = row(vec![el(Dir::Stack).w(1.0).h(14.0).bg(t.faint), text(s).size(12.8).color(t.dim).shrink().opacity(new)]).gap(11.0).pads(0.0, 0.0, 0.0, 6.0).w(tw - 3.0).h(high).clip().key("title");
        left.kids.push(e.hover(move |a, e, on| pop::name(a, e.win, says.clone(), e.rect, on && cut)));
    }
    // each follows what is in it; what already moves by itself is not slowed down twice
    let song = right.kids.iter().take(at_values).map(|e| e.natural(&cx).0 + 3.0).sum::<f32>();
    let grow = |k: &str, w: f32, by: f32| ui.to(k, w, 340.0, Ease::Settle) + by;
    let (lw, mw, rw) = (grow("isl3l", lw, tw), grow("isl3m", if a.cfg.bar_islands { mw.max(pop::needs(a, i, high, &cx) - 10.0) } else { mw }, 0.0), grow("isl3r", rw - song, song));
    let (near, far) = (end, high * 0.3 + 5.0);
    let parts = [(0.0, near + lw + far), ((vw - mw) / 2.0 - 5.0, mw + 10.0), (vw - near - rw - far, rw + near + far)];
    let bar = stack(vec![clock, left.at(Some(0.0), None, None, Some(end)), right.at(Some(0.0), Some(end), None, None)]);
    let bar = bar.center().w(vw).h(high).key("bar").right(own_menu).wheel(|a, e| volume(a, e.win, e.delta, e.rect)).hover(|_, _, _| {});
    (if a.cfg.bar_islands { bar } else { dropping(a, bar, 4.0) }, parts)
}
/// the same apps at the bottom of the panel, in the notch layout
pub fn strip(a: &App, i: usize, ui: &Ui, live: bool) -> El {
    let t = &a.ptheme;
    let r = maker(a, i, ui, true, live);
    let b = a.bar(i).unwrap();
    let apps: Vec<El> = b.items.iter().enumerate().map(|(n, x)| r.app(x, n, 10.0)).collect();
    let mut apps = row(apps).gap(10.0).pads(12.0, 4.0, 10.0, 74.0).mar(-8.0, 0.0, -7.0, 0.0).grow(1.0).scroll_x("strip");
    apps.justify = if r.scrolls { Ju::Start } else { Ju::Center };
    apps.fade = true;
    apps.clip = r.scrolls;
    let mut v = vec![apps];
    if !a.cfg.stacks.is_empty() {
        v.push(row(a.cfg.stacks.iter().map(|p| r.stack(p)).collect()).gap(8.0).pads(0.0, 0.0, 0.0, 16.0));
    }
    v.push(sep());
    v.extend(desks(a, ui, "p"));
    if !a.d.tray.is_empty() {
        v.push(arrow(a, ui, "ptrayBtn"));
    }
    v.push(button(a, "pdesktop", vec![ico("monitor", 17.0)]).click(|a, _| {
        panel::close(a, "desktop");
        a.tell("keys", json!({ "vks": [0x5b, 0x44] }))
    }));
    let e = row(v).gap(4.0).mar(10.0, 0.0, 0.0, 0.0).pad(7.0, 8.0).radius(t.radius(18.0)).bg(if t.glass { white(0.08) } else { t.card }).key("pdock").right(own_menu);
    e.wheel(|a, e| volume(a, e.win, e.delta, e.rect)).hover(|_, _, _| {})
}
