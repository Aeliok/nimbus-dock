//! The island: what is going on stays beside the time, in the bar; when something happens the time itself grows out of the bar,
//! says it, lets one act on it, and goes back in. While something plays it stays out, small, with the song.
use crate::app::App;
use crate::bar::px;
use crate::color::*;
use crate::gfx::*;
use crate::sys::{now_ms, When};
use crate::theme::{Controls, Theme};
use crate::ui::*;
use crate::*;
use serde_json::json;
use std::cell::{Cell, RefCell};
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
    /// the volume of this program, not of everything
    pub app: String,
}
impl Default for Note {
    fn default() -> Self {
        Note { icon: "", tone: 0, title: String::new(), sub: String::new(), bar: None, right: String::new(), art: None, track: String::new(), go: "controls", app: String::new() }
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
    /// what is playing: it stays as long as it plays
    Song,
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
    /// something plays, or has only just stopped
    music: bool,
    music_t: u64,
    song: Note,
    /// what it held last beside the song
    more: RefCell<Option<Face>>,
    /// from the end of the bar to that place
    tail: Cell<f32>,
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
impl Note {
    fn sound(&self) -> bool {
        self.icon == "vol" || self.icon == "mute"
    }
}
/// The volume is to be seen wherever one is, since Windows' own pop-up is not there: over a game too, where the window of the
/// dock comes back just for it
pub fn over_game(a: &App) -> bool {
    a.cfg.island && a.d.fullscreen && a.panel.open != Some(a.main_win()) && a.island.cur.as_ref().is_some_and(Note::sound)
}
fn face(a: &App) -> Option<Face> {
    let m = a.main_win();
    let open = a.panel.open == Some(m);
    if !a.cfg.island {
        return None;
    }
    // over a panel and over a game nothing but the volume
    if open || a.d.fullscreen {
        if let Some(n) = a.island.cur.as_ref().filter(|n| n.sound()) {
            return Some(Face::Note(n.clone()));
        }
        if a.d.fullscreen && !open || !a.cfg.full() {
            return None;
        }
    }
    let hidden = a.bar(m).is_some_and(|b| b.hidden);
    let song = a.island.music && !a.cfg.notch() && !hidden; // the notch says it by itself
    if !open {
        if song && is_open(a) {
            return Some(Face::Big("player"));
        }
        if let Some(n) = &a.island.cur {
            return Some(Face::Note(n.clone()));
        }
        let all = lives(a);
        if let Some(id) = a.island.big.filter(|id| if *id == "music" { song } else { all.iter().any(|l| l.id == *id) }) {
            return Some(Face::Big(id));
        }
        if hidden && !all.is_empty() {
            return Some(Face::Small);
        }
    }
    song.then_some(Face::Song)
}
/// how wide it is with the song
/// (in the wide bar name and artist are on one line)
pub fn song_w(a: &App) -> f32 {
    if a.cfg.full() { 300.0 } else { 240.0 }
}
/// the bar keeps a place for the song
pub fn has_place(a: &App, i: usize) -> bool {
    i == a.main_win() && a.cfg.island && a.island.music && !a.cfg.notch()
}
/// while something plays the island stands there, and whatever happens is said there; else it comes out of the middle
pub fn aside(a: &App) -> bool {
    // the floating dock turns into its panel: the place is not there then
    has_place(a, a.main_win()) && a.bar(a.main_win()).is_some_and(|b| !b.hidden) && (a.panel.open != Some(a.main_win()) || a.cfg.full())
}
/// something has grown out of the bar where the song stands: it can be wider than its place
pub fn grows(a: &App) -> bool {
    aside(a) && matches!(face(a), Some(Face::Note(_) | Face::Big(_)))
}
/// the whole player has grown out of the bar
pub fn is_open(a: &App) -> bool {
    a.island.big == Some("player")
}
pub fn player(a: &mut App, on: bool) {
    if is_open(a) == on {
        return;
    }
    let mut t = std::mem::take(&mut a.island.t);
    a.work.cancel(&mut t);
    (a.island.cur, a.island.big) = (None, on.then_some("player"));
    if on {
        pop::hide(a);
        panel::close(a, "small player");
    }
    let w = a.main_win();
    a.after(0.0, move |a| {
        dock::update(a, w); // it keeps the bar in sight
        dock::poll(a); // and presses elsewhere are listened to
    });
    look(a);
}
/// a press on the window of the dock: is it on the island?
pub fn on_it(t: &El, x: f32, y: f32) -> bool {
    let mut v = Vec::new();
    t.hit(x, y, 1, &mut v);
    v.iter().any(|(e, _)| e.key.as_ref().is_some_and(|k| k == "song" || k == "island"))
}
/// the middle of that place, in a bar that ends at `right`
pub fn place(a: &App, i: usize, right: f32, room: f32) -> f32 {
    if let Some((b, p)) = a.wins[i].tree.as_ref().and_then(|t| Some((t.find("bar")?, t.find("songplace")?))) {
        a.island.tail.set(b.rect.right() - p.rect.right());
    }
    right - a.island.tail.get() - room / 2.0
}
/// it began to play, or stopped: a pause between two songs doesn't count
pub fn playing(a: &mut App) {
    if a.media.now.as_ref().is_some_and(|m| m.playing) {
        let mut t = std::mem::take(&mut a.island.music_t);
        a.work.cancel(&mut t);
        a.island.music = true;
    } else if a.island.music && a.island.music_t == 0 {
        stops(a);
    }
    look(a);
}
/// something plays, or has only just stopped: the bar, the dock and the notch tell the song for as long as this
pub fn sings(a: &App) -> bool {
    a.island.music && a.media.now.is_some()
}
fn stops(a: &mut App) {
    a.island.music_t = a.after(1500.0, |a| {
        a.island.music_t = 0;
        if a.island.held || is_open(a) {
            return stops(a); // it may be started again from here
        }
        a.island.music = false;
        look(a);
    });
}
pub fn up(a: &App) -> bool {
    face(a).is_some()
}
pub fn show(a: &mut App, n: Note, ms: f64) {
    if !a.cfg.island || a.panel.open == Some(a.main_win()) && !n.sound() {
        return;
    }
    if is_open(a) {
        return look(a); // the player says it all
    }
    a.island.cur = Some(n);
    // nothing of it is under the mouse over a game
    if !a.island.held || over_game(a) {
        go_in(a, ms);
    }
    game(a);
    look(a);
}
/// the window of the dock comes back over a game, and goes again
fn game(a: &mut App) {
    if a.d.fullscreen {
        let w = a.main_win();
        dock::update(a, w);
    }
}
/// back into the bar after a while
fn go_in(a: &mut App, ms: f64) {
    let mut t = a.island.t;
    a.work.cancel(&mut t);
    a.island.t = a.after(ms, |a| {
        a.island.t = 0;
        a.island.cur = None;
        if !is_open(a) {
            a.island.big = None;
        }
        game(a);
        look(a);
    });
}
/// the mouse is on it, or has left
fn hold(a: &mut App, on: bool) {
    a.island.held = on;
    if on && a.island.music {
        sysctl::sessions(a); // the wheel starts from where it is now
    }
    if is_open(a) {
        return;
    }
    let small = a.island.cur.is_none() && a.island.big.is_none();
    if on && small {
        // resting on the song opens it, unless something beside it is about to open
        if a.island.music && a.island.t == 0 {
            pop::unhover_now(a);
            a.island.t = a.after(260.0, |a| {
                a.island.t = 0;
                a.island.big = Some("music");
                look(a);
            });
        }
    } else if on || small {
        let mut t = std::mem::take(&mut a.island.t);
        a.work.cancel(&mut t);
    } else {
        go_in(a, if a.island.cur.is_some() { 1200.0 } else { 350.0 });
    }
}
/// resting on what is going on opens it
fn peek(a: &mut App, id: &'static str, on: bool) {
    pop::unhover_now(a);
    if is_open(a) {
        return;
    }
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
    if to == "song" {
        let on = !is_open(a);
        return player(a, on);
    }
    (a.island.cur, a.island.big, a.island.held) = (None, None, false);
    let mut t = std::mem::take(&mut a.island.t);
    a.work.cancel(&mut t);
    look(a);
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
/// keys, wheel, any app: in place of Windows' own pop-up. `key`: one was pressed, even if there was nothing left to change
pub fn volume(a: &mut App, vol: f32, mute: bool, key: bool) {
    let told = !key && (a.sys.held("vol") || (a.sys.vol.round(), a.sys.mute) == (vol.round(), mute));
    if !a.sys.held("vol") {
        (a.sys.vol, a.sys.mute) = (vol, mute); // not while the slider or the wheel is moving
    }
    if told && (a.panel.open == Some(a.main_win()) || a.pop.card() == "vol") {
        return; // changed in the panel itself, which shows it
    }
    uia::say(a, &if mute { "Muted".into() } else { format!("Volume {vol:.0}%") });
    let on = a.screen_in_use();
    if a.cfg.island && a.wins[a.main_win()].screen != on {
        return osd::show(a, on, vol, mute);
    }
    let n = Note { icon: if mute || vol <= 0.0 { "mute" } else { "vol" }, title: if mute { "Muted" } else { "Volume" }.into(), bar: Some(if mute { 0.0 } else { vol / 100.0 }), ..Default::default() };
    show(a, n, 1500.0);
}
/// the same for what plays alone, moved over its song
pub fn app_volume(a: &mut App) {
    let Some(s) = media::sound(a).cloned() else { return };
    uia::say(a, &format!("{} {:.0}%", s.name, s.vol));
    show(a, Note { icon: if s.mute || s.vol <= 0.0 { "mute" } else { "vol" }, title: s.name, bar: Some(if s.mute { 0.0 } else { s.vol / 100.0 }), app: s.exe, ..Default::default() }, 1500.0);
}
/// the mouse is on it, or its player is open
pub fn near_song(a: &App) -> bool {
    a.island.held || is_open(a)
}
/// the bar already says it in the notch; the cover may come after the title
pub fn track(a: &mut App, new: bool) {
    let Some(m) = &a.media.now else { return };
    let k = m.track();
    let n = Note { icon: "music", title: m.title.clone(), sub: if m.artist.is_empty() { notes::pretty(&m.app) } else { m.artist.clone() }, art: a.media.art.clone(), track: k.clone(), go: "music", ..Default::default() };
    a.island.song = n.clone();
    if new && !a.cfg.notch() {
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
pub fn mic(a: &mut App, off: bool) {
    let n = Note { icon: if off { "micoff" } else { "mic" }, tone: if off { RED } else { GREEN }, title: "Microphone".into(), right: if off { "Off" } else { "On" }.into(), ..Default::default() };
    show(a, n, 1800.0);
}
pub fn battery(a: &mut App, pct: u32) {
    show(a, Note { icon: "battery", tone: RED, title: "Battery low".into(), sub: "Plug in the PC".into(), right: format!("{pct}%"), ..Default::default() }, 6000.0);
}
/// the keys of a portable PC, in place of Windows' own pop-up
pub fn brightness(a: &mut App, v: f32) {
    let n = Note { icon: "sun", title: "Brightness".into(), right: format!("{v:.0}%"), ..Default::default() };
    show(a, n, 1500.0);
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
    let up = i == a.main_win() && up(a) && !aside(a);
    ui.to("isl/o", up as u8 as f32, if up { 140.0 } else { 330.0 }, Ease::Linear)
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
        e.click(move |a, e| match id {
            "work" => enter(a, id),
            _ if a.cfg.notch() => enter(a, "calendar"),
            _ => bar::tap(a, e, "clock", "calendar"),
        }).hover(move |a, _, on| peek(a, id, on))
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
    let (sound, own) = (n.sound(), !n.app.is_empty());
    let side = (22.0 * z).round();
    let ic = match (&n.art, a.icons.get(&n.app, side as u32, false).filter(|_| own)) {
        (_, Some(p)) => row(vec![pic(&p, side / z, side / z).opacity(if n.icon == "mute" { 0.35 } else { 1.0 })]).center().sq(s).radius(t.radius(s / 2.0)).bg(t.accent.a(0.2)),
        (Some(p), _) => pic(p, s, s).cover().radius(t.radius(9.0)),
        _ => row(vec![ico(n.icon, 18.0)]).center().sq(s).radius(t.radius(s / 2.0)).bg(if n.tone == 0 { t.accent.a(0.2) } else { rgb(n.tone).a(0.2) }).color(if n.tone == 0 { t.accent } else { rgb(n.tone) }),
    };
    let ic = if sound { ic.hbg(t.accent.a(0.32)).key("isl:mute").click(move |a, _| {
        if own {
            media::mute(a);
            return app_volume(a);
        }
        let m = !a.sys.mute;
        sysctl::set_mute(a, m);
        let v = a.sys.vol;
        volume(a, v, m, false)
    }) } else { ic };
    let mut v = vec![ic];
    if let (true, Some(b)) = (sound, n.bar) {
        // the volume is moved right here
        let v0 = ui.to("isl/v", b.clamp(0.0, 1.0), 130.0, Ease::Linear);
        v.push(kit::slider(t, "isl/vol", v0, false, None, move |a, v, ph| {
            if ph != Phase::Up {
                let to = (v * 100.0).round();
                if own { media::set_volume(a, to) } else { sysctl::set_volume(a, to) }
                if let Some(n) = &mut a.island.cur {
                    n.bar = Some(v);
                }
            }
        }).w(if aside(a) { 142.0 } else { 190.0 }));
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
/// the song, straight on the ground of the bar: its cover with how far it is around it, its name, the bars that dance.
/// While the player is out the player says the name, and here is how far it is
fn song(a: &App, t: &Theme, z: f32, h: f32, ui: &Ui) -> El {
    let (n, m, open) = (&a.island.song, a.media.now.as_ref(), is_open(a));
    let s = px(z, (h - 5.0).min(46.0));
    let (c, round) = (t.accent, !t.square());
    let k = m.filter(|m| m.dur > 0.0).map(|m| (media::pos(a) / m.dur) as f32);
    let line = draw(move |p, r, _, _| {
        if let Some(k) = k.filter(|_| round) {
            let ((x, y), w) = (r.mid(), if s > 36.0 { 2.4 } else { 1.8 });
            p.ring(x, y, s / 2.0 - w / 2.0, w, 1.0, c.a(0.24));
            p.ring(x, y, s / 2.0 - w / 2.0, w, k.clamp(0.0, 1.0), c);
        }
    })
    .sq(s);
    let d = px(z, if round { s - if s > 36.0 { 10.0 } else { 7.0 } } else { s - 4.0 });
    let art = match &n.art {
        Some(p) => pic(p, d, d).cover().radius(if round { d / 2.0 } else { 3.0 }),
        None => row(vec![ico("music", d * 0.6)]).center().sq(d).color(c),
    };
    let (first, second) = match m.filter(|_| open) {
        Some(m) if m.dur > 0.0 => (format!("{} / {}", media::time(media::pos(a)), media::time(m.dur)), notes::pretty(&m.app)),
        Some(m) => ("Live".into(), notes::pretty(&m.app)),
        None => (n.title.clone(), n.sub.clone()),
    };
    let names = if h > 44.0 {
        let mut v = vec![text(first).size(13.2).bold().lh(1.25)];
        if !second.is_empty() {
            v.push(text(second).size(11.5).lh(1.25).color(t.dim));
        }
        col(v).gap(1.0)
    } else {
        let mut v = vec![text(first).size(12.8).bold().shrink()];
        if !second.is_empty() {
            v.push(text(format!("\u{b7} {second}")).size(12.5).color(t.dim).shrink());
        }
        row(v).gap(4.0)
    };
    let new = Ease::Glide.at(ui.since(hash(&("sng", open, &n.title)), 0.0, 260.0));
    row(vec![stack(vec![line, art]).center().sq(s), names.grow(1.0).shrink().opacity(new), shell::eq(a, t, z, true)]).gap(11.0).pads(0.0, 16.0, 0.0, 9.0).color(t.fg)
}
/// where the song stands: the middle of its place, how much room the bar has made for it so far, how far the bar is from
/// the side of the screen, and how high it is
pub struct Place {
    pub at: f32,
    pub room: f32,
    pub off: f32,
    pub high: f32,
}
/// The song in its place, and what grows there out of the bar: its buttons, a notice, the whole player. All of it has the
/// ground of the bar and no edge towards it, so that it is one piece. First the shadow, for behind the bar; then the rest,
/// and the part that takes the mouse outside of the bar.
pub fn beside_song(a: &App, i: usize, ui: &Ui, s: Place) -> Option<(El, El, R)> {
    if i != a.main_win() {
        return None;
    }
    let (z, t, top) = (a.wins[i].z, &a.theme, a.cfg.top());
    let on = aside(a);
    let k = ui.spring("sng/k", on as u8 as f32, if on { 440.0 } else { 400.0 }, 1.0).max(0.0);
    let o = ui.to("sng/o", on as u8 as f32, if on { 140.0 } else { 260.0 }, Ease::Linear);
    if !on && k <= 0.0 {
        *a.island.more.borrow_mut() = None;
        return None;
    }
    let now = match face(a).filter(|_| on) {
        Some(Face::Song | Face::Small) | None => None,
        Some(Face::Note(n)) if n.go == "music" => Some(Face::Big("music")),
        f => f,
    };
    let (more, whole_one) = (now.is_some(), matches!(now, Some(Face::Big("player"))));
    if more {
        *a.island.more.borrow_mut() = now;
    }
    let last = a.island.more.borrow().clone();
    let (wide, whole) = (song_w(a), |v: f32| (v * z).round() / z);
    let (vw, vh) = (a.wins[i].at[2] as f32 / z, a.wins[i].at[3] as f32 / z);
    let inside = last.as_ref().map(|f| {
        let (e, key, to) = match f {
            Face::Note(n) => (note(a, t, z, n, ui), n.title.clone(), n.go),
            Face::Big("player") => (media::mini(a), "player".into(), ""),
            Face::Big("music") => (media::few_keys(a, t), "music".into(), "song"),
            Face::Big(id) => (big(a, t, z, id), id.to_string(), if *id == "work" { *id } else { "calendar" }),
            _ => (el(Dir::Stack), String::new(), ""),
        };
        let (w, h) = e.natural(&Cx { g: &a.g, z, ui });
        (e, key, to, (whole(w.clamp(wide, 380.0)), whole(h + 0.4)))
    });
    let to_size = inside.as_ref().filter(|_| more).map_or((wide, 0.0), |e| e.3);
    if k <= 0.0 {
        ui.jump("sng/w", to_size.0);
        ui.jump("sng/h", to_size.1);
    }
    let (w1, h1) = if more { (ui.spring("sng/w", to_size.0, 390.0, 0.88), ui.spring("sng/h", to_size.1, 440.0, 0.86)) } else { (ui.spring("sng/w", to_size.0, 600.0, 1.0), ui.spring("sng/h", to_size.1, 540.0, 1.0)) };
    let (melt, gone) = (liquid::melt(ui, "sng/m", more), liquid::gone(ui, "sng/g", more));
    let h1 = h1.max(0.0);
    let pl = ui.to("sng/p", whole_one as u8 as f32, 320.0, Ease::Linear);

    // coming and going it never covers what is beside it
    let fit = |w: f32| if k < 1.0 { (90.0 + (w - 90.0) * k).min(s.room).max(0.0) } else { w };
    let even = |w: f32| (w * z / 2.0).floor() * 2.0 / z;
    let (uw, lw) = (even(fit(w1)), even(fit(wide)));
    let uh = whole(h1 * k);
    let mid = |w: f32| whole(s.at.clamp(w / 2.0 + 6.0, (vw - w / 2.0 - 6.0).max(w / 2.0 + 6.0)) - w / 2.0);
    let edge = whole(s.off + s.high);
    let up = rect(mid(uw), if top { edge } else { vh - edge - uh }, uw, uh);
    let edge_y = if top { edge } else { vh - edge };
    let deep = s.high;
    let low = rect(mid(lw), whole(if top { s.off } else { vh - s.off - deep }), lw, deep);

    let spread = media::Spread { top, place: (lw, deep), out: (uw, uh), open: pl };

    let q = if t.square() { 3.0_f32.min(uh) } else { t.outer(uh.min(24.0 + 4.0 * pl)) };
    let radii = if top { (0.0, q) } else { (q, 0.0) };
    // a hair of it goes under the bar, unless one sees through them
    let hair = if t.sheer() { 0.0 } else { 1.0 / z };
    let body = if top { rect(up.x, up.y - hair, up.w, up.h + hair) } else { rect(up.x, up.y, up.w, up.h + hair) };
    let all = |e: El| e.at(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    let grown = (h1 / 90.0).min(1.0) * k;
    let drop = liquid::Drop { r: up, q, melt, line: edge_y, top, room: (WAVE, WAVE), wave: !t.square(), deep: 0.0 };
    let melts = melt > 0.0 && uh > 0.0;
    let shade = if melts {
        drop.shade(rect(0.0, 0.0, vw, vh), if t.sheer() { 0.0 } else { 0.45 * grown })
    } else {
        all(draw(move |p, _, _, _| p.outside(up, radii, || p.shadow(up, q, 10.0, 30.0, 0.45 * grown)))).inert(true)
    };
    let shade = shade.opacity(o);
    let mut v = Vec::new();
    if !more {
        let high = inside.as_ref().map_or(0.0, |e| (e.3.1 / 26.0).min(6.0));
        v.extend(liquid::ripples(a, i, up.mid().0, edge_y, top, (up.mid().0 - 30.0, vw - 30.0 - up.mid().0), gone, high));
    }
    if uh > 0.0 {
        if melts {
            v.push(drop.ground(a, i, t.bar, 0.0));
        } else {
            v.push(shell::ground(a, i, body, radii, 0.0, true, true));
            if !t.square() {
                v.push(joint(a, i, up, uh, q, t.bar, top, (WAVE, WAVE)));
            }
        }
        let mut kids = Vec::new();
        kids.extend(media::behind_out(a, ui, spread));
        let mut to = "song";
        if let Some((e, key, go, (w, h))) = inside.filter(|_| h1 > 0.0) {
            let gen = {
                let mut g = a.island.key.borrow_mut();
                if g.0 != key {
                    *g = (key, g.1 + 1);
                }
                g.1
            };
            let fade = Ease::Glide.at(ui.since(hash(&("sngx", gen)), 40.0, 280.0));
            let (size, clear) = liquid::held(melt);
            let e = e.w(w).h(h).opacity(fade * clear).shift(0.0, h / 2.0 * (1.0 - size) * if top { -1.0 } else { 1.0 }, size).inert(!more);
            let left = Some((uw - w) / 2.0);
            kids.push(if top { e.at(Some(0.0), None, None, left) } else { e.at(None, None, Some(0.0), left) });
            to = go;
        }
        let mut e = stack(kids).w(uw).h(uh).clip().radius(radii.0).color(t.fg).key("island");
        e.radius_b = Some(radii.1);
        e.cut = melts.then(|| drop.outline());
        let e = e.click(move |a, _| if !to.is_empty() { enter(a, to) }).right(bar::own_menu).hover(|a, _, on| hold(a, on)).wheel(turn(last.as_ref().is_none_or(of_song)));
        v.push(e.at(Some(up.y), None, None, Some(up.x)));
    }
    let behind = media::behind_song(a, ui, spread);
    let over = media::over(t);
    let e = song(a, if behind.is_some() && !t.light { &over } else { t }, z, deep, ui).w(wide).h(deep).at(Some(0.0), None, None, Some((lw - wide) / 2.0)).opacity(((k - 0.3) / 0.5).clamp(0.0, 1.0));
    let e = stack(behind.into_iter().chain([e]).collect()).w(lw).h(deep).clip().key("song").click(|a, _| enter(a, "song")).right(bar::own_menu).hover(|a, _, on| hold(a, on)).wheel(turn(true));
    v.push(e.at(Some(low.y), None, None, Some(low.x)));
    Some((shade, all(stack(v)).opacity(o).inert(!on), if on && uh > 0.0 { up } else { R::default() }))
}
/// The line of that wave, from the bar up to the island's side (how far from the side, how high), and how far round the
/// corner it meets it
pub fn wave(rise: f32, q: f32, room: f32) -> (Vec<(f32, f32)>, f32) {
    let wide = WAVE.min(rise * 0.95).min(room).max(0.0);
    let (c, high) = (rise - q, (rise * 0.6).min(wide * 0.8));
    // where the wave meets the island: on its side, or on its corner while there is little of it
    let turn = if high <= c { 0.0 } else { ((high - c) / q.max(0.1)).clamp(0.0, 1.0).asin() };
    let (s, k) = turn.sin_cos();
    let at = (if high <= c { 0.0 } else { q * (k - 1.0) }, high);
    let (a, b) = ((wide * 0.42, 0.0), (at.0 + s * high * 0.5, high - k * high * 0.5));
    let pt = |t: f32| {
        let m = 1.0 - t;
        let f = |w: f32, x: f32, y: f32, z: f32| m * m * m * w + 3.0 * m * m * t * x + 3.0 * m * t * t * y + t * t * t * z;
        (f(wide, a.0, b.0, at.0), f(0.0, a.1, b.1, at.1))
    };
    ((0..=24).map(|n| pt(n as f32 / 24.0)).collect(), turn)
}
/// how far to each side of what grows the bar begins to swell
pub const WAVE: f32 = 38.0;
/// The bar swells into what comes out of it, by `rise`, like a wave: flat where it begins, then up into the round corner
/// (`room`: how wide it may be on the left and on the right)
#[allow(clippy::too_many_arguments)]
pub fn joint(a: &App, i: usize, r: R, rise: f32, q: f32, base: C, top: bool, room: (f32, f32)) -> El {
    let (glass, desk) = shell::behind(a, i);
    // a hair of it goes under the bar, unless one sees through them
    let sheer = glass.is_some() || base.a < 1.0;
    draw(move |p, all, _, _| {
        if rise < 1.0 {
            return;
        }
        // measured from the line where the bar ends, towards where it grows; `u`: away from the island's side
        let (y, up) = if top { (r.bottom() - rise, -1.0) } else { (r.y + rise, 1.0) };
        for (side, room) in [(-1.0, room.0), (1.0, room.1)] {
            if WAVE.min(rise * 0.95).min(room) < 1.0 {
                continue;
            }
            let x = if side < 0.0 { r.x } else { r.right() };
            let wave: Vec<(f32, f32)> = wave(rise, q, room).0.into_iter().map(|(u, v)| (all.x + x + side * u, y - up * v)).collect();
            if sheer {
                let mut all = wave;
                all.push((all[24].0, y));
                p.through_shape(glass.as_ref().map(|g| (g, desk)), &all, base);
            } else {
                // and a hair under the island, or what is behind would show between the two
                let mut wave = wave;
                let last = wave[24];
                wave.push((last.0 - side * 2.0 * p.px(), last.1));
                p.curve(&wave, 0.2, base, Some((y + up, base, base)));
            }
        }
    })
    .at(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
    .inert(true)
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
/// the wheel moves what plays, not everything
fn of_song(f: &Face) -> bool {
    match f {
        Face::Note(n) => n.go == "music" || !n.app.is_empty(),
        Face::Big(id) => matches!(*id, "music" | "player"),
        Face::Song => true,
        Face::Small => false,
    }
}
pub fn turn(own: bool) -> impl Fn(&mut App, &Ev) {
    move |a, e| if own { media::wheel(a, e.delta) } else { bar::volume(a, e.win, e.delta, e.rect) }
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
    /// how wide that bar is, without its round ends
    pub flat: f32,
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
    let (z, t) = (a.wins[i].z, &a.theme);
    let now = face(a).filter(|_| !aside(a));
    let is_up = now.is_some();
    let o = seen(a, i, ui);
    let k = if is_up { ui.spring("isl/k", 1.0, 440.0, 0.86) } else { ui.spring("isl/k", 0.0, if spot.bar.is_some() { 560.0 } else { 420.0 }, 1.0) }.max(0.0);
    let (melt, gone) = (liquid::melt(ui, "isl/m", is_up), liquid::gone(ui, "isl/g", is_up));
    if let Some(f) = now {
        *a.island.last.borrow_mut() = Some(f);
    }
    let ripples = spot.bar.filter(|_| !is_up).and_then(|b| {
        let (vw, vh) = (a.wins[i].at[2] as f32 / z, a.wins[i].at[3] as f32 / z);
        let room = (spot.flat / 2.0).min(vw / 2.0);
        liquid::ripples(a, i, vw / 2.0, if a.cfg.top() { b } else { vh - b }, a.cfg.top(), (room, room), gone, 3.5)
    });
    let Some(last) = a.island.last.borrow().clone().filter(|_| is_up || k > 0.0) else { return ripples.map(|e| (e, R::default())) };
    let (e, key, tone, to) = match &last {
        Face::Note(n) => (note(a, t, z, n, ui), n.title.clone(), n.tone, n.go),
        Face::Big(id) => (big(a, t, z, id), id.to_string(), lives(a).iter().find(|l| l.id == *id).map_or(0, |l| l.tone), if *id == "work" { id } else { "calendar" }),
        Face::Small => {
            let v = lives(a).iter().map(|l| row(vec![ring(a, z, l, 19.0), text(&l.words).size(12.5).bold()]).gap(6.0)).collect();
            (row(v).gap(12.0).pads(6.0, 13.0, 6.0, 7.0), "small".into(), 0, "calendar")
        }
        Face::Song => return None,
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
    if k <= 0.0 {
        ui.jump("isl/w", w);
        ui.jump("isl/h", h);
    }
    let (w1, h1) = (ui.spring("isl/w", w, 380.0, 0.88), ui.spring("isl/h", h, 380.0, 0.88));
    let mix = |x: f32, y: f32| x + (y - x) * k;
    let off = mix(ui.to("isl/f", spot.off0, 360.0, Ease::Glide), ui.to("isl/b", spot.off, 360.0, Ease::Glide));
    let (vw, vh) = (a.wins[i].at[2] as f32 / z, a.wins[i].at[3] as f32 / z);
    let (rw, rh) = ((mix(spot.from.0, w1) * z / 2.0).round() * 2.0 / z, whole(mix(spot.from.1, h1)));
    let top = a.cfg.top();
    let r = rect((vw - rw) / 2.0, whole(if top { off } else { vh - off - rh }), rw, rh);
    let q = if t.square() { 3.0 * k } else { t.outer((rh / 2.0).min(24.0)) };
    let words = ((k - 0.35) / 0.5).clamp(0.0, 1.0) * Ease::Glide.at(ui.since(hash(&("isl", gen)), 0.0, 240.0));
    let c = if tone == 0 { t.accent } else { rgb(tone) };
    let base = t.base.a(1.0);
    // the light of what it speaks of, from its symbol
    let light = draw(move |p, r, _, _| p.glow(r, (q, q), (r.x + 24.0, r.mid().1), (r.w * 0.55, r.h * 1.5), c.a(0.2 * k))).at(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert(true);
    // the corners between the bar and what comes out of it are round too
    let rise = if t.square() { 0.0 } else { spot.bar.map_or(0.0, |b| off + rh - b) };
    let side = ((spot.flat - rw) / 2.0).max(0.0);
    let line = spot.bar.map_or(0.0, |b| if top { b } else { vh - b });
    let above = off + rh - spot.bar.unwrap_or(0.0);
    let drop = (melt > 0.0 && spot.bar.is_some() && above > 0.5).then(|| {
        let r = rect(r.x, if top { line } else { line - above }, rw, above);
        liquid::Drop { r, q: q.min(above), melt, line, top, room: (side, side), wave: !t.square(), deep: (rh - above).max(0.0) }
    });
    let joint = match &drop {
        // what is in the bar is the bar's again at once
        Some(d) => liquid::Drop { deep: 0.0, ..*d }.ground(a, i, base, 0.0),
        None => joint(a, i, r, rise, q, base, top, (side, side)),
    };
    // where there is no bar to sink into, it lands
    let (size, _) = liquid::held(melt);
    // it stays where it will be, and is uncovered
    let e = e.w(w).h(tall).at(Some((rh - spot.sunk - tall) / 2.0), None, None, Some((rw - w) / 2.0)).opacity(words).shift(0.0, 0.0, size);
    let mut e = stack(vec![light, e]).w(rw).h(rh).color(t.fg).key("island");
    e = match &drop {
        Some(d) => {
            e.cut = Some(d.outline());
            e
        }
        None => e.clip().radius(q).bg(base).shade(10.0 * k, 30.0 * k, 0.45 * k),
    };
    let e = e.click(move |a, _| enter(a, to)).right(bar::own_menu).hover(|a, _, on| hold(a, on)).wheel(turn(of_song(&last)));
    let e = e.at(Some(r.y), None, None, Some(r.x)).inert(!is_up);
    let e = stack(vec![joint, e]).at(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).opacity(if (is_up || drop.is_some()) && spot.same { 1.0 } else { o });
    let e = match ripples {
        Some(r) => stack(vec![r, e]).at(Some(0.0), Some(0.0), Some(0.0), Some(0.0)),
        None => e,
    };
    Some((e, if is_up { r } else { R::default() }))
}
