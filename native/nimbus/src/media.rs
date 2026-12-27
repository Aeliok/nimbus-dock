//! What is playing: the player, the lyrics, the dancing bars of the notch
use crate::app::App;
use crate::color::*;
use crate::gfx::*;
use crate::kit::*;
use crate::sys::stem;
use crate::theme::{Controls, Theme};
use crate::ui::*;
use crate::*;
use serde_json::{json, Value};
use std::rc::Rc;

#[derive(Clone, Default, Debug)]
pub struct Media {
    pub key: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub app: String,
    pub pos: f64,
    pub dur: f64,
    pub playing: bool,
    pub shuffle: bool,
    pub repeat: bool,
}
impl Media {
    pub fn track(&self) -> String {
        format!("{}|{}", self.title, self.artist)
    }
}
pub struct State {
    pub now: Option<Media>,
    at: f64,
    real: Option<(Media, f64)>,
    back: u64,
    thumb: String,
    /// the one that is shown
    pub art: Option<Img>,
    /// the one the player gives, and the large one found on the web
    given: Option<(Img, C)>,
    large: Option<(Img, C)>,
    asked: String,
    /// the last ones asked for; without a picture: there is none
    known: Vec<(String, Option<(Img, C)>)>,
    pub art_c: C,
    lyrics: Vec<(f64, String)>,
    lyrics_key: String,
    last: Option<String>,
    pub meter: bool,
    pub lv: [f32; 4],
    /// where the song is being moved to
    seek: Option<f32>,
    checked: f64,
}
const PLAIN: C = rgba(60, 60, 70, 1.0);
impl Default for State {
    fn default() -> Self {
        State { now: None, at: 0.0, real: None, back: 0, thumb: String::new(), art: None, given: None, large: None, asked: String::new(), known: Vec::new(), art_c: PLAIN, lyrics: Vec::new(), lyrics_key: String::new(), last: None, meter: false, lv: [0.0; 4], seek: None, checked: 0.0 }
    }
}

pub fn start(_: &mut App) {}
pub fn changed(a: &mut App, d: Value) {
    let s = |k: &str| d[k].as_str().unwrap_or("").to_string();
    let now = a.now();
    let mut back = a.media.back;
    a.work.cancel(&mut back);
    a.media.back = 0;
    if !d.is_object() {
        let (meter, known) = (a.media.meter, std::mem::take(&mut a.media.known));
        a.media = State { last: Some(String::new()), meter, known, ..Default::default() };
        if a.pop.key == "music" {
            pop::hide(a);
        }
        return check_meter(a);
    }
    let m = Media {
        key: s("key"),
        title: s("title"),
        artist: s("artist"),
        album: s("album"),
        app: s("app"),
        pos: d["position"].as_f64().unwrap_or(0.0),
        dur: d["duration"].as_f64().unwrap_or(0.0),
        playing: d["playing"] == true,
        shuffle: d["shuffle"] == true,
        repeat: d["repeat"].as_str().is_some_and(|r| r != "None"),
    };
    let same = a.media.now.as_ref().is_some_and(|o| o.key == m.key);
    // the cover comes only when it changes
    let thumb = match d.get("thumb") {
        Some(v) => v.as_str().unwrap_or("").to_string(),
        None if same => a.media.thumb.clone(),
        None => String::new(),
    };
    let new = a.media.last.as_ref().is_some_and(|l| *l != m.track());
    a.media.last = Some(m.track());
    a.media.real = Some((m.clone(), now));
    a.media.now = Some(m.clone());
    a.media.at = now;
    find_cover(a, &m);
    if thumb != a.media.thumb {
        a.media.thumb = thumb.clone();
        if thumb.is_empty() {
            a.media.given = None;
            dress(a);
        } else {
            let t2 = thumb.clone();
            a.job(
                move || {
                    let p = images::cover_art(images::from_url(&t2)?);
                    let c = images::main_colour(&p);
                    Some((p, c))
                },
                move |a, r| {
                    if a.media.thumb != thumb {
                        return; // another track meanwhile
                    }
                    a.media.given = r.map(|(p, c)| (Rc::new(p), c));
                    dress(a);
                },
            );
        }
    }
    island::track(a, new);
    if m.key != a.media.lyrics_key {
        a.media.lyrics_key = m.key.clone();
        a.media.lyrics.clear();
        if a.panel.open.is_some() && a.panel.tab == "music" {
            load_lyrics(a);
        } else {
            a.media.lyrics_key.push('?'); // asked for when the big player is opened
        }
    }
    check_meter(a);
}
/// the large cover when there is one, else the one from the player
fn dress(a: &mut App) {
    let m = &mut a.media;
    (m.art, m.art_c) = m.large.clone().or(m.given.clone()).map_or((None, PLAIN), |(p, c)| (Some(p), c));
    island::track(a, false);
    a.dirty();
}
/// the same cover, large (covers.rs)
fn find_cover(a: &mut App, m: &Media) {
    let on = a.cfg.big_covers;
    if !on || a.media.asked != m.key {
        a.media.asked.clear();
        if a.media.large.take().is_some() {
            dress(a);
        }
    }
    // songs only: nothing live, no long videos
    if !on || a.media.asked == m.key || m.title.is_empty() || m.artist.is_empty() || !(40.0..=900.0).contains(&m.dur) {
        return;
    }
    a.media.asked = m.key.clone();
    if let Some((_, p)) = a.media.known.iter().find(|x| x.0 == m.key) {
        a.media.large = p.clone();
        return dress(a);
    }
    // title and artist may come one after the other
    let m = m.clone();
    a.after(700.0, move |a| {
        if a.media.asked != m.key {
            return;
        }
        let k = m.key.clone();
        a.job(
            move || {
                let b = covers::find(&m.title, &m.artist, m.dur)?;
                Ok::<_, String>(b.and_then(|b| images::read(&b, 0, 0)).map(|p| {
                    let c = images::main_colour(&p);
                    (p, c)
                }))
            },
            move |a, r| {
                let p = match r {
                    Ok(p) => p.map(|(p, c)| (Rc::new(p), c)),
                    Err(e) => return sys::log(&format!("cover: {e}")),
                };
                a.media.known.push((k.clone(), p.clone()));
                if a.media.known.len() > 12 {
                    a.media.known.remove(0);
                }
                if a.media.asked == k && p.is_some() {
                    a.media.large = p;
                    dress(a);
                }
            },
        );
    });
}
/// words and times, from lrclib.net
pub fn load_lyrics(a: &mut App) {
    let Some(m) = a.media.now.clone().filter(|m| !m.title.is_empty()) else { return };
    if a.media.lyrics_key == m.key && !a.media.lyrics.is_empty() {
        return;
    }
    a.media.lyrics_key = m.key.clone();
    let k = m.key.clone();
    a.job(move || online::lyrics(&m.title, &m.artist, &m.album, m.dur), move |a, l| {
        if a.media.lyrics_key == k {
            a.media.lyrics = l;
            a.dirty();
        }
    });
}
/// "[01:23.45] words" on each line; plain words have no time
pub fn parse_lyrics(synced: Option<&str>, plain: Option<&str>) -> Vec<(f64, String)> {
    if let Some(s) = synced {
        return s
            .lines()
            .filter_map(|l| {
                let (t, w) = l.trim().strip_prefix('[')?.split_once(']')?;
                let (m, s) = t.split_once(':')?;
                let w = w.trim();
                (!w.is_empty()).then_some((m.parse::<f64>().ok()? * 60.0 + s.parse::<f64>().ok()?, w.to_string()))
            })
            .collect();
    }
    plain.unwrap_or("").lines().filter(|l| !l.trim().is_empty()).map(|l| (-1.0, l.to_string())).collect()
}
/// the line being sung and the next three
fn lines(l: &[(f64, String)], pos: f64) -> Vec<String> {
    let from = if l[0].0 < 0.0 { 0 } else { l.iter().position(|x| x.0 > pos + 0.25).unwrap_or(l.len()) as i64 - 1 };
    let mut v = Vec::new();
    if from < 0 {
        v.push("♪".to_string());
    }
    v.extend(l.iter().skip(from.max(0) as usize).take(4 - v.len()).map(|x| x.1.clone()));
    v
}

pub fn pos(a: &App) -> f64 {
    let Some(m) = &a.media.now else { return 0.0 };
    let p = m.pos + if m.playing { (a.now() - a.media.at) / 1000.0 } else { 0.0 };
    if m.dur > 0.0 { p.min(m.dur) } else { p }
}
/// play, shuffle and repeat change under the finger; the player confirms a moment later (or it goes back)
pub fn press(a: &mut App, action: &str) {
    a.tell("media", json!({ "action": action }));
    let (p, now) = (pos(a), a.now());
    let Some(m) = &mut a.media.now else { return };
    match action {
        "toggle" => m.playing = !m.playing,
        "shuffle" => m.shuffle = !m.shuffle,
        "repeat" => m.repeat = !m.repeat,
        _ => return,
    }
    m.pos = p;
    a.media.at = now;
    let mut t = a.media.back;
    a.work.cancel(&mut t);
    a.media.back = a.after(2500.0, |a| {
        a.media.back = 0;
        if let Some((m, at)) = a.media.real.clone() {
            (a.media.now, a.media.at) = (Some(m), at);
        }
        a.dirty();
    });
    a.dirty();
}
/// brings up the app that is playing: the window showing the track (the browser tab with the video), else a window of the
/// player, else the player is opened
pub fn source(a: &mut App) {
    let Some(m) = a.media.now.clone() else { return };
    let (app, title) = (stem(&m.app), m.title.to_lowercase());
    let w = a.d.windows.iter().find(|w| !title.is_empty() && w.title.to_lowercase().contains(&title)).or_else(|| {
        a.d.windows.iter().find(|w| {
            let e = stem(&w.exe);
            !e.is_empty() && !app.is_empty() && (app.contains(&e) || e.contains(&app))
        })
    });
    match w.map(|w| w.hwnd) {
        Some(h) => a.tell("winact", json!({ "hwnd": h, "toggle": false })),
        None if m.app.contains('!') => start::launch(a, &m.app),
        None => return,
    }
    panel::close(a, "player");
    pop::hide(a);
}

// ---------------------------------------------------------------- the bars of the notch
pub fn tick(a: &mut App) {
    let now = a.now();
    if now - a.media.checked > 1000.0 {
        a.media.checked = now;
        check_meter(a);
    }
}
fn check_meter(a: &mut App) {
    let on = a.media.now.as_ref().is_some_and(|m| m.playing) && a.cfg.notch() && a.panel.open.is_none() && a.bar(a.main_win()).is_some_and(|b| !b.hidden);
    if on != a.media.meter {
        a.media.meter = on;
        a.media.lv = [0.0; 4];
        a.tell("meter", json!({ "on": on }));
    }
}
pub fn peak(a: &mut App, p: f32) {
    if !a.media.meter {
        return;
    }
    let t = (a.now() / 1000.0) as f32;
    for (i, lv) in a.media.lv.iter_mut().enumerate() {
        let n = i as f32;
        let to = (p * 1.6 * (0.55 + 0.45 * (t * (2.1 + n * 1.3) + n).sin().abs())).min(1.0);
        *lv = if to > *lv { to } else { *lv * 0.78 + to * 0.22 }; // fast attack, slow release
    }
    let w = a.main_win();
    a.dirty_win(w);
}

// ---------------------------------------------------------------- the player
pub fn time(s: f64) -> String {
    let s = s.max(0.0) as i64;
    format!("{}:{:02}", s / 60, s % 60)
}
fn cover(a: &App, t: &Theme, z: f32, size: f32, r: f32, icon: f32) -> El {
    let s = bar::px(z, size);
    match a.media.art.as_ref().filter(|_| a.media.now.is_some()) {
        Some(p) => pic(p, s, s).cover().radius(t.radius(r)).shade(6.0, 18.0, 0.3),
        None => {
            let (c, q, plate) = (t.accent, t.radius(r), !t.bare());
            stack(vec![draw(move |p, r, _, _| {
                if plate {
                    p.gradient(r, (q, q), c.a(0.28), c.a(0.1), false);
                }
            }), row(vec![ico("music", icon)]).center().color(t.accent)])
            .sq(s)
            .radius(q)
            .when(t.ctl == Controls::Outline, |e| e.ring(1.2, t.ring.unwrap_or(NONE)))
        }
    }
}
/// a faint light in the theme's colour, whatever is playing
fn ground(t: &Theme) -> El {
    let (c, q) = (t.accent.a(if t.bare() { 0.08 } else { 0.2 }), t.radius(20.0));
    draw(move |p, r, _, _| p.glow(r, (q, q), (r.x, r.y), (r.w * 1.3 * 0.72, r.h * 1.5 * 0.72), c)).at(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert(true)
}
fn seek(a: &App, t: &Theme) -> El {
    let (p, dur) = (pos(a), a.media.now.as_ref().map_or(0.0, |m| m.dur));
    let tm = |s: String| text(s).size(11.0).color(t.dim).w(34.0);
    row(vec![tm(time(p)).end(), track(a, t, "seek", true), tm(format!("-{}", time(dur - p)))]).gap(10.0)
}
fn track(a: &App, t: &Theme, key: &str, run: bool) -> El {
    let (m, p) = (a.media.now.as_ref(), pos(a));
    let dur = m.map_or(0.0, |m| m.dur);
    let v = a.media.seek.unwrap_or(if dur > 0.0 { (p / dur) as f32 } else { 0.0 });
    let live = m.is_some_and(|m| m.playing) && dur > 0.0;
    slider_at(&Theme { fill: tone(t), ..t.clone() }, key, v, true, Some(live), run, |a, v, ph| {
        if ph != Phase::Up {
            a.media.seek = Some(v);
            return;
        }
        let now = a.now();
        let to = a.media.seek.take().unwrap_or(v) as f64;
        if let Some(m) = a.media.now.as_mut().filter(|m| m.dur > 0.0) {
            m.pos = to * m.dur;
            let v = m.pos;
            a.media.at = now;
            a.tell("media", json!({ "action": "seek", "value": v }));
        }
    })
}
/// the colour of the theme, light enough to be read on a dark ground (dark enough on a light one)
fn tone(t: &Theme) -> C {
    let (l, c, h) = t.seed.lch();
    if t.light { oklch(l.min(0.56), c, h) } else { oklch(l.clamp(0.82, 0.92), c.min(0.16), h) }
}
/// the theme over a cover: on a darkened picture, whatever the picture is, words are white and the rest takes its colour
fn over(t: &Theme) -> Theme {
    let (w, t) = (white(1.0), Theme { light: false, ..t.clone() });
    let c = tone(&t);
    let on = if t.bare() { w } else { rgb(0x101114) };
    Theme { fg: w, dim: white(0.8), faint: white(0.55), card: white(0.12), card_hi: white(0.2), track: white(0.28), fill: c, accent: c, play: c, play_fg: on, ..t }
}
/// the cover all over a box, darker where things are written: towards the right in the bar (`k` 0), towards the bottom in
/// the player (`k` 1)
fn spread(art: &Img, q: f32, k: f32) -> El {
    let art = art.clone();
    draw(move |p, r, _, _| {
        p.image(&art, r, true, q);
        if k < 1.0 {
            p.gradient(r, (q, q), black(0.36 * (1.0 - k)), black(0.62 * (1.0 - k)), true);
        }
        if k > 0.0 {
            let h = r.h * 0.5;
            p.gradient(rect(r.x, r.y, r.w, h), (q, 0.0), black(0.04 * k), black(0.74 * k), false);
            p.gradient(rect(r.x, r.y + h, r.w, r.h - h), (0.0, q), black(0.74 * k), black(0.84 * k), false);
        }
    })
    .at(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
    .inert(true)
}
/// what is behind the small player, while it opens out of the bar too
pub fn behind(a: &App, k: f32, q: f32) -> El {
    a.media.art.as_ref().map_or_else(|| ground(&a.ptheme), |p| spread(p, q, k))
}
/// the song in the bar: how far it is, over its cover. It opens the small player
pub fn song(a: &App, i: usize, ui: &Ui, high: f32, room: f32) -> Option<El> {
    let k = ui.to("song", a.media.now.is_some() as u8 as f32, 380.0, Ease::Glide);
    let (w, h) = (room.clamp(130.0, 240.0), high - 5.0);
    (k > 0.0).then(|| part(a, i, ui, (w, h), k).mar(0.0, 5.0, 0.0, 0.0))
}
/// as much of it as there is room for, while the bar opens for it
pub fn part(a: &App, i: usize, ui: &Ui, (w, h): (f32, f32), k: f32) -> El {
    let m = a.media.now.as_ref();
    let t = &if a.media.art.is_some() { over(&a.theme) } else { a.theme.clone() };
    let q = t.radius(h / 2.0);
    let mut v = Vec::new();
    match &a.media.art {
        Some(p) => v.push(spread(p, q, 0.0)),
        None => v.push(ico("music", 15.0)),
    }
    if let Some(m) = m {
        if m.dur > 0.0 {
            let runs = a.bar(i).is_some_and(|b| !b.hidden);
            v.push(track(a, t, "bseek", runs).inert(true)); // only shown here: a click anywhere opens the player
            v.push(text(format!("-{}", time(m.dur - pos(a)))).size(11.0).color(t.dim).end().min_w(30.0));
        } else {
            v.push(text(&m.title).size(12.0).grow(1.0).shrink()); // a live one has no end to show
        }
    }
    let says = m.map_or(String::new(), |m| if m.artist.is_empty() { m.title.clone() } else { format!("{} · {}", m.title, m.artist) });
    let open = a.pop.key == "music" && a.pop.dock == i;
    let lit = ui.to("songlit", (open || ui.hovered(hash("song") << 3)) as u8 as f32, 180.0, Ease::Glide);
    let (hi, rim) = (white(0.1 * lit), white(0.14 + 0.2 * lit));
    let e = row(v).gap(9.0).pads(0.0, 12.0, 0.0, 12.0).w(w).h(h).radius(q).bg(t.card).color(t.fg);
    let mut e = e.key("song").click(|a, e| pop::music(a, e.win, e.rect)).hover(move |a, e, on| pop::name(a, e.win, says.clone(), e.rect, on));
    e.kids.push(draw(move |p, r, _, _| {
        p.fill(r, q, hi);
        p.stroke(r, (q, q), 1.0, rim);
    }).at(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert(true));
    stack(vec![e]).w(w * k).h(h).clip().radius(q).opacity(k)
}
/// the small player that opens from it, over the cover
pub fn mini(a: &App) -> El {
    let art = a.media.art.as_ref().filter(|_| a.media.now.is_some());
    let t = &if art.is_some() { over(&a.ptheme) } else { a.ptheme.clone() };
    let app = a.media.now.as_ref().map(|m| notes::pretty(&m.app)).unwrap_or_default();
    let on_art = |e: El| if art.is_some() { e.bg(black(0.42)).hbg(black(0.62)) } else { e };
    let from = on_art(chip(t, &app, Tone::Plain).key("msource")).click(|a, _| source(a));
    let big = named(on_art(ibtn(t, "expand", 17.0).key("mbig")), "Big player and lyrics").click(|a, _| {
        let i = a.pop.dock;
        panel::open(a, i, "music")
    });
    let mut top = row(vec![from, big]).h(if art.is_some() { 122.0 } else { 34.0 }).key("mart").click(|a, _| source(a));
    (top.justify, top.align) = (Ju::Between, Al::Start);
    let vol = level(t, "mvol", if a.sys.mute { "mute" } else { "vol" }, a.sys.vol, sysctl::set_volume);
    col(vec![top, col(names(a, t, 18.0)).gap(2.0), seek(a, t), keys(a, t), vol]).gap(14.0).pad(16.0, 16.0).w(360.0).color(t.fg)
}
fn keys(a: &App, t: &Theme) -> El {
    let m = a.media.now.as_ref();
    let small = |icon: &str, act: &'static str, on: bool| {
        let e = row(vec![ico(icon, 17.0)]).center().sq(34.0).radius(t.radius(17.0)).hbg(t.card_hi).press(0.92);
        let e = if on { e.color(t.accent).when(!t.bare(), |e| e.bg(t.accent.a(0.18))) } else { e.color(t.dim) };
        e.click(move |a, _| press(a, act))
    };
    let side = |icon: &str, act: &'static str| {
        let e = row(vec![ico(icon, 19.0)]).center().w(46.0).h(34.0).radius(t.radius(17.0)).press(0.92).key(format!("m:{act}"));
        let e = if t.bare() { e.hbg(t.card_hi) } else { e.bg(t.card_hi).hbg(t.fg.a(0.2)) };
        e.when(t.ctl == Controls::Outline, |e| e.ring(1.2, t.ring.unwrap_or(NONE))).click(move |a, _| press(a, act))
    };
    let live = m.is_some_and(|m| m.playing);
    let q = t.radius(if live { 15.0 } else { 23.0 });
    let (bg, hi, sq, ring) = (t.play, t.card_hi, t.square(), t.ring_on.filter(|_| t.ctl == Controls::Outline));
    let bare = t.bare();
    let fg = t.play_fg;
    let play = stack(vec![
        // round when still, squares up while the music goes
        draw(move |p, r, _, ui| {
            let v = if sq { q } else { ui.to("playr", q, 300.0, Ease::Glide) };
            let h = ui.to("playh", ui.hovered(hash("m:toggle") << 3) as u8 as f32, 150.0, Ease::Linear);
            p.fill(r, v, if bare { hi.fade(h) } else { bg.mix(fg.a(1.0), 0.12 * h) });
            if let Some(c) = ring {
                p.stroke(r, (v, v), 1.6, c);
            }
        }),
        row(vec![ico(if live { "pause" } else { "play" }, if t.ctl == Controls::Glyph { 29.0 } else { 21.0 })]).center().color(t.play_fg),
    ])
    .w(58.0)
    .h(46.0)
    .press(0.92)
    .key("m:toggle")
    .click(|a, _| press(a, "toggle"));
    let mut r = row(vec![small("shuffle", "shuffle", m.is_some_and(|m| m.shuffle)), side("prev", "prev"), play, side("next", "next"), small("repeat", "repeat", m.is_some_and(|m| m.repeat))]).gap(12.0);
    r.justify = Ju::Center;
    r
}
fn names(a: &App, t: &Theme, size: f32) -> Vec<El> {
    let m = a.media.now.as_ref();
    let by = m.map_or("Play music in any app", |m| if m.artist.is_empty() { &m.album } else { &m.artist });
    vec![text(m.map_or("Nothing playing", |m| &m.title)).size(size).bold().lh(1.25).spacing(-0.1), text(by).size(12.5).color(t.dim)]
}
/// in the middle of Home
pub fn small(a: &App, i: usize) -> El {
    let (t, z) = (&a.ptheme, a.wins[i].z);
    let mut w = names(a, t, 16.0);
    if let Some(m) = &a.media.now {
        w.push(sub(t, notes::pretty(&m.app)));
    }
    let top = row(vec![cover(a, t, z, 74.0, 14.0, 30.0), col(w).gap(2.0).grow(1.0), ibtn(t, "expand", 17.0).color(t.dim).hcolor(t.fg)]).gap(14.0).key("toplay").click(|a, _| panel::select(a, "music"));
    let mut top = top;
    top.align = Al::Center;
    let mut e = col(vec![ground(t), top, seek(a, t), keys(a, t)]);
    e.justify = Ju::Between;
    card(t, e)
}
/// the big one, with the words of the song
pub fn view(a: &App, i: usize, ui: &Ui) -> Vec<El> {
    let (t, z) = (&a.ptheme, a.wins[i].z);
    let mut w = names(a, t, 20.0);
    if let Some(m) = &a.media.now {
        w.push(row(vec![row(vec![text(notes::pretty(&m.app)).size(10.5).color(t.dim)]).pad(3.0, 9.0).radius(99.0).bg(t.card_hi)]));
    }
    let art = cover(a, t, z, 168.0, 18.0, 48.0).key("bigart").click(|a, _| source(a));
    let back = ibtn(t, "left", 17.0).bg(black(0.35)).hbg(black(0.55)).color(white(1.0)).at(Some(10.0), None, None, Some(10.0)).key("back").click(|a, _| panel::select(a, "home"));
    let right = col(vec![col(w).gap(3.0), seek(a, t), keys(a, t)]).gap(14.0).grow(1.0);
    let mut out = vec![card(t, row(vec![ground(t), art, right, back]).gap(18.0)).pad(16.0, 18.0).grow(1.0)];
    if !a.media.lyrics.is_empty() {
        let l = lines(&a.media.lyrics, pos(a));
        let _ = ui;
        let v = l.iter().enumerate().map(|(n, s)| if n == 0 { text(s).size(16.0).bold().lh(1.3).lines(2) } else { text(s).size(13.0).lh(1.3).lines(2).color(t.faint) }).collect();
        let mut e = col(v).gap(8.0).clip();
        e.justify = Ju::Center;
        out.push(card(t, e).w(330.0));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_line_being_sung() {
        let l = parse_lyrics(Some("[00:10.00] one\n[00:12.50] two\n[00:13.00]\n[01:00.00]three"), None);
        assert_eq!(l.len(), 3);
        assert_eq!(lines(&l, 0.0), ["♪", "one", "two", "three"]);
        assert_eq!(lines(&l, 11.0), ["one", "two", "three"]);
        assert_eq!(lines(&l, 99.0), ["three"]);
        assert_eq!(lines(&parse_lyrics(None, Some("a\n\nb")), 9.0), ["a", "b"]);
    }
}
