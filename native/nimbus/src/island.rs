//! The island: what is going on stays beside the time, in the bar; when something happens the time itself grows out of the bar,
//! says it, lets one act on it, and goes back in.
use crate::app::App;
use crate::bar::px;
use crate::color::*;
use crate::gfx::*;
use crate::sys::{now_ms, When};
use crate::theme::{Controls, Theme};
use crate::ui::*;
use crate::*;
use serde_json::json;
use std::cell::RefCell;
use std::collections::HashSet;

#[derive(Clone)]
pub struct Note {
    pub icon: &'static str,
    pub tone: u32,
    pub title: String,
    pub sub: String,
    pub bar: Option<f32>,
    pub right: String,
    pub art: Option<Img>,
    /// the song it speaks of
    pub track: String,
    /// the section a press opens
    pub go: &'static str,
}
impl Default for Note {
    fn default() -> Self {
        Note { icon: "", tone: 0, title: String::new(), sub: String::new(), bar: None, right: String::new(), art: None, track: String::new(), go: "controls" }
    }
}
/// something that is going on: it stays beside the time as long as it lasts
#[derive(Clone)]
struct Live {
    id: &'static str,
    icon: &'static str,
    /// the program it is about
    app: String,
    tone: u32,
    title: String,
    words: String,
    k: Option<f32>,
}
/// what the island holds once it has grown
#[derive(Clone)]
enum Face {
    Note(Note),
    /// something going on, looked at closely
    Big(&'static str),
    /// the bar is out of sight: what is going on stays at the edge of the screen
    Small,
}
#[derive(Default)]
pub struct Island {
    cur: Option<Note>,
    big: Option<&'static str>,
    /// under the mouse: it doesn't go away
    held: bool,
    t: u64,
    said: HashSet<String>,
    bt: Option<Vec<String>>,
    low: HashSet<String>,
    last: RefCell<Option<Face>>,
    /// the words change with a soft fade
    key: RefCell<(String, u32)>,
}
const ORANGE: u32 = 0xff9f0a;
const RED: u32 = 0xff453a;
const GREEN: u32 = 0x30d158;
const BLUE: u32 = 0x0a84ff;
const PINK: u32 = 0xff375f;

/// events show up beside the time this long before (ms)
const SOON: f64 = 15.0 * 60000.0;

fn lives(a: &App) -> Vec<Live> {
    let mut v = Vec::new();
    if !a.cfg.island {
        return v;
    }
    if let Some((left, total, runs)) = a.cal.timer() {
        v.push(Live { id: "timer", icon: if runs { "clock" } else { "pause" }, app: String::new(), tone: ORANGE, title: "Timer".into(), words: calendar::clock(left.ceil() as i64), k: Some((left / total) as f32) });
    }
    // a copy, a download, an export: what apps show on their taskbar button
    let mut all: Vec<_> = a.d.progress.iter().filter(|p| matches!(p.1 .0, 2 | 4 | 8) && p.1 .1 < 1000.0).collect();
    all.sort_by_key(|p| *p.0);
    if let Some((w, p)) = all.iter().find_map(|(h, p)| Some((a.d.windows.iter().find(|w| w.hwnd == **h)?, *p))) {
        let tone = match p.0 {
            4 => RED,
            8 => 0xffd60a,
            _ => GREEN,
        };
        v.push(Live { id: "work", icon: "", app: w.exe.clone(), tone, title: w.title.clone(), words: format!("{:.0}%", p.1 / 10.0), k: Some((p.1 / 1000.0) as f32) });
    }
    let now = now_ms();
    if let Some(e) = a.cal.events.iter().find(|e| !e.all_day && e.start > now && e.start - now <= SOON) {
        let m = ((e.start - now) / 60000.0).ceil();
        v.push(Live { id: "soon", icon: "calendar", app: String::new(), tone: RED, title: e.title.clone(), words: format!("{m:.0} min"), k: Some(((e.start - now) / SOON) as f32) });
    }
    v
}
fn face(a: &App) -> Option<Face> {
    let m = a.main_win();
    if !a.cfg.island || a.panel.open == Some(m) {
        return None;
    }
    if let Some(n) = &a.island.cur {
        return Some(Face::Note(n.clone()));
    }
    let all = lives(a);
    if let Some(id) = a.island.big.filter(|id| all.iter().any(|l| l.id == *id)) {
        return Some(Face::Big(id));
    }
    (!all.is_empty() && a.bar(m).is_some_and(|b| b.hidden)).then_some(Face::Small)
}
pub fn up(a: &App) -> bool {
    face(a).is_some()
}
pub fn show(a: &mut App, n: Note, ms: f64) {
    if !a.cfg.island || a.panel.open == Some(a.main_win()) {
        return;
    }
    a.island.cur = Some(n);
    if !a.island.held {
        go_in(a, ms);
    }
    look(a);
}
/// back into the bar after a while
fn go_in(a: &mut App, ms: f64) {
    let mut t = a.island.t;
    a.work.cancel(&mut t);
    a.island.t = a.after(ms, |a| {
        a.island.t = 0;
        (a.island.cur, a.island.big) = (None, None);
        look(a);
    });
}
/// the mouse is on it, or has left
fn hold(a: &mut App, on: bool) {
    a.island.held = on;
    if on {
        let mut t = std::mem::take(&mut a.island.t);
        a.work.cancel(&mut t);
    } else {
        go_in(a, if a.island.cur.is_some() { 1200.0 } else { 350.0 });
    }
}
/// resting on what is going on opens it
fn peek(a: &mut App, id: &'static str, on: bool) {
    pop::unhover_now(a);
    if !on {
        return go_in(a, 350.0);
    }
    let w = a.main_win();
    shell::stop_wait(a, w); // the notch opens its panel only when rested on elsewhere
    let mut t = a.island.t;
    a.work.cancel(&mut t);
    a.island.t = a.after(180.0, move |a| {
        a.island.t = 0;
        a.island.big = Some(id);
        look(a);
    });
}
/// a press on it: the section it speaks of
fn enter(a: &mut App, to: &'static str) {
    (a.island.cur, a.island.big, a.island.held) = (None, None, false);
    if to == "work" {
        let h = a.d.progress.keys().min().copied().filter(|h| a.d.windows.iter().any(|w| w.hwnd == *h));
        return if let Some(h) = h { a.tell("winact", json!({ "hwnd": h, "toggle": false })) };
    }
    let w = a.main_win();
    panel::open(a, w, to);
}
/// something changed in what it shows
pub fn look(a: &mut App) {
    let w = a.main_win();
    if w < a.wins.len() {
        a.dirty_win(w);
    }
}
/// keys, wheel, any app: in place of Windows' own pop-up
pub fn volume(a: &mut App, vol: f32, mute: bool) {
    if !a.sys.held("vol") {
        (a.sys.vol, a.sys.mute) = (vol, mute); // not while the slider or the wheel is moving
    }
    let n = Note { icon: if mute || vol <= 0.0 { "mute" } else { "vol" }, title: if mute { "Muted" } else { "Volume" }.into(), bar: Some(if mute { 0.0 } else { vol / 100.0 }), ..Default::default() };
    show(a, n, 1500.0);
}
/// the bar already says it in the notch; the cover may come after the title
pub fn track(a: &mut App, new: bool) {
    let Some(m) = &a.media.now else { return };
    let k = m.track();
    if new && !a.cfg.notch() {
        let n = Note { icon: "music", tone: PINK, title: m.title.clone(), sub: if m.artist.is_empty() { notes::pretty(&m.app) } else { m.artist.clone() }, art: a.media.art.clone(), track: k, go: "music", ..Default::default() };
        show(a, n, 3500.0);
    } else if let Some(c) = a.island.cur.as_mut().filter(|c| c.track == k) {
        c.art = a.media.art.clone();
        look(a);
    }
}
pub fn hush(a: &mut App, on: bool) {
    let n = Note { icon: if on { "belloff" } else { "bell" }, title: "Do not disturb".into(), right: if on { "On" } else { "Off" }.into(), go: "notifs", ..Default::default() };
    show(a, n, 1800.0);
}
pub fn time_up(a: &mut App) {
    show(a, Note { icon: "clock", tone: ORANGE, title: "Time is up!".into(), sub: "Timer".into(), go: "calendar", ..Default::default() }, 6000.0);
}
pub fn start(a: &mut App) {
    a.work.every(500.0, |a| {
        if a.cal.timer().is_some() || !a.d.progress.is_empty() {
            look(a);
        }
    });
    a.work.every(15000.0, soon);
    a.work.every(20000.0, |a| sysctl::ask_flip(a, "dnd")); // the bell shows it, and Windows can change it by itself
    a.after(4000.0, |a| {
        bluetooth(a);
        a.work.every(45000.0, bluetooth);
    });
}
/// calendar events 5 minutes before, and reminders when they're due
fn soon(a: &mut App) {
    if !a.cfg.island {
        return;
    }
    let now = now_ms();
    let mut out = Vec::new();
    for e in a.cal.events.iter().filter(|e| !e.all_day && e.start > now && e.start - now <= 5.0 * 60000.0) {
        if a.island.said.insert(format!("{}{}", e.title, e.start)) {
            let m = ((e.start - now) / 60000.0).round().max(1.0);
            out.push(Note { icon: "calendar", tone: RED, title: e.title.clone(), sub: format!("In {m} min · {}", When::at(e.start).hm()), go: "calendar", ..Default::default() });
        }
    }
    for r in a.cfg.reminders.iter().filter(|r| !r.done && r.at <= now && now - r.at <= 60000.0) {
        if a.island.said.insert(format!("r{}", r.id)) {
            out.push(Note { icon: "bell", tone: ORANGE, title: r.text.clone(), sub: "Reminder".into(), go: "calendar", ..Default::default() });
        }
    }
    out.into_iter().for_each(|n| show(a, n, 8000.0));
}
/// headphones and the like: connected, battery low
fn bluetooth(a: &mut App) {
    if !a.cfg.island {
        return;
    }
    a.ask("btbattery", json!({}), |a, r| {
        let Some(list) = r.ok().and_then(|v| v.as_array().cloned()) else { return };
        let all: Vec<(String, Option<i64>)> = list.iter().map(|b| (b["name"].as_str().unwrap_or("").to_string(), b["pct"].as_i64())).collect();
        let before = a.island.bt.replace(all.iter().map(|b| b.0.clone()).collect());
        for (name, pct) in all {
            let right = pct.map_or(String::new(), |p| format!("{p}%"));
            let n = |icon, tone, sub: &str| Note { icon, tone, title: name.clone(), sub: sub.into(), right: right.clone(), ..Default::default() };
            if before.as_ref().is_some_and(|b| !b.contains(&name)) {
                show(a, n("headphones", BLUE, "Connected"), 4000.0);
            }
            if pct.is_some_and(|p| p <= 15) && a.island.low.insert(name.clone()) && before.is_some() {
                show(a, n("battery", RED, "Battery low"), 6000.0);
            }
            if pct.is_some_and(|p| p > 25) {
                a.island.low.remove(&name);
            }
        }
    });
}

// ---------------------------------------------------------------- how it looks
/// how much of it is there: the time gives way to it in the bar
pub fn seen(a: &App, i: usize, ui: &Ui) -> f32 {
    let up = i == a.main_win() && up(a);
    ui.to("isl/o", up as u8 as f32, if up { 140.0 } else { 260.0 }, Ease::Linear)
}
/// its own ground is always dark, whatever the theme; the rest is the theme's
fn dark(t: &Theme) -> Theme {
    let w = white(1.0);
    if !t.light {
        return Theme { fg: w, ..t.clone() };
    }
    let (l, c, h) = t.seed.lch();
    let c = oklch(l.max(0.8), c.min(0.16), h);
    Theme { light: false, fg: w, dim: white(0.62), faint: white(0.4), card: white(0.1), card_hi: white(0.18), track: white(0.22), fill: c, accent: c, ..t.clone() }
}
/// how far it is, around its symbol or the picture of the program
fn ring(a: &App, z: f32, l: &Live, s: f32) -> El {
    let ring = bare_ring(l, s);
    if l.app.is_empty() {
        return ring;
    }
    stack(vec![ring, kit::icon_box(a, &l.app, s * 0.6, z, 3.0, "")]).center().sq(s)
}
fn bare_ring(l: &Live, s: f32) -> El {
    let (c, k, icon) = (rgb(l.tone), l.k.unwrap_or(1.0), l.icon);
    draw(move |p, r, _, ui| {
        let (x, y) = r.mid();
        let q = s / 2.0 - 1.2;
        let k = ui.to(&format!("isl/r{icon}{s}"), k, 400.0, Ease::Linear);
        p.ring(x, y, q, s * 0.09, 1.0, c.a(0.25));
        if k > 0.0 {
            p.ring(x, y, q, s * 0.09, k.min(1.0), c);
        }
        if !icon.is_empty() {
            p.icon(icon, s * 0.52, x, y, c);
        }
    })
    .sq(s)
}
/// what is going on, beside the time: a press opens it, resting on it shows more
pub fn beside(a: &App, i: usize, high: f32) -> Vec<El> {
    if i != a.main_win() {
        return vec![];
    }
    let t = &a.theme;
    let one = |l: &Live| {
        let id = l.id;
        let e = row(vec![ring(a, a.wins[i].z, l, 19.0), text(&l.words).size(12.5).bold().color(t.fg)]).gap(6.0).h(high).pads(0.0, 10.0, 0.0, 7.0).radius(t.radius(high / 2.0)).bg(rgb(l.tone).a(0.14)).hbg(rgb(l.tone).a(0.24)).press(0.96).key(format!("live:{id}"));
        e.click(move |a, _| enter(a, if id == "work" { id } else { "calendar" })).hover(move |a, _, on| peek(a, id, on))
    };
    lives(a).iter().map(one).collect()
}
fn tool(t: &Theme, icon: &str, key: &str, f: impl Fn(&mut App) + 'static) -> El {
    let e = kit::ibtn(t, icon, 16.0).radius(t.radius(15.0)).color(t.fg).key(format!("isl:{key}"));
    let e = if t.ctl == Controls::Outline { e.ring(1.2, t.ring.unwrap_or(NONE)) } else { e.bg(t.card_hi) };
    e.click(move |a, _| f(a))
}
fn words(t: &Theme, title: &str, sub: &str) -> El {
    let mut v = vec![text(title).bold().lh(1.25)];
    if !sub.is_empty() {
        v.push(text(sub).size(11.0).lh(1.25).color(t.dim));
    }
    col(v).grow(1.0).shrink()
}
fn note(a: &App, t: &Theme, z: f32, n: &Note, ui: &Ui) -> El {
    let s = px(z, 32.0);
    let sound = n.icon == "vol" || n.icon == "mute";
    let ic = match &n.art {
        Some(p) => pic(p, s, s).cover().radius(t.radius(9.0)),
        None => row(vec![ico(n.icon, 18.0)]).center().sq(s).radius(t.radius(s / 2.0)).bg(if n.tone == 0 { t.accent.a(0.2) } else { rgb(n.tone).a(0.2) }).color(if n.tone == 0 { t.accent } else { rgb(n.tone) }),
    };
    let ic = if sound { ic.hbg(t.accent.a(0.32)).key("isl:mute").click(|a, _| {
        let m = !a.sys.mute;
        sysctl::set_mute(a, m);
        let v = a.sys.vol;
        volume(a, v, m)
    }) } else { ic };
    let mut v = vec![ic];
    if let (true, Some(b)) = (sound, n.bar) {
        // the volume is moved right here
        let v0 = ui.to("isl/v", b.clamp(0.0, 1.0), 130.0, Ease::Linear);
        v.push(kit::slider(t, "isl/vol", v0, false, None, |a, v, ph| {
            if ph != Phase::Up {
                sysctl::set_volume(a, (v * 100.0).round());
                if let Some(n) = &mut a.island.cur {
                    n.bar = Some(v);
                }
            }
        }).w(190.0));
        v.push(text(format!("{:.0}", b * 100.0)).bold().end().w(26.0));
    } else {
        v.push(words(t, &n.title, &n.sub));
    }
    if !n.track.is_empty() {
        let live = a.media.now.as_ref().is_some_and(|m| m.playing);
        for (i, k) in [("prev", "prev"), (if live { "pause" } else { "play" }, "toggle"), ("next", "next")] {
            v.push(tool(t, i, k, move |a| media::press(a, k)));
        }
    }
    if !n.right.is_empty() {
        v.push(text(&n.right).size(12.0).bold().color(t.accent).end().min_w(22.0));
    }
    row(v).gap(10.0).pads(7.0, 16.0, 7.0, 8.0)
}
fn big(a: &App, t: &Theme, z: f32, id: &str) -> El {
    let Some(l) = lives(a).into_iter().find(|l| l.id == id) else { return row(vec![text("Done").bold()]).pad(12.0, 20.0) };
    let ic = if l.app.is_empty() { bare_ring(&l, 36.0) } else { kit::icon_box(a, &l.app, 32.0, z, 8.0, "") };
    let v = match id {
        "timer" => {
            let runs = a.cal.timer().is_some_and(|t| t.2);
            vec![
                ic,
                col(vec![text(&l.words).size(19.0).bold().lh(1.15), text(if runs { "Timer" } else { "Paused" }).size(11.0).lh(1.2).color(t.dim)]).grow(1.0).min_w(86.0),
                tool(t, "plus", "more", calendar::a_minute_more),
                tool(t, if runs { "pause" } else { "play" }, "pause", calendar::go),
                tool(t, "x", "stop", calendar::stop),
            ]
        }
        "work" => {
            let bar = kit::meter(t, "islwork", l.k.unwrap_or(0.0), 5.0, rgb(l.tone));
            vec![ic, col(vec![text(&l.title).size(12.5).bold().lh(1.25), bar]).gap(6.0).w(230.0), text(&l.words).bold().end().min_w(34.0)]
        }
        _ => vec![ic, words(t, &l.title, &format!("In {}", l.words))],
    };
    row(v).gap(10.0).pads(9.0, 16.0, 9.0, 10.0)
}
/// where it comes out of: how large it is there, and how far from the side of the screen the dock is on; `off`: how far once out
pub struct Spot {
    pub from: (f32, f32),
    pub off0: f32,
    pub off: f32,
    /// at least this wide and high
    pub least: (f32, f32),
    /// it comes out of a bar that ends here, and stays joined to it
    pub bar: Option<f32>,
    /// how much of it stays out of sight, behind the dock it rises from
    pub sunk: f32,
    /// at most this wide
    pub most: f32,
    /// the same ground as what it comes out of: there from the first moment, without fading in
    pub same: bool,
}
/// the island, and the part of it that takes the mouse
pub fn view(a: &App, i: usize, ui: &Ui, spot: Spot) -> Option<(El, R)> {
    if i != a.main_win() {
        return None;
    }
    let (z, t) = (a.wins[i].z, &dark(&a.theme));
    let now = face(a);
    let is_up = now.is_some();
    let o = seen(a, i, ui);
    let k = ui.to("isl/k", is_up as u8 as f32, if is_up { 460.0 } else { 300.0 }, if is_up { Ease::Glide } else { Ease::Settle });
    if let Some(f) = now {
        *a.island.last.borrow_mut() = Some(f);
    }
    let last = a.island.last.borrow().clone().filter(|_| is_up || k > 0.0)?;
    let (e, key, tone, to) = match &last {
        Face::Note(n) => (note(a, t, z, n, ui), n.title.clone(), n.tone, n.go),
        Face::Big(id) => (big(a, t, z, id), id.to_string(), lives(a).iter().find(|l| l.id == *id).map_or(0, |l| l.tone), if *id == "work" { id } else { "calendar" }),
        Face::Small => {
            let v = lives(a).iter().map(|l| row(vec![ring(a, z, l, 19.0), text(&l.words).size(12.5).bold()]).gap(6.0)).collect();
            (row(v).gap(12.0).pads(6.0, 13.0, 6.0, 7.0), "small".into(), 0, "calendar")
        }
    };
    let gen = {
        let mut g = a.island.key.borrow_mut();
        if g.0 != key {
            *g = (key, g.1 + 1);
        }
        g.1
    };
    let whole = |v: f32| (v * z).round() / z;
    let (w, h) = e.natural(&Cx { g: &a.g, z, ui });
    let (w, h) = ((w.clamp(if matches!(last, Face::Small) { 0.0 } else { 190.0 }, spot.most).max(spot.least.0) * z / 2.0).ceil() * 2.0 / z, whole((h + 0.4).max(spot.least.1)) + spot.sunk);
    let tall = h - spot.sunk;
    // while it is out it goes from one size to the other; when it comes out it already has its own
    let ms = if k > 0.0 { 340.0 } else { 1.0 };
    let (w1, h1) = (ui.to("isl/w", w, ms, Ease::Glide), ui.to("isl/h", h, ms, Ease::Glide));
    let mix = |x: f32, y: f32| x + (y - x) * k;
    let off = mix(ui.to("isl/f", spot.off0, 360.0, Ease::Glide), ui.to("isl/b", spot.off, 360.0, Ease::Glide));
    let (vw, vh) = (a.wins[i].at[2] as f32 / z, a.wins[i].at[3] as f32 / z);
    let (rw, rh) = ((mix(spot.from.0, w1) * z / 2.0).round() * 2.0 / z, whole(mix(spot.from.1, h1)));
    let top = a.cfg.top();
    let r = rect((vw - rw) / 2.0, whole(if top { off } else { vh - off - rh }), rw, rh);
    let q = if t.square() { 3.0 * k } else { t.outer((rh / 2.0).min(24.0)) };
    let words = ((k - 0.35) / 0.5).clamp(0.0, 1.0) * Ease::Glide.at(ui.since(hash(&("isl", gen)), 0.0, 240.0));
    let c = if tone == 0 { t.accent } else { rgb(tone) };
    let base = if a.theme.light { black(1.0) } else { t.base.a(1.0) };
    // the light of what it speaks of, from its symbol
    let light = draw(move |p, r, _, _| p.glow(r, (q, q), (r.x + 24.0, r.mid().1), (r.w * 0.55, r.h * 1.5), c.a(0.2 * k))).at(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert(true);
    // the corners between the bar and what comes out of it are round too
    let (rise, soft) = (spot.bar.map_or(0.0, |b| off + rh - b), !t.square());
    let joint = draw(move |p, all, _, _| {
        let f = (rise * 0.9).min(15.0);
        if f < 1.0 || !soft {
            return;
        }
        // measured from the line where the bar ends, towards where it grows: a circle that touches both the line and the island
        let (y, up) = if top { (r.bottom() - rise, -1.0) } else { (r.y + rise, 1.0) };
        let c = rise - q; // the middle of the island's own corner
        let (far, deep) = if f < c { (f, 0.0) } else { (((q + f).powi(2) - (f - c).powi(2)).max(0.0).sqrt() - q, c - f) };
        let end = if f < c { std::f32::consts::FRAC_PI_2 } else { (far + q).atan2(-deep) };
        for side in [-1.0, 1.0] {
            let x = if side < 0.0 { r.x - far } else { r.right() + far };
            let arc: Vec<(f32, f32)> = (0..=16).map(|n| (n as f32 / 16.0 * end).sin_cos()).map(|(s, c)| (all.x + x - side * f * s, y - up * (f - f * c))).collect();
            p.curve(&arc, 0.2, base, Some((y + up, base, base)));
        }
    })
    .at(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
    .inert(true);
    // it stays where it will be, and is uncovered
    let e = e.w(w).h(tall).at(Some((rh - spot.sunk - tall) / 2.0), None, None, Some((rw - w) / 2.0)).opacity(words);
    let e = stack(vec![light, e]).w(rw).h(rh).clip().radius(q).bg(base).shade(10.0 * k, 30.0 * k, 0.45 * k).color(white(1.0)).key("island");
    let e = e.click(move |a, _| enter(a, to)).hover(|a, _, on| hold(a, on)).wheel(|a, e| bar::volume(a, e.win, e.delta, e.rect));
    let e = e.at(Some(r.y), None, None, Some(r.x)).inert(!is_up);
    let e = stack(vec![joint, e]).at(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).opacity(if is_up && spot.same { 1.0 } else { o });
    Some((e, if is_up { r } else { R::default() }))
}
