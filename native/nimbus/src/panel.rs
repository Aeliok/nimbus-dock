//! The panel: when it opens and closes, its sections, the keyboard
use crate::app::App;
use crate::sys::log;
use crate::theme::Corners;
use crate::ui::*;
use crate::*;
use serde_json::json;
use std::collections::HashMap;

#[derive(Default)]
pub struct Panel {
    /// the window it is open in
    pub open: Option<usize>,
    pub tab: String,
    pub by_hover: bool,
    /// opened on purpose it stays until one clicks elsewhere or presses Esc; just by hovering, it goes when the mouse leaves
    pub sticky: bool,
    pub mode_at: f64,
    pub opened_at: f64,
    /// a program's own menu is open: no closing behind it
    pub tray_hold: bool,
    pub dialog: bool,
    /// from the wide bar: 0 on the left, 1 on the right
    pub side: f32,
    /// something is being dragged
    pub typing: bool,
    entered: bool,
    close_t: u64,
    pub gen: u32,
    picked: f64,
    pub focus: Option<&'static str>,
    pub fields: HashMap<&'static str, Field>,
    /// a page inside the section (Wi-Fi networks, sound)
    pub view: &'static str,
    polled: HashMap<&'static str, f64>,
    high: Option<u16>,
}
const LEFT: [(&str, &str, &str); 7] = [
    ("start", "win", "Start"),
    ("home", "home", "Home"),
    ("controls", "sliders", "Controls"),
    ("monitor", "activity", "System"),
    ("calendar", "calendar", "Calendar"),
    ("weather", "cloud", "Weather"),
    ("walls", "image", "Wallpaper"),
];
const RIGHT: [(&str, &str, &str); 4] = [("clipboard", "clip", "Clipboard"), ("notifs", "bell", "Notifications"), ("power", "power", "Power"), ("settings", "settings", "Settings")];

pub fn start(a: &mut App) {
    a.panel.tab = "home".into();
    a.work.every(500.0, |a| {
        if a.panel.open.is_some() {
            fill(a, false);
        }
    });
}

// ---------------------------------------------------------------- opening and closing
pub fn open(a: &mut App, win: usize, tab: &str) {
    go(a, win, tab, false)
}
pub fn open_hover(a: &mut App, win: usize) {
    go(a, win, "home", true)
}
pub fn toggle(a: &mut App, win: usize, tab: &str) {
    if a.panel.open.is_some() && a.panel.tab == tab { close(a, "key") } else { open(a, win, tab) }
}
fn go(a: &mut App, win: usize, tab: &str, hover: bool) {
    log(&format!("panel: {tab}{}", if hover { " (hover)" } else { "" }));
    pop::hide(a);
    if a.panel.open.is_some_and(|w| w != win) {
        close(a, "other screen");
    }
    let now = a.now();
    let fresh = a.panel.open.is_none();
    if fresh || !hover {
        a.panel.sticky = !hover;
    }
    if fresh {
        let mut t = a.panel.close_t;
        a.work.cancel(&mut t);
        a.panel = Panel { open: Some(win), by_hover: hover, sticky: !hover, mode_at: now, opened_at: now, tab: std::mem::take(&mut a.panel.tab), fields: std::mem::take(&mut a.panel.fields), gen: a.panel.gen, ..Default::default() };
        let h = a.wins[win].inp.0 as isize as i64;
        // the window that takes the keys is there once the first frame has been drawn
        a.after(30.0, move |a| {
            if a.panel.open == Some(win) {
                a.tell("focus", json!({ "hwnd": h }));
            }
        });
        dock::update(a, win);
        island::look(a);
        media::tick(a);
    }
    a.panel.side = match tab {
        "start" if !a.cfg.start_center => 0.0,
        "controls" | "notifs" | "power" | "settings" | "clipboard" => 1.0,
        _ => 0.5,
    };
    select(a, tab);
}
pub fn close(a: &mut App, why: &str) {
    let Some(win) = a.panel.open else { return };
    log(&format!("panel closed: {why}"));
    focus(a, None);
    pop::hide(a);
    let mut t = a.panel.close_t;
    a.work.cancel(&mut t);
    a.panel = Panel { mode_at: a.now(), tab: std::mem::take(&mut a.panel.tab), fields: std::mem::take(&mut a.panel.fields), gen: a.panel.gen, view: a.panel.view, side: a.panel.side, ..Default::default() };
    if why != "focus lost" {
        a.tell("refocus", json!({}));
    }
    let rests = shell::over_pill(a, win);
    if let Some(b) = a.bar_mut(win) {
        b.rests = rests;
    }
    a.after(700.0, |a| {
        if a.panel.open.is_none() {
            start::reset(a); // ready for the next opening, once the closing animation is over
            a.panel.view = "";
        }
    });
    let gen = a.panel.gen;
    a.after(20000.0, move |a| {
        if a.panel.open.is_none() && a.panel.gen == gen {
            a.walls.rest();
            a.g.rest();
        }
    });
    dock::update(a, win);
    island::look(a);
    dock::min_rects(a);
}
/// a section of the open panel
pub fn select(a: &mut App, tab: &str) {
    focus(a, None);
    let now = a.now();
    let p = &mut a.panel;
    p.tab = tab.into();
    p.view = "";
    p.gen += 1;
    p.picked = now;
    p.polled.clear();
    fill(a, true);
    a.dirty();
}
pub fn page(a: &mut App, view: &'static str) {
    a.panel.view = view;
    a.panel.gen += 1;
    a.dirty();
}
/// the mouse is on it, or somewhere else: opened by hovering, it closes a moment after being left
pub fn follow(a: &mut App, over: bool, now: f64) {
    let p = &mut a.panel;
    let mut t = p.close_t;
    if over {
        p.entered = true;
        p.tray_hold = false;
    }
    if over || p.sticky || p.focus.is_some() || p.typing || p.dialog || p.tray_hold {
        p.close_t = 0;
        return a.work.cancel(&mut t);
    }
    if t == 0 && (p.entered || now - p.opened_at > 900.0) {
        a.panel.close_t = a.after(700.0, |a| {
            a.panel.close_t = 0;
            close(a, "mouse left");
        });
    }
}
/// what the section shows is asked for: at once when it opens, then every so often
fn fill(a: &mut App, first: bool) {
    let now = a.now();
    let due = |a: &mut App, k: &'static str, ms: f64| {
        let ok = a.panel.polled.get(k).is_none_or(|t| now - t >= ms - 50.0);
        if ok {
            a.panel.polled.insert(k, now);
        }
        ok
    };
    let tab = a.panel.tab.clone();
    let is = |v: &[&str]| v.contains(&tab.as_str());
    if is(&["home", "monitor", "controls"]) && due(a, "stats", 1500.0) {
        sysctl::stats(a);
    }
    if is(&["home", "controls"]) && due(a, "controls", 4000.0) {
        sysctl::poll(a);
    }
    if is(&["controls"]) && due(a, "mixer", 2000.0) {
        sysctl::sessions(a);
    }
    if is(&["home", "weather"]) && due(a, "weather", 60000.0) {
        weather::load(a, false);
    }
    if is(&["home", "music"]) {
        a.dirty(); // the time of the song
    }
    if tab == "walls" {
        walls::beat(a);
    }
    if !first {
        return;
    }
    match tab.as_str() {
        "start" => start::shown(a),
        "music" => media::load_lyrics(a),
        "walls" => walls::load(a),
        "notifs" => {
            notes::seen(a);
            sysctl::ask_flip(a, "dnd");
        }
        "settings" => settings::shown(a),
        _ => {}
    }
}

// ---------------------------------------------------------------- the keyboard
pub fn focus(a: &mut App, id: Option<&'static str>) {
    let old = a.panel.focus;
    if old == id {
        return;
    }
    a.panel.focus = id;
    if let Some(o) = old {
        settings::commit(a, o);
    }
    let now = a.now();
    if let Some(id) = id {
        a.panel.fields.entry(id).or_default().blink = now;
    }
    a.dirty();
}
pub fn text(a: &App, id: &str) -> String {
    a.panel.fields.get(id).map_or(String::new(), |f| f.text.clone())
}
pub fn set_text(a: &mut App, id: &'static str, s: &str) {
    a.panel.fields.entry(id).or_default().set(s);
}
fn changed(a: &mut App, id: &str) {
    match id {
        "start" => start::typed(a),
        "wsearch" => a.wins.iter().for_each(|w| w.ui.scroll_set("walls", 0.0, true)),
        "esearch" => a.wins.iter().for_each(|w| w.ui.scroll_set("clist", 0.0, true)),
        _ => {}
    }
}
pub fn key(a: &mut App, i: usize, vk: u16, again: bool) {
    if a.panel.open != Some(i) {
        return;
    }
    use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
    let held = |k: i32| !a.bench && unsafe { GetKeyState(k) } < 0;
    let (ctrl, shift) = (held(0x11), held(0x10));
    if vk == 0x1B {
        return close(a, "Esc");
    }
    let Some(id) = a.panel.focus else { return };
    if id == "start" && start::key(a, i, vk, again) {
        return;
    }
    let now = a.now();
    let f = a.panel.fields.entry(id).or_default();
    f.blink = now;
    let edited = match vk {
        0x43 | 0x58 if ctrl => {
            let s = f.selected();
            if vk == 0x58 {
                f.insert("");
            }
            if !s.is_empty() {
                clips::put_text(a, &s);
            }
            vk == 0x58
        }
        0x56 if ctrl => {
            let s = clips::get_text(a).unwrap_or_default().replace(['\r', '\n', '\t'], " ");
            a.panel.fields.get_mut(id).unwrap().insert(&s);
            true
        }
        0x0D => {
            if !again {
                if id == "rtext" { calendar::add(a) } else { focus(a, None) }
            }
            false
        }
        _ => f.key(vk, ctrl, shift).1,
    };
    if edited {
        changed(a, id);
    }
}
pub fn typed(a: &mut App, c: u16) {
    if a.panel.open.is_none() || c < 32 || c == 127 {
        return;
    }
    if a.panel.focus.is_none() && a.panel.tab == "start" {
        focus(a, Some("start"));
    }
    let Some(id) = a.panel.focus else { return };
    // characters outside the basic plane come in two halves
    let s = if (0xD800..0xDC00).contains(&c) {
        a.panel.high = Some(c);
        return;
    } else if let Some(h) = a.panel.high.take() {
        String::from_utf16_lossy(&[h, c])
    } else {
        String::from_utf16_lossy(&[c])
    };
    let now = a.now();
    let f = a.panel.fields.entry(id).or_default();
    f.insert(&s);
    f.blink = now;
    changed(a, id);
}

// ---------------------------------------------------------------- how it looks
pub fn face(a: &App, i: usize, ui: &Ui, vw: f32, live: bool) -> El {
    let t = &a.ptheme;
    // the plain look: only the symbols, their names under the pointer
    let plain = t.corners == Corners::Default;
    let cur = if a.panel.tab == "music" { "home" } else { a.panel.tab.as_str() }; // the big player is part of Home
    let tab = |(id, icon, title): (&'static str, &str, &'static str)| {
        let on = id == cur;
        let mut v = vec![ico(icon, if plain { 21.0 } else { 24.0 }).color(if on { t.tab_ico_on } else { t.tab_ico })];
        if !plain {
            v.push(crate::ui::text(title).size(10.5).lh(1.2));
        }
        if id == "notifs" && a.notes.badge {
            v.push(el(Dir::Stack).sq(6.0).radius(3.0).bg(t.red).at(Some(if plain { 6.0 } else { 4.0 }), None, None, Some(if plain { 26.0 } else { 33.0 })));
        }
        let e = col(v).center().gap(4.0).h(if plain { 36.0 } else { 50.0 }).min_w(if plain { 44.0 } else { 56.0 }).pad(0.0, 6.0).radius(t.radius(if t.glass { 18.0 } else { 13.0 })).press(0.95).lit(kit::glow(t)).key(format!("tab:{id}"));
        let e = if on { e.bg(t.tab_on).color(t.fg) } else { e.color(t.dim).hcolor(t.fg).hbg(t.card) };
        let e = if plain { e.hover(move |a, e, on| pop::name(a, e.win, title, e.rect, on)) } else { e };
        e.click(move |a, e| {
            // the open section's button closes the panel (not the second half of a double click)
            if a.panel.tab != id {
                select(a, id)
            } else if a.now() - a.panel.picked > 450.0 {
                close(a, "tab");
            }
            let _ = e;
        })
    };
    let now = sys::When::now();
    let date = format!("{}, {} {}", now.day_name(), now.month_name(), now.d);
    let line = || vec![crate::ui::text(&date).size(13.0).color(t.dim), crate::ui::text(now.hm()).size(13.5).bold()];
    let mut clock = if plain { row(line()).gap(9.0).center() } else { col(vec![
        crate::ui::text(now.hm()).size(14.0).bold().lh(1.25).mid(),
        crate::ui::text(&date).size(10.5).lh(1.25).color(t.dim).mid(),
    ]) }
    .grow(1.0);
    clock.justify = Ju::Center;
    let head = row(vec![row(LEFT.map(tab).into()).gap(2.0), clock, row(RIGHT.map(tab).into()).gap(2.0)]).mar(0.0, 0.0, 8.0, 0.0);
    let gen = a.panel.gen;
    let mut body = match a.panel.tab.as_str() {
        "home" => home::view(a, i, ui),
        "music" => row(media::view(a, i, ui)).align(Al::Stretch).gap(10.0),
        "controls" => controls::view(a, i, ui),
        "monitor" => monitor::view(a, ui),
        "calendar" => calendar::view(a, ui),
        "weather" => weather::view(a),
        "walls" => walls::view(a, i, ui, vw),
        "clipboard" => clips::view(a, i, ui),
        "notifs" => notes::view(a, i),
        "power" => power::view(a),
        "settings" => settings::view(a),
        _ => start::view(a, i, ui, vw),
    };
    // the pieces come in one after the other
    let n = body.kids.len();
    let kids = std::mem::take(&mut body.kids);
    body.kids = kids.into_iter().enumerate().map(|(j, k)| if k.enter.is_none() { k.enter(gen, (j.min(n) as f32) * 30.0) } else { k }).collect();
    let mut all = vec![head, body.min_h(212.0).key("body")];
    if a.cfg.notch() {
        all.push(bar::strip(a, i, ui, live));
    }
    col(all).w((vw * 0.96).min(900.0)).pads(8.0, 12.0, 12.0, 12.0).key("panel").hover(|_, _, _| {})
}
/// the width inside
pub fn inner(vw: f32) -> f32 {
    (vw * 0.96).min(900.0) - 24.0
}
