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
    /// its file, or the folder of its package, when Windows knows it
    pub program: String,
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
    /// blurred, for behind the song in the bar: the one before and this one
    soft: [Option<Img>; 2],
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
        State { now: None, at: 0.0, real: None, back: 0, thumb: String::new(), art: None, soft: [None, None], given: None, large: None, asked: String::new(), known: Vec::new(), art_c: PLAIN, lyrics: Vec::new(), lyrics_key: String::new(), last: None, meter: false, lv: [0.0; 4], seek: None, checked: 0.0 }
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
        // the blurred cover stays for as long as the song takes to go
        let (meter, known, soft) = (a.media.meter, std::mem::take(&mut a.media.known), std::mem::take(&mut a.media.soft));
        a.media = State { last: Some(String::new()), meter, known, soft, ..Default::default() };
        island::player(a, false);
        island::playing(a);
        return check_meter(a);
    }
    let m = Media {
        key: s("key"),
        title: s("title"),
        artist: s("artist"),
        album: s("album"),
        app: s("app"),
        program: s("program"),
        pos: d["position"].as_f64().unwrap_or(0.0),
        dur: d["duration"].as_f64().unwrap_or(0.0),
        playing: d["playing"] == true,
        shuffle: d["shuffle"] == true,
        repeat: d["repeat"].as_str().is_some_and(|r| r != "None"),
    };
    if a.media.now.as_ref().is_none_or(|o| o.app != m.app) {
        sysctl::sessions(a); // how loud it is
    }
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
    island::playing(a);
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
    match a.media.art.clone() {
        None => softer(a, None),
        Some(p) => {
            let q = (*p).clone();
            a.job(
                move || {
                    let q = images::blur(&images::resample(&q, 160), 9.0, 1.35, 1.0);
                    // bright ones are turned down: words stand on it
                    let mut l: Vec<u8> = q.px.chunks_exact(4).step_by(5).map(|c| (0.0722 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.2126 * c[2] as f32) as u8).collect();
                    l.sort_unstable();
                    let top = l.get(l.len() * 9 / 10).copied().unwrap_or(0) as f32 / 255.0;
                    if top > 0.6 { images::blur(&q, 0.1, 1.0, 0.6 / top) } else { q }
                },
                move |a, q| {
                    if a.media.art.as_ref().is_some_and(|x| Rc::ptr_eq(x, &p)) {
                        softer(a, Some(Rc::new(q)));
                    }
                },
            );
        }
    }
    island::track(a, false);
    a.dirty();
}
fn softer(a: &mut App, p: Option<Img>) {
    let old = a.media.soft[1].take();
    if old.is_some() || p.is_some() {
        a.media.soft = [old, p];
        a.dirty();
    }
}
/// the song stands on its blurred cover now
pub fn covered(a: &App) -> bool {
    a.media.soft[1].is_some()
}
/// the blurred cover, laid over `whole` and seen in `r`; the next one comes over it
fn soft(a: &App, ui: &Ui) -> Option<impl Fn(&Painter, R, R) + 'static> {
    let [old, new] = a.media.soft.clone();
    if old.is_none() && new.is_none() {
        return None;
    }
    let id = new.as_ref().or(old.as_ref()).map_or(0, |p| Rc::as_ptr(p) as usize);
    let come = Ease::Glide.at(ui.since(hash(&("soft", id, new.is_some())), 0.0, 700.0));
    // white words on a dark veil, dark ones on a light one
    let veil = if a.theme.light { white(0.66) } else { black(0.36) };
    Some(move |p: &Painter, whole: R, r: R| {
        let one = |q: &Option<Img>, k: f32| if let Some(q) = q.as_ref().filter(|_| k > 0.0) {
            p.faded(k, || {
                p.through(q, whole, r, (0.0, 0.0));
                p.fill(r, 0.0, veil);
            })
        };
        one(&old, if new.is_some() { 1.0 } else { 1.0 - come });
        one(&new, come);
    })
}
/// The notch wears it in its middle: towards both ends it melts into the colour of the notch. `on`: the song is told there
pub fn worn(a: &App, ui: &Ui, on: bool) -> Option<El> {
    let k = ui.to("worn", on as u8 as f32, 420.0, Ease::Linear);
    let soft = soft(a, ui).filter(|_| k > 0.0)?;
    let e = draw(move |p, r, _, _| {
        let e = (r.w * 0.34).min(150.0);
        let pts = [(r.x + 8.0, 0.0), (r.x + e, 1.0), (r.right() - e, 1.0), (r.right() - 8.0, 0.0)];
        p.faded(k, || p.mask(r, true, &pts, || soft(p, r, r)))
    });
    Some(e.at(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert(true))
}
/// how far the picture reaches out of the bar while only the keys are out
const REACH: f32 = 84.0;
/// The cover is one picture through the bar and what grows out of it. In the bar it melts away at the ends of the song's
/// place; further out it takes the whole shape; and as the player opens it comes into focus, there where nothing is written.
#[derive(Clone, Copy)]
pub struct Spread {
    pub top: bool,
    /// how wide the song's place is, and how high the bar
    pub place: (f32, f32),
    /// how large is what has grown
    pub out: (f32, f32),
    /// how much of the player is there
    pub open: f32,
}
impl Spread {
    /// where the whole picture is: from the line between the two, and from the middle
    fn whole(&self) -> R {
        let (w, (uw, uh), deep) = (self.place.0.max(self.out.0), self.out, self.place.1);
        let k = self.open * self.open * (3.0 - 2.0 * self.open);
        let mix = |a: f32, b: f32| a + (b - a) * k;
        if self.top {
            rect(-w / 2.0, -deep, w, mix(REACH, uw * 0.8) + deep)
        } else {
            let far = uh.max(REACH);
            rect(-w / 2.0, -far, w, mix(REACH + deep, uw * 0.8))
        }
    }
}
fn at_line(whole: R, r: R, line: f32) -> R {
    rect(r.mid().0 + whole.x, line + whole.y, whole.w, whole.h)
}
/// the ends of the song's place
fn ends(p: &Painter, r: R, wide: f32, f: impl FnOnce()) {
    let (x0, x1, e) = (r.mid().0 - wide / 2.0, r.mid().0 + wide / 2.0, 44.0_f32.min(wide / 3.0));
    p.mask(rect(x0, r.y, wide, r.h), true, &[(x0, 0.0), (x0 + e, 1.0), (x1 - e, 1.0), (x1, 0.0)], f)
}
/// in the bar
pub fn behind_song(a: &App, ui: &Ui, s: Spread) -> Option<El> {
    let soft = soft(a, ui)?;
    let e = draw(move |p, r, _, _| {
        let whole = at_line(s.whole(), r, if s.top { r.bottom() } else { r.y });
        ends(p, r, s.place.0, || soft(p, whole, r));
    });
    Some(e.at(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert(true))
}
/// in what has grown out of it
pub fn behind_out(a: &App, ui: &Ui, s: Spread) -> Option<El> {
    let (soft, art) = (soft(a, ui), a.media.art.clone());
    if soft.is_none() && art.is_none() {
        return (s.open > 0.0).then(|| ground(&a.theme).opacity(s.open));
    }
    let (light, base) = (a.theme.light, a.theme.base.a(1.0));
    let e = draw(move |p, r, _, _| {
        let line = if s.top { r.y } else { r.bottom() };
        let whole = at_line(s.whole(), r, line);
        if let Some(soft) = &soft {
            ends(p, r, s.place.0, || soft(p, whole, r));
            // not beside the wave, which has the colour of the bar
            let (near, far) = if s.top { (line + 10.0, line + 64.0) } else { (line - 10.0, line - 64.0) };
            let pts = if s.top { [(near, 0.0), (far, 1.0)] } else { [(far, 1.0), (near, 0.0)] };
            p.mask(r, false, &pts, || soft(p, whole, r));
        }
        if s.open <= 0.0 {
            return;
        }
        // into focus; the words begin where it has gone back to the blurred one
        let h = (r.w * 0.8).min(r.h);
        let (from, to) = if light { (0.18, 0.54) } else { (0.42, 0.96) };
        let (y0, y1) = (r.y + h * from, r.y + h * to);
        if let Some(art) = &art {
            let begin = if s.top { vec![(r.y, 0.0), (r.y + 46.0_f32.min(h * from * 0.9), 1.0)] } else { vec![(r.y, 1.0)] };
            let pts: Vec<_> = begin.into_iter().chain([(y0, 1.0), (y1, 0.0)]).collect();
            p.faded(s.open, || p.mask(r, false, &pts, || p.through(art, whole, r, (0.0, 0.0))));
        }
        // the lower part is dimmed for the words, but not where it turns into the bar
        let (low, none) = (base.a(s.open * if light { 0.7 } else { 0.62 }), (0.0, 0.0));
        if !s.top {
            p.gradient(rect(r.x, r.y, r.w, 60.0), none, black(0.34 * s.open), black(0.0), false);
        }
        let y0 = r.y + h * if light { 0.1 } else { 0.26 };
        let dim = || {
            p.gradient(rect(r.x, y0, r.w, y1 - y0), none, base.a(0.0), low, false);
            p.fill(rect(r.x, y1, r.w, r.bottom() - y1), 0.0, low);
        };
        if s.top { dim() } else { p.mask(r, false, &[(line - 60.0, 1.0), (line, 0.0)], dim) }
    });
    Some(e.at(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert(true))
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
        island::playing(a);
        a.dirty();
    });
    island::playing(a);
    a.dirty();
}
/// this program is the one that plays
fn plays(m: &Media, exe: &str) -> bool {
    let (exe, p, id) = (exe.to_lowercase(), m.program.to_lowercase(), m.app.to_lowercase());
    let s = stem(&exe);
    if s.is_empty() {
        return false;
    }
    let by_file = !p.is_empty() && (exe == p || exe.strip_prefix(&p).is_some_and(|r| r.starts_with('\\')) || p.ends_with(".exe") && stem(&p) == s);
    by_file || !id.is_empty() && (stem(&id) == s || s.len() > 3 && id.contains(&s) || notes::pretty(&m.app).to_lowercase() == s)
}
/// what plays, in the mixer. Never the volume of everything in its place
pub fn sound(a: &App) -> Option<&sysctl::Session> {
    let m = a.media.now.as_ref()?;
    a.sys.sessions.iter().find(|s| plays(m, &s.exe))
}
pub fn set_volume(a: &mut App, v: f32) {
    let Some(m) = a.media.now.clone() else { return };
    let all: Vec<(i64, bool)> = a.sys.sessions.iter().filter(|s| plays(&m, &s.exe)).map(|s| (s.pid, s.mute)).collect();
    for (pid, mute) in all {
        if mute && v > 0.0 {
            sysctl::app_mute(a, pid);
        }
        sysctl::set_app_volume(a, pid, v);
    }
    a.dirty();
}
pub fn mute(a: &mut App) {
    let (Some(m), Some(to)) = (a.media.now.clone(), sound(a).map(|s| !s.mute)) else { return };
    let all: Vec<i64> = a.sys.sessions.iter().filter(|s| s.mute != to && plays(&m, &s.exe)).map(|s| s.pid).collect();
    all.into_iter().for_each(|pid| sysctl::app_mute(a, pid));
    a.dirty();
}
/// the wheel over the song
pub fn wheel(a: &mut App, delta: f32) {
    let Some(v) = sound(a).map(|s| s.vol) else { return sysctl::sessions(a) };
    set_volume(a, (v + if delta > 0.0 { 2.0 } else { -2.0 }).clamp(0.0, 100.0));
    island::app_volume(a);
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
    island::player(a, false);
}

// ---------------------------------------------------------------- the bars of the notch
pub fn tick(a: &mut App) {
    let now = a.now();
    if now - a.media.checked > 1000.0 {
        a.media.checked = now;
        check_meter(a);
        // someone else may move it too
        if a.media.now.is_some() && island::near_song(a) {
            sysctl::sessions(a);
        }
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
    row(vec![tm(time(p)).end(), track(a, t, "seek"), tm(format!("-{}", time(dur - p)))]).gap(10.0)
}
pub fn track(a: &App, t: &Theme, key: &str) -> El {
    let (m, p) = (a.media.now.as_ref(), pos(a));
    let dur = m.map_or(0.0, |m| m.dur);
    let v = a.media.seek.unwrap_or(if dur > 0.0 { (p / dur) as f32 } else { 0.0 });
    let live = m.is_some_and(|m| m.playing) && dur > 0.0;
    slider(&Theme { fill: tone(t), ..t.clone() }, key, v, true, Some(live), |a, v, ph| {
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
pub fn over(t: &Theme) -> Theme {
    let (w, t) = (white(1.0), Theme { light: false, ..t.clone() });
    let c = tone(&t);
    let on = if t.bare() { w } else { rgb(0x101114) };
    Theme { fg: w, dim: white(0.8), faint: white(0.55), card: white(0.12), card_hi: white(0.2), track: white(0.28), fill: c, accent: c, play: c, play_fg: on, ..t }
}
/// the small player that opens from the island, over the cover
pub fn mini(a: &App) -> El {
    let art = a.media.art.as_ref().filter(|_| a.media.now.is_some());
    let t = &if art.is_some() && !a.theme.light { over(&a.ptheme) } else { a.ptheme.clone() };
    let app = a.media.now.as_ref().map(|m| notes::pretty(&m.app)).unwrap_or_default();
    let on_art = |e: El| if art.is_some() { e.bg(black(0.6)).hbg(black(0.78)).color(white(1.0)).hcolor(white(1.0)) } else { e };
    let from = on_art(chip(t, &app, Tone::Plain).key("msource")).click(|a, _| source(a));
    let big = named(on_art(ibtn(t, "expand", 17.0).key("mbig")), "Big player and lyrics").click(|a, _| {
        let i = a.main_win();
        panel::open(a, i, "music")
    });
    let mut top = row(vec![from, big]).h(if art.is_some() { 122.0 } else { 34.0 }).key("mart").click(|a, _| source(a));
    (top.justify, top.align) = (Ju::Between, Al::Start);
    let mut all = vec![top, col(names(a, t, 18.0)).gap(2.0), seek(a, t), keys(a, t)];
    if let Some(s) = sound(a) {
        all.push(level(t, "mvol", if s.mute { "mute" } else { "vol" }, s.vol, set_volume).named(format!("Volume of {}", s.name)));
    }
    col(all).gap(14.0).pad(16.0, 16.0).w(360.0).color(t.fg)
}
/// previous, play, next: symbols without a plate, and one round button that glows while the music goes
fn main_keys(a: &App, t: &Theme, big: f32) -> Vec<El> {
    let side = |icon: &str, act: &'static str| {
        let s = (big * 0.82).round();
        let e = row(vec![ico(icon, (big * 0.44).round())]).center().sq(s).radius(t.radius(s / 2.0)).hbg(t.fg.a(0.12)).press(0.86).key(format!("m:{act}"));
        e.when(t.ctl == Controls::Outline, |e| e.ring(1.2, t.ring.unwrap_or(NONE))).click(move |a, _| press(a, act))
    };
    let live = a.media.now.as_ref().is_some_and(|m| m.playing);
    let (q, bare, ring) = (t.radius(if live { big * 0.36 } else { big / 2.0 }), t.bare(), t.ring_on.filter(|_| t.ctl == Controls::Outline));
    let (bg, fg, hi, sq) = (t.play, t.play_fg, t.card_hi, t.square());
    let id = format!("playr{big}");
    let play = stack(vec![
        // round when still, squares up while the music goes
        draw(move |p, r, _, ui| {
            let v = if sq { q } else { ui.to(&id, q, 320.0, Ease::Glide) };
            let h = ui.to(&format!("{id}h"), ui.hovered(hash("m:toggle") << 3) as u8 as f32, 160.0, Ease::Linear);
            let on = ui.to(&format!("{id}g"), live as u8 as f32, 420.0, Ease::Linear);
            if !bare {
                let g = r.grow(9.0);
                p.glow(g, (g.h / 2.0, g.h / 2.0), g.mid(), (g.w / 2.0, g.h / 2.0), bg.a((0.3 * on + 0.22 * h).min(0.5)));
            }
            p.fill(r, v, if bare { hi.fade(h) } else { bg.mix(white(1.0), 0.16 * h) });
            if let Some(c) = ring {
                p.stroke(r, (v, v), 1.6, c);
            }
        }),
        row(vec![ico(if live { "pause" } else { "play" }, (big * if bare { 0.58 } else { 0.44 }).round())]).center().color(fg),
    ])
    .sq(big)
    .press(0.9)
    .key("m:toggle")
    .click(|a, _| press(a, "toggle"));
    vec![side("prev", "prev"), play, side("next", "next")]
}
/// those that come out when the mouse rests on the song
pub fn few_keys(a: &App, t: &Theme) -> El {
    let mut e = row(main_keys(a, t, 38.0)).gap(20.0).pad(9.0, 10.0);
    e.justify = Ju::Center;
    e
}
fn keys(a: &App, t: &Theme) -> El {
    let m = a.media.now.as_ref();
    // lit, with a dot under it, when it is on
    let small = |icon: &str, act: &'static str, on: bool| {
        let c = t.accent;
        let dot = draw(move |p, r, _, ui| {
            let k = ui.to(&format!("dot{act}"), on as u8 as f32, 220.0, Ease::Glide);
            if k > 0.0 {
                let s = 4.0 * k;
                p.fill(rect(r.mid().0 - s / 2.0, r.bottom() - 5.0 - s / 2.0, s, s), s / 2.0, c.fade(k));
            }
        });
        let e = stack(vec![dot, row(vec![ico(icon, 18.0)]).center()]).sq(38.0).radius(t.radius(19.0)).hbg(t.fg.a(0.12)).press(0.86);
        e.color(if on { c } else { t.dim }).hcolor(if on { c } else { t.fg }).key(format!("m:{act}")).click(move |a, _| press(a, act))
    };
    let mut v = vec![small("shuffle", "shuffle", m.is_some_and(|m| m.shuffle))];
    v.extend(main_keys(a, t, 52.0));
    v.push(small("repeat", "repeat", m.is_some_and(|m| m.repeat)));
    let mut r = row(v).gap(14.0);
    r.justify = Ju::Center;
    r
}fn names(a: &App, t: &Theme, size: f32) -> Vec<El> {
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
    fn who_is_playing() {
        let m = |app: &str, program: &str| Media { app: app.into(), program: program.into(), ..Default::default() };
        let (ff, dc) = (r"C:\Program Files\Mozilla Firefox\firefox.exe", r"C:\Users\x\AppData\Local\Discord\app-1.0\Discord.exe");
        for m in [m("308046B0AF4A39CB", ""), m("D54BD69DC6C7D26E", ff), m("firefox.exe", "")] {
            assert!(plays(&m, ff) && !plays(&m, dc) && !plays(&m, ""), "{m:?}");
        }
        let sp = r"C:\Program Files\WindowsApps\SpotifyAB.SpotifyMusic_1.2_x64__zpdnekdrzrea0";
        assert!(plays(&m("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", sp), &format!(r"{sp}\Spotify.exe")));
        assert!(plays(&m("Chrome", ""), r"C:\x\chrome.exe") && plays(&m("MSEdge", ""), r"C:\x\msedge.exe"));
        assert!(!plays(&m("Unknown.Player", ""), ff) && !plays(&m("", ""), ff));
    }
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
