//! What opens above the dock: previews of windows, an app's menu, the tray, a folder's files, the menu of an app in Start.
//! Its window has the same place and size as the dock's one, so the anchors need no conversion.
use crate::app::{App, Kind};
use crate::bar::{item, Item};
use crate::color::*;
use crate::config::Pin;
use crate::gfx::*;
use crate::kit::*;
use crate::sys::{base, base_low};
use crate::theme::Theme;
use crate::ui::*;
use crate::*;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::rc::Rc;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::*;

#[derive(Clone)]
struct Menu {
    it: Item,
    exe: String,
    recent: Vec<String>,
    tasks: Vec<Task>,
}
/// something the app itself offers there
#[derive(Clone)]
struct Task {
    name: String,
    group: String,
    run: Value,
}
#[derive(Clone)]
struct OfStart {
    id: String,
    name: String,
    path: String,
    moving: bool,
}
#[derive(Clone)]
struct Folder {
    path: String,
    files: Vec<String>,
    total: usize,
}
#[derive(Clone, Default)]
enum What {
    #[default]
    None,
    Tip(String),
    Previews(Item),
    Menu(Menu),
    Start(OfStart),
    Stack(Folder),
    Tray,
    /// the quick menu of the Start button
    Quick,
    /// the dock's own settings, where the bar was pressed
    Bar,
    /// the small island of a button of the bar
    Card(&'static str),
}
/// a live picture of a window, drawn by Windows over the box
pub struct Live {
    hwnd: i64,
    id: isize,
    since: f64,
    /// where it is and how opaque: told to Windows only when it changes
    at: ([i32; 4], u8),
}
/// asked for before there is anything to show, so that it is there from the first frame
pub fn picture(live: &mut Vec<Live>, vis: HWND, hwnd: i64, since: f64) {
    if !live.iter().any(|l| l.hwnd == hwnd) {
        if let Ok(id) = unsafe { DwmRegisterThumbnail(vis, HWND(hwnd as _)) } {
            live.push(Live { hwnd, id, since, at: ([0; 4], 0) });
        }
    }
}
/// has Windows a picture of it?
pub fn pictured(live: &[Live], hwnd: i64) -> bool {
    live.iter().any(|l| l.hwnd == hwnd && unsafe { DwmQueryThumbnailSourceSize(l.id) }.is_ok_and(|s| s.cx > 0 && s.cy > 0))
}
#[derive(Default)]
pub struct Pop {
    /// the dock it belongs to
    pub dock: usize,
    pub win: Option<usize>,
    /// what is open: "tray", "stack:…", "menu:…", "pv:…"
    pub key: String,
    what: What,
    anchor: R,
    gen: u32,
    /// how it comes in: from below, or in place of another
    swap: bool,
    closing: Option<f64>,
    hide_t: u64,
    show_t: u64,
    leave_t: u64,
    peek_t: u64,
    peeking: bool,
    entered: bool,
    /// the pointer is on the icon it belongs to
    on: bool,
    /// when previews were last on screen
    seen: f64,
    live: Vec<Live>,
    assoc: HashMap<String, String>,
    pics: HashMap<u64, Option<Img>>,
    last_tray: (String, f64),
    from: (f32, f32),
    pub cards: card::Cards,
    /// the island this one has taken the place of
    before: Option<&'static str>,
    /// it has become the panel: it only fades
    fades: bool,
}
impl Pop {
    /// the button whose island is out
    pub fn card(&self) -> &str {
        self.key.strip_prefix("card:").unwrap_or("")
    }
    pub fn up(&self) -> bool {
        !self.key.is_empty()
    }
    /// an island is still going back into the bar, which waits for it
    pub fn returns(&self) -> bool {
        self.closing.is_some() && matches!(self.what, What::Card(_))
    }
    /// open until something else is pressed, wherever the pointer goes
    pub fn stays(&self) -> bool {
        self.up() && !self.auto()
    }
    /// goes by itself when the pointer leaves
    fn auto(&self) -> bool {
        matches!(self.what, What::Tip(_) | What::Previews(_))
    }
}

// ---------------------------------------------------------------- opening and closing
fn stop(a: &mut App) {
    let p = &mut a.pop;
    for mut t in [std::mem::take(&mut p.hide_t), std::mem::take(&mut p.show_t), std::mem::take(&mut p.leave_t), std::mem::take(&mut p.peek_t)] {
        a.work.cancel(&mut t);
    }
}
fn show(a: &mut App, dock: usize, key: String, what: What, anchor: R) {
    stop(a);
    unpeek(a);
    let fresh = !a.pop.up() || a.pop.dock != dock;
    if !fresh || a.pop.closing.is_some() {
        drop_live(a);
    }
    let p = &mut a.pop;
    if p.key != key {
        p.gen += 1;
    }
    // one island turns into another; it doesn't grow out of a name or a menu
    let of = |w: &What| if let What::Card(c) = w { Some(*c) } else { None };
    // pressed again on its way back, it turns round from where it is
    let same = p.dock == dock && !p.fades;
    p.before = of(&p.what).filter(|_| of(&what).is_some() && same);
    p.fades = false;
    let fresh = if of(&what).is_some() { p.before.is_none() } else { fresh || of(&p.what).is_some() };
    (p.dock, p.key, p.what, p.anchor, p.closing, p.entered, p.swap) = (dock, key, what, anchor, None, false, !fresh);
    let i = match a.pop.win {
        Some(i) => i,
        None => {
            let i = a.add_win(Kind::Pop, a.wins[dock].screen);
            a.pop.win = Some(i);
            i
        }
    };
    let (at, z, s) = (a.wins[dock].at, a.wins[dock].z, a.wins[dock].screen);
    a.wins[i].screen = s;
    a.wins[i].ui.scroll_set("stk", 0.0, true);
    a.place_win(i, at, z);
    a.show_win(i, true);
    dock::update(a, dock);
    a.dirty();
}
pub fn hide(a: &mut App) {
    stop(a);
    if !a.pop.up() {
        return;
    }
    unpeek(a);
    if matches!(a.pop.what, What::Previews(_)) {
        a.pop.seen = a.now();
    }
    let (now, d) = (a.now(), a.pop.dock);
    let p = &mut a.pop;
    p.key.clear();
    p.closing = Some(now);
    p.on = false;
    let gen = p.gen;
    p.fades = false;
    let card = matches!(p.what, What::Card(_));
    let ms = if card { liquid::GOES } else { OUT + 10.0 };
    a.after(ms, move |a| {
        if a.pop.gen == gen && a.pop.closing.is_some() {
            a.pop.closing = None;
            a.pop.what = What::None;
            a.pop.before = None;
            drop_live(a);
            if let Some(w) = a.pop.win {
                a.show_win(w, false);
            }
            dock::update(a, d);
        }
    });
    if !card {
        a.after(0.0, move |a| dock::update(a, d)); // it may have been what kept the dock in sight
    }
    a.dirty();
}
/// it opens downwards from the bar at the top; from what is inside the panel, upwards as ever
fn below(a: &App, anchor: R) -> bool {
    a.cfg.top() && a.bar(a.pop.dock).is_some_and(|b| anchor.y < b.goal.get().bottom())
}
/// is a point of the screen over it, or in the gap between it and the dock?
pub fn over(a: &App, p: (i32, i32)) -> bool {
    let Some(w) = a.pop.win.filter(|_| a.pop.up()).map(|i| &a.wins[i]) else { return false };
    let up = if below(a, a.pop.anchor) { 12.0 } else { 0.0 };
    let gap = 12.0;
    let r = rect(w.at[0] as f32 + w.hot.x * w.z, w.at[1] as f32 + (w.hot.y - up) * w.z, w.hot.w * w.z, (w.hot.h + gap) * w.z);
    w.hot.w > 0.0 && r.has(p.0 as f32, p.1 as f32)
}
/// the mouse moved
pub fn follow(a: &mut App, _p: (i32, i32), over: bool) {
    if !a.pop.up() {
        return;
    }
    if over {
        a.pop.entered = true;
        let (mut h, mut l) = (std::mem::take(&mut a.pop.hide_t), std::mem::take(&mut a.pop.leave_t));
        a.work.cancel(&mut h);
        a.work.cancel(&mut l);
    } else if a.pop.auto() {
        if !a.pop.on && a.pop.hide_t == 0 {
            a.pop.hide_t = a.after(160.0, |a| {
                a.pop.hide_t = 0;
                hide(a)
            });
        }
    } else if a.pop.entered && a.pop.leave_t == 0 && a.pop.card().is_empty() && !a.lent() {
        // menus and tray stay longer
        a.pop.leave_t = a.after(2500.0, |a| {
            a.pop.leave_t = 0;
            hide(a)
        });
    }
}
/// a press there shouldn't close what is open: the button does it itself
pub fn toggles(t: &El, x: f32, y: f32) -> bool {
    let mut v = Vec::new();
    t.hit(x, y, 1, &mut v);
    v.iter().any(|(e, _)| e.key.as_ref().is_some_and(|k| k == "trayBtn" || k == "ptrayBtn" || card::button(k) || k.starts_with("stack:") || k.starts_with("pstack:")))
}

// ---------------------------------------------------------------- the island of a button
/// how long a menu takes to go
const OUT: f64 = 170.0;
pub fn card(a: &mut App, i: usize, what: &'static str, r: R) {
    let key = format!("card:{what}");
    if a.pop.key == key {
        return hide(a);
    }
    island::player(a, false);
    show(a, i, key, What::Card(what), r);
    card::opened(a, what);
}
/// the whole section, there where its island was
pub fn expand(a: &mut App, tab: &str, view: &'static str) {
    let (dock, x) = (a.pop.dock, a.pop.anchor.mid().0);
    let was = a.pop.win.map(|w| a.wins[w].hot).filter(|r| a.cfg.full() && r.w > 0.0);
    panel::open(a, dock, tab);
    (a.panel.at, a.panel.from) = (Some(x), was);
    a.pop.fades = was.is_some();
    if view == "audio" {
        panel::page(a, view);
        sysctl::outputs(a);
        sysctl::sessions(a);
    }
}
fn ends(t: &Theme, high: f32) -> f32 {
    t.outer(high / 2.0) + if t.square() { 4.0 } else { 15.0 }
}
/// how wide the island of the time has to be for what grows out of it
pub fn needs(a: &App, i: usize, high: f32, cx: &Cx) -> f32 {
    // also while that sinks back into it
    if !matches!(a.pop.what, What::Card("clock")) || a.pop.dock != i || a.pop.fades {
        return 0.0;
    }
    card::face(a, i, "clock").natural(cx).0 + ends(&a.theme, high) * 2.0 + 2.0
}
/// It grows out of the bar above (or below) its button, one piece with it; where it would be wider than what it comes from it
/// stands a little apart
fn grown(a: &App, i: usize, ui: &Ui, what: &str) -> (El, R) {
    let (t, p, w, top) = (&a.theme, &a.pop, &a.wins[i], a.cfg.top());
    let (z, vw, vh) = (w.z, w.at[2] as f32 / w.z, w.at[3] as f32 / w.z);
    let whole = |v: f32| (v * z).round() / z;
    let e = card::face(a, i, what).color(t.fg);
    let (bw, bh) = e.natural(&Cx { g: &a.g, z, ui });
    let (bw, bh) = ((bw * z / 2.0).ceil() * 2.0 / z, whole(bh + 0.4));
    let (b, at) = (a.bar(p.dock).unwrap(), p.anchor.mid().0);
    let mut bar = b.goal.get();
    // away from the round ends, with room for the curves at its sides
    let end = ends(t, bar.h);
    if let Some((_, p)) = b.islands.get() {
        bar = p.into_iter().find(|r| at >= r.x && at <= r.right()).unwrap_or(bar);
        if bar == p[1] {
            // the island of the time gets as wide as this needs (bar.rs)
            let w = bar.w.max(bw + end * 2.0);
            bar = rect(bar.mid().0 - w / 2.0, bar.y, w, bar.h);
        }
    }
    let place = |x0: f32, x1: f32| (at - bw / 2.0).min(x1 - bw).max(x0);
    let mut x = place(bar.x + end, bar.right() - end);
    let fused = bar.w - end * 2.0 >= bw;
    if !fused {
        x = place(6.0, vw - 6.0);
    }
    let x = whole(x);
    let off = if fused { 0.0 } else { shell::BELOW };
    if !p.swap && ui.since(hash(&("grown", p.gen)), 0.0, 1.0) == 0.0 {
        [("card/w", p.anchor.w), ("card/h", 0.0), ("card/x", at), ("card/off", off)].iter().for_each(|(k, v)| ui.jump(k, *v));
    }
    // it widens before it rises; it goes back as a drop does (liquid.rs)
    let back = p.closing.is_some() && !p.fades;
    if !p.swap && ui.since(hash(&("grownm", p.gen)), 0.0, 1.0) == 0.0 {
        ui.jump("card/m", 0.0);
    }
    let melt = liquid::melt(ui, "card/m", !back);
    let (rw, rh, mid) = if back {
        (ui.spring("card/w", p.anchor.w.max(56.0), 600.0, 1.0), ui.spring("card/h", 0.0, 540.0, 1.0), ui.spring("card/x", at, 560.0, 1.0))
    } else {
        (ui.spring("card/w", bw, 390.0, 0.86), ui.spring("card/h", bh, 440.0, 0.84), ui.spring("card/x", x + bw / 2.0, 400.0, 0.92))
    };
    let (off, rh) = (ui.spring("card/off", off, 400.0, 1.0), rh.max(0.0));
    let (size, clear) = liquid::held(melt);
    let mut shown = Ease::Glide.at(ui.since(hash(&("grownin", p.gen)), if p.before.is_some() { 60.0 } else { 70.0 }, 320.0));
    let mut o = 1.0;
    if let Some(t0) = p.closing {
        ui.keep();
        if p.fades {
            o = 1.0 - (((a.now() - t0) / 180.0) as f32).min(1.0);
        } else {
            shown *= clear;
        }
    }
    let (rw, rh) = ((rw * z / 2.0).round() * 2.0 / z, whole(rh));
    let all = |e: El| e.at(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    let edge = whole(if top { bar.bottom() } else { bar.y });
    let sides = (mid - bar.x - end, bar.right() - end - mid);
    let ripples = p.closing.filter(|_| back).and_then(|t0| liquid::ripples(a, i, mid, edge, top, sides, ((a.now() - t0) / liquid::GOES) as f32, (bh / 26.0).min(6.0)));
    if rh <= 0.0 {
        return (all(stack(ripples.into_iter().collect())), R::default());
    }
    let y = |h: f32, off: f32| whole(if top { edge + off } else { edge - off - h });
    let r = rect(whole(mid - rw / 2.0), y(rh, off), rw, rh);
    let q = if t.square() { 3.0_f32.min(rh) } else { t.outer(rh.min(24.0)) };
    let radii = match (fused, top) {
        (true, true) => (0.0, q),
        (true, false) => (q, 0.0),
        _ => (q, q),
    };
    // a hair of it goes under the bar, unless one sees through them
    let hair = if t.sheer() || !fused { 0.0 } else { 1.0 / z };
    let body = if top { rect(r.x, r.y - hair, r.w, r.h + hair) } else { rect(r.x, r.y, r.w, r.h + hair) };
    // its shadow never falls on the bar
    let side = if top { rect(0.0, edge, vw, vh - edge) } else { rect(0.0, 0.0, vw, edge) };
    let grown = (rh / 90.0).min(1.0);
    let shade = all(draw(move |p, _, _, _| p.clip(side, || p.outside(r, radii, || p.shadow(r, q, 10.0, 30.0, 0.45 * grown))))).inert(true);
    let end = t.outer(bar.h / 2.0);
    let room = (r.x - bar.x - end, bar.right() - end - r.right());
    let drop = (melt > 0.0).then(|| liquid::Drop { r, q, melt, line: edge, top, room: (room.0.max(0.0), room.1.max(0.0)), wave: fused && !t.square(), deep: 0.0 });
    let mut v = match &drop {
        Some(d) => vec![d.shade(side, if t.sheer() { 0.0 } else { 0.45 * grown }), d.ground(a, i, t.bar, if fused { 0.0 } else { 1.0 })],
        None => vec![shade, shell::ground(a, i, body, radii, if fused { 0.0 } else { 1.0 }, true, true)],
    };
    if drop.is_none() && fused && !t.square() {
        v.push(island::joint(a, i, r, rh, q, t.bar, top, room));
    }
    v.extend(ripples);
    let left = Some((rw - bw) / 2.0);
    // what is inside comes nearer as it grows
    let near = |e: El, w: f32, h: f32, k: f32| e.w(w).h(h).shift(0.0, h / 2.0 * (1.0 - k) * if top { -1.0 } else { 1.0 }, k);
    let stand = |e: El, left: Option<f32>| if top { e.at(Some(0.0), None, None, left) } else { e.at(None, None, Some(0.0), left) };
    let mut inside = vec![];
    // the one before gives way to it
    let gone = Ease::Glide.at(ui.since(hash(&("grownout", p.gen)), 0.0, 200.0));
    if let Some(b) = p.before.filter(|_| gone < 1.0) {
        let e = card::face(a, i, b).color(t.fg);
        let (w, h) = e.natural(&Cx { g: &a.g, z, ui });
        inside.push(stand(near(e, w, h, 1.0 - 0.04 * gone).opacity(1.0 - gone).inert(true), Some((rw - w) / 2.0)));
    }
    inside.push(stand(near(e, bw, bh, if melt > 0.0 { size } else { 0.95 + 0.05 * shown }).opacity(shown).inert(p.closing.is_some()), left));
    let mut hold = stack(inside).w(rw).h(rh).clip().radius(radii.0).key("pop").hover(|_, _, _| {});
    hold.radius_b = Some(radii.1);
    hold.cut = drop.map(|d| d.outline());
    v.push(hold.at(Some(r.y), None, None, Some(r.x)));
    (all(stack(v)).opacity(o), if p.closing.is_some() { R::default() } else { rect(x, y(bh, off), bw, bh) })
}

// ---------------------------------------------------------------- previews
/// the pointer is on an app's icon
pub fn hover(a: &mut App, i: usize, key: &str, r: R, has: bool) {
    let mut t = std::mem::take(&mut a.pop.show_t);
    a.work.cancel(&mut t);
    if a.pop.up() && !a.pop.auto() {
        return; // a menu is open
    }
    if !has {
        // no windows: its name, in place of the previews
        unhover_now(a);
        return match item(a, i, key) {
            Some(it) => name(a, i, it.name, r, true),
            None => {}
        };
    }
    let k = format!("pv:{key}");
    a.pop.on = true;
    if a.pop.key == k {
        let mut t = std::mem::take(&mut a.pop.hide_t);
        return a.work.cancel(&mut t);
    }
    let soon = matches!(a.pop.what, What::Previews(_)) || a.now() - a.pop.seen < 600.0;
    let key = key.to_string();
    a.pop.show_t = a.after(if soon { 0.0 } else { 140.0 }, move |a| {
        a.pop.show_t = 0;
        if let Some(it) = item(a, i, &key).filter(|x| !x.wins.is_empty()) {
            show(a, i, k, What::Previews(it), r);
            a.pop.on = true;
        }
    });
}
pub fn unhover(a: &mut App) {
    a.pop.on = false;
    let mut t = std::mem::take(&mut a.pop.show_t);
    a.work.cancel(&mut t);
    let c = a.cursor();
    let o = over(a, c);
    follow(a, c, o);
}
pub fn unhover_now(a: &mut App) {
    a.pop.on = false;
    let mut t = std::mem::take(&mut a.pop.show_t);
    a.work.cancel(&mut t);
    if a.pop.auto() {
        hide(a);
    }
}
pub fn tip(a: &mut App, i: usize, s: String, r: R) {
    show(a, i, "tip".into(), What::Tip(s), r);
    a.pop.hide_t = a.after(1200.0, |a| {
        a.pop.hide_t = 0;
        hide(a)
    });
}
/// the name of a button that only has a symbol, once the pointer has stayed on it for a moment
pub fn name(a: &mut App, i: usize, s: impl Into<String>, r: R, on: bool) {
    let s = s.into();
    if !on {
        return unhover_now(a);
    }
    if a.pop.up() && !a.pop.auto() {
        return; // a menu is open
    }
    let mut t = std::mem::take(&mut a.pop.show_t);
    a.work.cancel(&mut t);
    a.pop.show_t = a.after(350.0, move |a| {
        a.pop.show_t = 0;
        show(a, i, format!("name:{s}"), What::Tip(s), r);
        a.pop.on = true;
    });
}
/// the windows changed: the previews follow, a menu keeps what it said
pub fn windows_changed(a: &mut App) {
    let What::Previews(it) = &a.pop.what else { return };
    if !a.pop.up() {
        return;
    }
    let (key, was) = (it.key.clone(), it.wins.clone());
    match item(a, a.pop.dock, &key).filter(|x| !x.wins.is_empty()) {
        Some(n) if n.wins != was => a.pop.what = What::Previews(n),
        Some(_) => {}
        None => hide(a),
    }
}
/// resting on a preview for a moment shows the window on the desktop
fn peek(a: &mut App, hwnd: i64, on: bool) {
    let mut t = std::mem::take(&mut a.pop.peek_t);
    a.work.cancel(&mut t);
    unpeek(a);
    if on {
        a.pop.peek_t = a.after(600.0, move |a| {
            a.pop.peek_t = 0;
            a.pop.peeking = true;
            let keep = a.pop.win.map_or(0, |w| a.wins[w].vis.0 as isize as i64);
            a.tell("peek", json!({ "hwnd": hwnd, "on": true, "keep": keep }));
        });
    }
}
/// asks a window to close; the previews stay, with the others
fn shut(a: &mut App, hwnd: i64) {
    let mut t = std::mem::take(&mut a.pop.peek_t);
    a.work.cancel(&mut t);
    unpeek(a);
    a.tell("winclose", json!({ "hwnds": [hwnd] }));
}
fn unpeek(a: &mut App) {
    if std::mem::take(&mut a.pop.peeking) {
        a.tell("peek", json!({ "hwnd": 0, "on": false }));
    }
}
fn drop_live(a: &mut App) {
    no_pictures(&mut a.pop.live);
}
pub fn no_pictures(live: &mut Vec<Live>) {
    for l in live.drain(..) {
        unsafe {
            let _ = DwmUnregisterThumbnail(l.id);
        }
    }
}
/// after each frame: Windows' live pictures go into their boxes, once these have landed
pub fn drawn(a: &mut App, i: usize) {
    let now = a.now();
    if a.bench || (a.pop.live.is_empty() && !matches!(a.pop.what, What::Previews(_))) {
        return;
    }
    let (tree, z, vis) = (a.wins[i].tree.clone(), a.wins[i].z, a.wins[i].vis);
    let landed = a.wins[i].ui.since(hash(&("pop", a.pop.gen)), 0.0, 180.0) >= 1.0;
    let mut boxes: Vec<(i64, R)> = Vec::new();
    if let (What::Previews(it), Some(t)) = (&a.pop.what, &tree) {
        boxes = it.wins.iter().filter_map(|w| Some((w.hwnd, t.find(&format!("live:{}", w.hwnd))?.rect))).collect();
    }
    let out = a.pop.closing.map(|t| 1.0 - ((now - t) / (OUT - 30.0)).min(1.0));
    if pictures(&mut a.pop.live, vis, z, now, &boxes, landed, out) || !landed {
        a.dirty_win(i);
    }
}
/// Windows' live pictures in their boxes, from when these have landed; out: how much is left while they go. true: still moving
pub fn pictures(live: &mut Vec<Live>, vis: HWND, z: f32, now: f64, boxes: &[(i64, R)], landed: bool, out: Option<f64>) -> bool {
    let mut going = false;
    unsafe {
        live.retain(|l| {
            let stay = boxes.iter().any(|b| b.0 == l.hwnd);
            if !stay {
                let _ = DwmUnregisterThumbnail(l.id);
            }
            stay
        });
        for &(hwnd, r) in boxes {
            let old = live.iter().position(|l| l.hwnd == hwnd);
            if old.is_none() && (!landed || out.is_some()) {
                continue;
            }
            let n = old.unwrap_or_else(|| {
                picture(live, vis, hwnd, now);
                live.len().wrapping_sub(1)
            });
            let Some(l) = live.get_mut(n).filter(|l| l.hwnd == hwnd) else { continue };
            let k = ((now - l.since) / 110.0).min(1.0) * out.unwrap_or(1.0);
            going |= k < 1.0;
            // the whole window, in its own proportions
            let (bw, bh) = (r.w * z, r.h * z);
            let (mut w, mut h) = (bw, bh);
            if let Ok(s) = DwmQueryThumbnailSourceSize(l.id) {
                if s.cx > 0 && s.cy > 0 {
                    let f = (bw / s.cx as f32).min(bh / s.cy as f32);
                    (w, h) = (s.cx as f32 * f, s.cy as f32 * f);
                }
            }
            let (x, y) = ((r.x * z + (bw - w) / 2.0).round() as i32, (r.y * z + (bh - h) / 2.0).round() as i32);
            let at = ([x, y, x + w.round() as i32, y + h.round() as i32], (255.0 * k) as u8);
            if std::mem::replace(&mut l.at, at) == at {
                continue;
            }
            let p = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_OPACITY | DWM_TNP_VISIBLE | DWM_TNP_SOURCECLIENTAREAONLY,
                rcDestination: RECT { left: x, top: y, right: x + w.round() as i32, bottom: y + h.round() as i32 },
                opacity: (255.0 * k) as u8,
                fVisible: true.into(),
                ..Default::default()
            };
            let _ = DwmUpdateThumbnailProperties(l.id, &p);
        }
    }
    going
}

// ---------------------------------------------------------------- an app's menu
/// what programs can do from the command line
fn actions(exe: &str) -> &'static [(&'static str, &'static str)] {
    match base_low(exe).as_str() {
        "chrome.exe" | "brave.exe" if base_low(exe).starts_with('b') => &[("New private window", "--incognito"), ("New window", "--new-window")],
        "chrome.exe" => &[("New incognito window", "--incognito"), ("New window", "--new-window")],
        "msedge.exe" => &[("New InPrivate window", "--inprivate"), ("New window", "--new-window")],
        "opera.exe" | "opera_gx.exe" | "launcher.exe" => &[("New private window", "--private")],
        "firefox.exe" => &[("New private window", "-private-window"), ("New window", "-new-window")],
        "code.exe" => &[("New window", "--new-window")],
        _ => &[],
    }
}
/// the apps of the Store can't
pub fn can_admin(path: &str) -> bool {
    matches!(sys::ext(path).as_str(), "exe" | "lnk") || path.strip_prefix("shell:AppsFolder\\").is_some_and(|id| !id.contains('!'))
}
pub fn app_menu(a: &mut App, i: usize, key: &str, r: R) {
    let Some(it) = item(a, i, key) else { return };
    let from = it.wins.first().map_or(it.path.clone(), |w| w.exe.clone());
    let (path, hwnd) = (it.path.clone(), it.wins.first().map_or(0, |w| w.hwnd));
    show(a, i, format!("menu:{key}"), What::Menu(Menu { exe: String::new(), it, recent: vec![], tasks: vec![] }), r);
    let gen = a.pop.gen;
    // its recent files: shortcuts in Windows' Recent folder, those of the kinds that app opens
    a.job(
        move || {
            let exe = sys::target(&from);
            let dir = std::path::Path::new(&sys::env("APPDATA")).join(r"Microsoft\Windows\Recent");
            let mut l: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|f| sys::ext(&f.file_name().to_string_lossy()) == "lnk").filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path()))).collect();
            l.sort_by_key(|f| std::cmp::Reverse(f.0));
            let files: Vec<String> = l.iter().take(150).filter_map(|f| sys::link(&f.1.to_string_lossy())).map(|x| x.0).filter(|t| !matches!(sys::ext(t).as_str(), "" | "exe" | "lnk")).collect();
            (exe, files)
        },
        move |a, (exe, files)| {
            a.ask("tasks", json!({ "path": path, "exe": exe, "hwnd": hwnd }), move |a, r| {
                let s = |v: &Value| v.as_str().unwrap_or("").to_string();
                let all: Vec<Task> = r.ok().and_then(|v| v.as_array().map(|l| l.iter().take(10).map(|t| Task { name: s(&t["name"]), group: s(&t["group"]), run: t.clone() }).collect())).unwrap_or_default();
                let c = a.cursor();
                let still = a.pop.gen == gen && a.pop.up() && !over(a, c);
                if let (true, What::Menu(m)) = (still, &mut a.pop.what) {
                    m.tasks = all;
                    a.dirty();
                }
            });
            let mut need: Vec<String> = files.iter().map(|f| format!(".{}", sys::ext(f))).filter(|e| !a.pop.assoc.contains_key(e)).collect();
            need.sort();
            need.dedup();
            let ask = need.join(",");
            let then = move |a: &mut App, r: Result<Value, String>| {
                if let Ok(r) = r {
                    for e in need {
                        let v = r[&e].as_str().unwrap_or("").to_string();
                        a.pop.assoc.insert(e, v);
                    }
                }
                let me = base_low(&exe);
                let mine: Vec<String> = files.into_iter().filter(|f| a.pop.assoc.get(&format!(".{}", sys::ext(f))).is_some_and(|x| base_low(x) == me)).collect();
                a.job(
                    move || {
                        let mut v: Vec<String> = Vec::new();
                        for f in mine {
                            if v.len() < 7 && !v.contains(&f) && std::path::Path::new(&f).exists() {
                                v.push(f);
                            }
                        }
                        v
                    },
                    move |a, recent| {
                        let c = a.cursor();
                        let still = a.pop.gen == gen && a.pop.up() && !over(a, c); // nothing moves under the finger
                        if let (true, What::Menu(m)) = (still, &mut a.pop.what) {
                            (m.recent, m.exe) = (recent, exe);
                            a.dirty();
                        }
                    },
                );
            };
            if ask.is_empty() { then(a, Err(String::new())) } else { a.ask("assoc", json!({ "exts": ask }), then) }
        },
    );
}
fn pin(a: &mut App, name: &str, path: &str) {
    let mut v = a.cfg.pinned.clone();
    let n = v.len();
    v.retain(|p| !p.path.eq_ignore_ascii_case(path));
    if v.len() == n {
        v.push(Pin { name: name.into(), path: path.into() });
    }
    let v: Vec<_> = v.iter().map(|p| json!({ "name": p.name, "path": p.path })).collect();
    dock::save(a, json!({ "pinned": v }));
}
/// what to pin for an app of Start: its program, else its shortcut in the Start menu, else its Start entry (Store apps)
fn pin_path(id: &str, name: &str) -> String {
    use std::path::{Path, PathBuf};
    let root = |v: &str| sys::env(v);
    if let Some((g, rest)) = id.split_once("}\\").filter(|x| x.0.starts_with('{')) {
        let known = match g[1..].to_uppercase().as_str() {
            "6D809377-6AF0-444B-8957-A3773F02200E" => root("ProgramW6432"),
            "7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E" => root("ProgramFiles(x86)"),
            "1AC14E77-02E7-4E5D-B744-2EB1AE5198B7" => format!("{}\\System32", root("SystemRoot")),
            "F38BF404-1D43-42F2-9305-67DE0B28FC23" => root("SystemRoot"),
            _ => String::new(),
        };
        let p = Path::new(&known).join(rest);
        if !known.is_empty() && p.exists() {
            return p.to_string_lossy().into();
        }
    }
    if id.get(1..3) == Some(":\\") && Path::new(id).exists() {
        return id.into();
    }
    fn find(d: &Path, name: &str, deep: u32) -> Option<PathBuf> {
        let all: Vec<_> = std::fs::read_dir(d).ok()?.flatten().collect();
        if let Some(f) = all.iter().find(|f| f.file_name().to_string_lossy().to_lowercase() == name) {
            return Some(f.path());
        }
        all.iter().filter(|f| deep < 3 && f.file_type().is_ok_and(|t| t.is_dir())).find_map(|f| find(&f.path(), name, deep + 1))
    }
    let file = format!("{}.lnk", name.to_lowercase());
    ["APPDATA", "ProgramData"]
        .iter()
        .find_map(|r| find(&Path::new(&root(r)).join(r"Microsoft\Windows\Start Menu\Programs"), &file, 0))
        .map_or_else(|| format!("shell:AppsFolder\\{id}"), |p| p.to_string_lossy().into())
}
/// `path`: a program found by the search, which isn't an app of Start
pub fn start_menu(a: &mut App, i: usize, id: &str, name: &str, path: Option<&str>, r: R) {
    let (id, name, p) = (id.to_string(), name.to_string(), path.map(String::from));
    let (id2, name2) = (id.clone(), name.clone());
    a.job(move || p.unwrap_or_else(|| pin_path(&id2, &name2)), move |a, path| {
        if a.panel.open == Some(i) {
            show(a, i, format!("start:{path}"), What::Start(OfStart { id, name, path, moving: false }), r);
        }
    });
}

// ---------------------------------------------------------------- a folder's files
pub fn folder(a: &mut App, i: usize, path: &str, r: R) {
    let key = format!("stack:{path}");
    if a.pop.key == key {
        return hide(a);
    }
    let p = path.to_string();
    let d = p.clone();
    a.job(
        move || {
            let skip = |n: &str| matches!(n.to_lowercase().as_str(), "desktop.ini" | "thumbs.db") || n.starts_with("~$");
            let mut v: Vec<_> = std::fs::read_dir(&d).into_iter().flatten().flatten().filter(|f| !skip(&f.file_name().to_string_lossy())).filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path().to_string_lossy().into_owned()))).collect();
            v.sort_by_key(|f| std::cmp::Reverse(f.0));
            (v.len(), v.into_iter().take(24).map(|x| x.1).collect::<Vec<_>>())
        },
        move |a, (total, files)| show(a, i, key, What::Stack(Folder { path: p, files, total }), r),
    );
}
/// a file dragged out (into Explorer, an editor, a chat)
fn carry(a: &mut App, f: &str, e: &Ev) {
    match e.phase {
        Phase::Down => a.pop.from = (e.x, e.y),
        Phase::Move if a.pop.from.0 >= 0.0 && (e.x - a.pop.from.0).hypot(e.y - a.pop.from.1) > 6.0 => {
            a.pop.from.0 = -1e6;
            if a.bench {
                return a.did(&format!("drag {f}"));
            }
            drop::carry(f); // comes back when it has been let go
            hide(a);
        }
        _ => {}
    }
}

// ---------------------------------------------------------------- the quick menu
/// in place of Windows' own Start, which brings its taskbar out with it
pub fn quick(a: &mut App, i: usize, r: R) {
    if a.pop.key == "quick" {
        return hide(a);
    }
    show(a, i, "quick".into(), What::Quick, r);
}

/// the dock's own settings, from the point that was pressed; pressed elsewhere, it moves there
pub fn of_bar(a: &mut App, e: &Ev) {
    show(a, e.win, format!("bar:{:.0}", e.x), What::Bar, rect(e.x, e.y, 0.0, 0.0));
}

// ---------------------------------------------------------------- the tray
pub fn tray(a: &mut App, i: usize, r: R) {
    if a.pop.key == "tray" {
        return hide(a);
    }
    show(a, i, "tray".into(), What::Tray, r);
}
pub fn tray_changed(a: &mut App) {
    let urls: Vec<Value> = a.d.tray.iter().map(|t| t["icon"].clone()).collect();
    let all: Vec<u64> = urls.iter().map(|u| hash(u.as_str().unwrap_or(""))).collect();
    if a.pop.pics.len() > 200 {
        a.pop.pics.retain(|k, _| all.contains(k));
    }
    for (u, k) in urls.iter().zip(all) {
        if let std::collections::hash_map::Entry::Vacant(e) = a.pop.pics.entry(k) {
            e.insert(None);
            icons::from_value(a, u, move |a, p| {
                a.pop.pics.insert(k, p);
                a.dirty();
            });
        }
    }
    if a.d.tray.is_empty() && a.pop.key == "tray" {
        hide(a);
    }
    a.dirty();
}
fn tray_click(a: &mut App, id: &str) {
    let now = a.now();
    let twice = a.pop.last_tray.0 == id && now - a.pop.last_tray.1 < 450.0;
    a.pop.last_tray = (id.into(), now);
    a.tell("trayclick", json!({ "id": id, "button": if twice { "double" } else { "left" } }));
    if twice {
        return hide(a);
    }
    // a little time for a second click
    let gen = a.pop.gen;
    a.after(320.0, move |a| {
        if a.pop.gen == gen && a.pop.key == "tray" {
            hide(a)
        }
    });
}

// ---------------------------------------------------------------- how it looks
fn button(t: &theme::Theme, icon: &str, label: &str, key: &str, f: impl Fn(&mut App) + 'static) -> El {
    let i = if icon.is_empty() { el(Dir::Stack).sq(17.0) } else { ico(icon, 17.0) };
    row(vec![i.color(t.dim), text(label).grow(1.0)]).gap(9.0).pad(6.0, 10.0).radius(t.radius(9.0)).hbg(t.card_hi).key(key).click(move |a, _| f(a))
}
fn line(t: &theme::Theme, z: f32) -> El {
    el(Dir::Stack).h(1.0 / z).bg(t.line).mar(4.0, 6.0, 4.0, 6.0)
}
fn title(t: &theme::Theme, s: &str) -> El {
    text(s).size(10.5).bold().color(t.faint).mar(5.0, 10.0, 3.0, 10.0)
}
/// at least as wide as its longest line, between two limits
fn menu(a: &App, cx: &Cx, v: Vec<El>) -> El {
    let e = col(v);
    let w = e.natural(cx).0.clamp(210.0, 310.0);
    let _ = a;
    e.w(w)
}
fn face(a: &App, i: usize, cx: &Cx) -> El {
    let (t, z) = (&a.ptheme, a.wins[i].z);
    match &a.pop.what {
        What::None | What::Card(_) => el(Dir::Stack),
        What::Tip(s) => text(s).size(11.0),
        What::Previews(it) => {
            let px = (40.0 * z).round() as u32;
            let app = a.icons.get(&it.path, px, true);
            let one = |w: &dock::W| {
                let h = w.hwnd;
                let hold = stack(app.iter().map(|p| pic(p, 40.0, 40.0).opacity(0.6)).collect()).center().h(112.0).radius(t.radius(7.0)).bg(white(0.04)).key(format!("live:{h}")).hover(move |a, _, on| peek(a, h, on)); // over the picture only: at the × the window stays where it is
                // always in sight, so that one knows it is there; red under the pointer
                let x = row(vec![ico("x", 14.0)]).center().sq(20.0).radius(t.radius(7.0)).color(t.dim).hbg(rgb(0xff453a)).hcolor(white(1.0)).press(0.9).key(format!("prevx:{h}")).named(format!("Close {}", w.title)).click(move |a, _| shut(a, h));
                let head = row(vec![text(&w.title).size(11.0).lh(1.45).grow(1.0).shrink(), x]).gap(6.0).h(20.0).mar(0.0, 0.0, 5.0, 3.0);
                col(vec![head, hold])
                    .w(196.0)
                    .pad(6.0, 6.0)
                    .radius(t.radius(if t.glass { 14.0 } else { 10.0 }))
                    .bg(if w.active { t.card_hi } else { t.card })
                    .hbg(t.card_hi)
                    .key(format!("prev:{h}"))
                    .click(move |a, _| {
                        // the helper brings the window forward and only then ends the peek
                        a.pop.peeking = false;
                        a.tell("winact", json!({ "hwnd": h, "toggle": false }));
                        hide(a);
                    })
                    .middle(move |a, _| shut(a, h))
            };
            row(it.wins.iter().take(6).map(one).collect()).gap(6.0)
        }
        What::Menu(m) => {
            let mut v = Vec::new();
            if !m.recent.is_empty() {
                v.push(title(t, "Recent"));
                for (n, f) in m.recent.iter().enumerate() {
                    let p = f.clone();
                    v.push(button(t, "file", base(f), &format!("mf{n}"), move |a| {
                        a.open(&p);
                        hide(a)
                    }));
                }
                v.push(line(t, z));
            }
            // what the app says of itself; a few are known from before for those that say nothing
            for (n, x) in m.tasks.iter().enumerate() {
                if n > 0 && m.tasks[n - 1].group != x.group {
                    v.push(line(t, z));
                }
                if !x.group.is_empty() && (n == 0 || m.tasks[n - 1].group != x.group) {
                    v.push(title(t, &x.group));
                }
                let run = x.run.clone();
                v.push(button(t, "zap", &x.name, &format!("mt{n}"), move |a| {
                    sys::let_forward();
                    a.tell("runtask", run.clone());
                    hide(a)
                }));
            }
            if !m.tasks.is_empty() {
                v.push(line(t, z));
            }
            let acts = if m.tasks.is_empty() { actions(&m.exe) } else { &[] };
            for (n, (l, arg)) in acts.iter().enumerate() {
                let exe = m.exe.clone();
                v.push(button(t, "zap", l, &format!("ma{n}"), move |a| {
                    a.launch(&exe, &[arg]);
                    hide(a)
                }));
            }
            if !acts.is_empty() {
                v.push(line(t, z));
            }
            let ws = &m.it.wins;
            if let Some(w) = ws.iter().find(|w| w.active).or(ws.iter().min_by_key(|w| w.z)) {
                let h = w.hwnd;
                let snap = |(to, i): (&'static str, &str)| {
                    row(vec![ico(i, 20.0).color(t.dim)]).center().pad(6.0, 0.0).radius(t.radius(9.0)).hbg(t.card_hi).key(format!("snap:{to}")).click(move |a, _| {
                        a.tell("winsnap", json!({ "hwnd": h, "where": to }));
                        hide(a)
                    })
                };
                v.push(grid(4, [("left", "snapl"), ("right", "snapr"), ("max", "snapmax"), ("next", "snapnext")].map(snap).into()).gap(3.0));
                v.push(line(t, z));
            }
            let (p, n, q) = (m.it.path.clone(), m.it.name.clone(), m.it.path.clone());
            v.push(button(t, "plus", if ws.is_empty() { "Open" } else { "New window" }, "mnew", move |a| {
                a.open(&p);
                hide(a)
            }));
            if can_admin(&m.it.path) {
                let p = m.it.path.clone();
                v.push(button(t, "shield", "Run as administrator", "madmin", move |a| {
                    a.open_admin(&p);
                    hide(a)
                }));
            }
            v.push(button(t, "pin", if m.it.pinned { "Unpin from dock" } else { "Pin to dock" }, "mpin", move |a| {
                pin(a, &n, &q);
                hide(a)
            }));
            if !ws.is_empty() {
                let all: Vec<i64> = ws.iter().map(|w| w.hwnd).collect();
                let l = if all.len() > 1 { format!("Close all windows ({})", all.len()) } else { "Close window".into() };
                v.push(button(t, "x", &l, "mclose", move |a| {
                    a.tell("winclose", json!({ "hwnds": all }));
                    hide(a)
                }).hbg(t.red).hcolor(white(1.0)));
            }
            menu(a, cx, v)
        }
        What::Start(s) => {
            let mine = start::category(a, &s.id);
            if s.moving {
                let mut v = vec![title(t, "Move to")];
                for c in cats::CATS {
                    let id = s.id.clone();
                    v.push(button(t, if Some(c) == mine { "check" } else { "" }, c, &format!("mc:{c}"), move |a| {
                        let mut all = a.cfg.raw["startCats"].clone();
                        all[&id] = json!(c);
                        dock::save(a, json!({ "startCats": all }));
                        hide(a)
                    }));
                }
                return menu(a, cx, v);
            }
            let mut v = Vec::new();
            if !s.id.is_empty() {
                let (id, there) = (s.id.clone(), a.cfg.start_pins.contains(&s.id));
                v.push(button(t, "win", if there { "Unpin from Start" } else { "Pin to Start" }, "sstart", move |a| {
                    let mut l = a.cfg.start_pins.clone();
                    if there { l.retain(|x| *x != id) } else { l.push(id.clone()) }
                    dock::save(a, json!({ "startPins": l }));
                    hide(a)
                }));
            }
            let pinned = a.cfg.pinned.iter().any(|p| p.path.eq_ignore_ascii_case(&s.path));
            let (n, p, p2, p3, id) = (s.name.clone(), s.path.clone(), s.path.clone(), s.path.clone(), s.id.clone());
            v.push(button(t, "pin", if pinned { "Unpin from dock" } else { "Pin to dock" }, "spin", move |a| {
                pin(a, &n, &p);
                hide(a)
            }));
            v.push(button(t, "plus", "Open", "sopen", move |a| {
                if id.is_empty() { a.open(&p2) } else { start::launch(a, &id) }
                panel::close(a, "start");
            }));
            if let Some(c) = mine {
                v.push(button(t, "widgets", "Move to…", "smove", |a| {
                    if let What::Start(s) = &mut a.pop.what {
                        s.moving = true;
                    }
                }).push(sub(t, c)));
            }
            if s.path.get(1..3) == Some(":\\") {
                v.push(button(t, "folder", "Open file location", "sloc", move |a| {
                    a.reveal(&p3);
                    hide(a)
                }));
            }
            menu(a, cx, v)
        }
        What::Bar => {
            let c = &a.cfg;
            let one = |label: &str, key: &str, opts: &[(&str, &str)], cur: &str, set: &'static str| {
                // another shape puts the bar elsewhere: the menu goes
                let pick = seg(t, opts, cur, true, move |a, v| {
                    if set == "layout" {
                        hide(a);
                    }
                    dock::save(a, json!({ set: v }))
                });
                row(vec![text(label).color(t.dim).grow(1.0), pick.key(key)]).gap(14.0).pad(3.0, 10.0)
            };
            let flip = |icon: &str, label: &str, set: &'static str, on: bool| {
                button(t, icon, label, &format!("b:{set}"), move |a| dock::save(a, json!({ set: !on }))).push(switch(t, set, on))
            };
            let to = |icon: &str, label: &str, key: &str, sec: usize| button(t, icon, label, key, move |a| settings::open(a, a.pop.dock, sec));
            let mut v = vec![
                one("Shape", "b:layout", &[("floating", "Dock"), ("notch", "Notch"), ("top", "Top"), ("bottom", "Bottom")], &c.layout, "layout"),
                one("Corners", "b:corners", &[("default", "Default"), ("rounded", "Rounder"), ("square", "Square")], &c.corners, "corners"),
            ];
            if c.full() {
                v.push(one("Thickness", "b:size", &[("thin", "Thin"), ("normal", "Normal"), ("tall", "Tall")], &c.bar_size, "barSize"));
            }
            v.push(one("In sight", "b:shows", &[("always", "Always"), ("smart", "Smart"), ("hover", "On hover")], c.shows(), if c.full() { "topVisibility" } else { "visibility" }));
            v.push(line(t, z));
            v.push(if c.full() { flip("widgets", "Detached bar", "barFloat", c.bar_float) } else { flip("pin", "Attached to the edge", "snapEdge", c.snap_edge) });
            v.push(line(t, z));
            v.push(to("dock", "Dock settings", "b:dock", settings::LAYOUT));
            v.push(to("brush", "Colors", "b:look", settings::COLOR));
            v.push(button(t, "activity", "Task Manager", "b:tasks", |a| {
                a.open("taskmgr.exe");
                hide(a)
            }));
            let e = col(v);
            let w = e.natural(cx).0.max(290.0);
            e.w(w)
        }
        What::Quick => {
            let go = |icon: &str, l: &str, what: &'static str| {
                button(t, icon, l, &format!("q:{what}"), move |a| {
                    a.open(what);
                    hide(a)
                })
            };
            menu(a, cx, vec![
                go("folder", "File Explorer", "explorer.exe"),
                go("expand", "Terminal", "wt.exe"),
                go("activity", "Task Manager", "taskmgr.exe"),
                line(t, z),
                go("settings", "Windows settings", "ms-settings:"),
                go("widgets", "Installed apps", "ms-settings:appsfeatures"),
                go("cpu", "Device Manager", "devmgmt.msc"),
                go("disk", "Disk Management", "diskmgmt.msc"),
                line(t, z),
                button(t, "brush", "Nimbus settings", "q:nimbus", move |a| panel::open(a, a.pop.dock, "settings")),
                button(t, "monitor", "Show desktop", "q:desktop", |a| {
                    a.tell("keys", json!({ "vks": [0x5b, 0x44] }));
                    hide(a)
                }),
                button(t, "lock", "Lock", "q:lock", |a| {
                    hide(a);
                    power::run(a, "lock")
                }),
                button(t, "power", "Shut down or restart", "q:power", move |a| panel::open(a, a.pop.dock, "power")),
            ])
        }
        What::Stack(f) => {
            let (p, q) = (f.path.clone(), f.path.clone());
            let mut head = vec![text(base(&f.path)).bold().shrink()];
            if f.total > f.files.len() {
                head.push(sub(t, format!("{} of {}", f.files.len(), f.total)));
            }
            let open = chip(t, "Open", Tone::Plain).key("stopen").click(move |a, _| {
                a.open(&p);
                hide(a)
            });
            let gone = row(vec![ico("x", 15.0)]).center().pad(5.0, 8.0).radius(t.radius(99.0)).bg(t.card_hi).hbg(t.red).hcolor(white(1.0)).key("stgone").click(move |a, _| {
                let l: Vec<String> = a.cfg.stacks.iter().filter(|x| **x != q).cloned().collect();
                dock::save(a, json!({ "stacks": l }));
                hide(a)
            });
            let head = row(vec![row(head).gap(6.0).grow(1.0), open, gone]).gap(6.0).pads(2.0, 4.0, 8.0, 4.0);
            let one = |(n, f): (usize, &String)| {
                let small = |src: &str, s: f32| a.icons.get(src, (s * z).round() as u32, false).map(|p| {
                    let k = s / p.w.max(p.h) as f32;
                    pic(&p, p.w as f32 * k, p.h as f32 * k)
                });
                let thumb = if icons::pictured(f) { small(&format!("{}{f}", icons::THUMB), 52.0).map(|e| {
                    let h = e.h.unwrap_or(40.0).min(40.0);
                    e.h(h).cover().radius(t.radius(6.0))
                }) } else { None };
                let face = thumb.or_else(|| small(f, 36.0)).unwrap_or_else(|| ico("file", 28.0).color(t.dim));
                let (p1, p2) = (f.clone(), f.clone());
                let mut e = col(vec![row(vec![face]).center().h(40.0), text(base(f)).size(10.5).lh(1.25).lines(2).mid()]).gap(5.0).pads(8.0, 4.0, 6.0, 4.0).radius(t.radius(9.0)).hbg(t.card_hi);
                e.align = Al::Center;
                e.key(format!("stk:{n}"))
                    .drag(move |a, e| carry(a, &p1, e))
                    .click(move |a, _| {
                        if a.pop.from.0 >= 0.0 {
                            a.open(&p2);
                            hide(a)
                        }
                    })
            };
            let list = if f.files.is_empty() { sub(t, "Empty folder").pad(8.0, 4.0) } else {
                let g = grid(4, f.files.iter().enumerate().map(one).collect()).gap(4.0).w(356.0);
                let h = g.natural(cx).1.min(300.0);
                stack(vec![g]).h(h).scroll_y("stk")
            };
            col(vec![head, list]).w(356.0)
        }
        What::Tray => {
            let n = a.d.tray.len().clamp(1, 6);
            let one = |v: &Value| {
                let id = v["id"].as_str().unwrap_or("").to_string();
                let img = a.pop.pics.get(&hash(v["icon"].as_str().unwrap_or(""))).cloned().flatten();
                let s = (20.0 * z).round() / z;
                let (i1, i2) = (id.clone(), id.clone());
                row(img.iter().map(|p: &Rc<Pic>| pic(p, s, s)).collect()).center().sq(34.0).radius(t.radius(9.0)).hbg(t.card_hi).key(format!("tray:{id}")).named(v["tip"].as_str().unwrap_or("")).click(move |a, _| tray_click(a, &i1)).right(move |a, _| {
                    // the program's own menu opens and this stays
                    a.d.lent = a.now();
                    a.tell("trayclick", json!({ "id": i2, "button": "right" }))
                })
            };
            col(a.d.tray.chunks(n).map(|r| row(r.iter().map(one).collect()).gap(2.0)).collect()).gap(2.0)
        }
    }
}
pub fn view(a: &App, i: usize, ui: &Ui) -> (El, R) {
    let (t, p, w) = (&a.ptheme, &a.pop, &a.wins[i]);
    if matches!(p.what, What::None) {
        return (el(Dir::Stack), R::default());
    }
    if let What::Card(c) = p.what {
        return grown(a, i, ui, c);
    }
    let (vw, vh) = (w.at[2] as f32 / w.z, w.at[3] as f32 / w.z);
    let cx = Cx { g: &a.g, z: w.z, ui };
    let (py, px, r) = match p.what {
        What::Tip(_) => (3.0, 9.0, 8.0),
        What::Previews(_) => (6.0, 6.0, if t.glass { 18.0 } else { 14.0 }),
        What::Stack(_) => (8.0, 8.0, if t.glass { 18.0 } else { 14.0 }),
        _ => (5.0, 5.0, if t.glass { 18.0 } else { 14.0 }),
    };
    let inside = face(a, i, &cx);
    let e = stack(vec![inside]).pad(py, px).radius(t.radius(r)).bg(t.float).ring(0.0, t.edge).shade(8.0, 22.0, 0.45).key("pop").hover(|_, _, _| {});
    let whole = |v: f32| (v * w.z).round() / w.z;
    let (bw, bh) = e.natural(&cx);
    let (bw, bh) = (whole(bw + 0.4), whole(bh + 0.4));
    let (at, of_bar) = (p.anchor.mid().0, matches!(p.what, What::Bar));
    // from the point pressed it opens to the right, or to the left where there is no room; the others stand over their button
    let x = if !of_bar {
        at - bw / 2.0
    } else if at + bw + 6.0 <= vw {
        at - 4.0
    } else {
        at + 4.0 - bw
    };
    let x = whole(x.min(vw - bw - 6.0).max(6.0));
    let (down, bar) = (below(a, p.anchor), a.bar(p.dock).unwrap().goal.get());
    // the bar may change under its own menu
    let y = if down { bar.bottom() + shell::BELOW } else if of_bar && a.panel.open.is_none() { bar.y - shell::BELOW - bh } else { p.anchor.y - 10.0 - bh };
    let y = whole(y.clamp(4.0, (vh - bh).max(4.0)));
    let come = ui.since(hash(&("pop", p.gen)), 0.0, if p.swap { 180.0 } else { 260.0 });
    let k = Ease::Glide.at(come);
    let (op, dy, s) = match p.closing {
        Some(t0) => {
            ui.keep();
            let g = (((a.now() - t0) / OUT) as f32).min(1.0);
            let k = g * g * (3.0 - 2.0 * g);
            (1.0 - k, 8.0 * k, 1.0 - 0.04 * k)
        }
        None if p.swap => (k, 0.0, 1.0),
        None => (k, 8.0 * (1.0 - k), 0.96 + 0.04 * k),
    };
    // it grows from the side of the dock
    let dy = (dy + bh / 2.0 * (1.0 - s)) * if down { -1.0 } else { 1.0 };
    let dx = if of_bar { (at.clamp(x, x + bw) - x - bw / 2.0) * (1.0 - s) } else { 0.0 };
    let e = e.w(bw).h(bh).at(Some(y), None, None, Some(x)).opacity(op).shift(dx, dy, s).inert(p.closing.is_some());
    (stack(vec![e]), if p.closing.is_some() { R::default() } else { rect(x, y, bw, bh) })
}
