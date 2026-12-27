//! The controls every section is made of: cards, buttons, switches, sliders, fields. Each follows the chosen style.
use crate::app::App;
use crate::color::*;
use crate::gfx::*;
use crate::theme::*;
use crate::ui::*;

pub fn card(t: &Theme, e: El) -> El {
    e.pad(12.0, 14.0).radius(t.radius(20.0)).bg(t.card).ring(0.0, t.rim).lit(glow(t))
}
/// the light that follows the cursor
pub fn glow(t: &Theme) -> C {
    if t.light { t.accent } else { t.accent.mix(white(1.0), 0.1) }
}
/// small and faint
pub fn sub(t: &Theme, s: impl Into<String>) -> El {
    text(s).size(11.0).color(t.faint)
}
pub fn lbl(t: &Theme, s: impl Into<String>) -> El {
    text(s).size(11.0).color(t.dim)
}
/// large figures
pub fn big(s: impl Into<String>) -> El {
    text(s).size(24.0).bold().lh(1.15).spacing(-0.4)
}
pub fn empty(t: &Theme, icon: Option<&str>, s: &str) -> El {
    let mut v: Vec<El> = icon.map(|i| ico(i, 18.0)).into_iter().collect();
    v.push(text(s).lines(3).mid());
    row(v).center().gap(8.0).color(t.faint)
}
/// a round button with only its symbol
pub fn ibtn(t: &Theme, icon: &str, size: f32) -> El {
    row(vec![ico(icon, size)]).center().sq(30.0).radius(15.0).hbg(t.card_hi).press(0.92)
}
/// on or off, round
pub fn tog(t: &Theme, icon: &str, on: bool) -> El {
    let e = row(vec![ico(icon, 17.0)]).center().sq(36.0).radius(18.0);
    match t.ctl {
        Controls::Glyph => e.color(if on { t.fg } else { t.faint }),
        Controls::Outline => e.color(if on { t.fg } else { t.dim }).ring(if on { 1.6 } else { 1.2 }, if on { t.ring_on } else { t.ring }.unwrap_or(NONE)).hbg(t.card_hi),
        _ => e.bg(if on { t.accent_bg } else { t.tog_bg }).color(if on { t.accent_fg } else { t.fg }),
    }
}
#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Plain,
    Hot,
    Blue,
}
pub fn chip(t: &Theme, label: &str, tone: Tone) -> El {
    plate(t, row(vec![text(label).size(11.5).when(tone != Tone::Plain, |e| e.bold())]).pad(5.0, 11.0), tone)
}
/// the same with a symbol; its name comes up when the pointer stays on it
pub fn chip_ico(t: &Theme, icon: &str, name: &'static str, key: &str) -> El {
    named(plate(t, row(vec![ico(icon, 17.0)]).pad(4.0, 10.0), Tone::Plain).key(key), name)
}
pub fn named(e: El, name: &'static str) -> El {
    e.hover(move |a, e, on| crate::pop::name(a, e.win, name, e.rect, on))
}
fn plate(t: &Theme, e: El, tone: Tone) -> El {
    let e = e.center().radius(t.radius(99.0));
    match tone {
        Tone::Hot => e.bg(t.hot_bg).color(t.hot_fg),
        Tone::Blue => e.bg(t.accent_bg).color(t.accent_fg),
        Tone::Plain if t.ctl == Controls::Outline => e.ring(1.2, t.ring.unwrap_or(NONE)).hbg(t.card_hi),
        Tone::Plain => e.bg(if t.glass { t.card } else { t.card_hi }).hbg(if t.light { white(0.95) } else if t.glass { t.card_hi } else { t.card_hi.mix(white(0.17), 0.8) }),
    }
    .press(0.95)
}
/// one choice among a few
pub fn seg(t: &Theme, opts: &[(&str, &str)], cur: &str, small: bool, f: impl Fn(&mut App, &str) + Clone + 'static) -> El {
    let all = opts.iter().map(|(v, l)| (*v, row(vec![text(*l).size(if small { 11.5 } else { 12.0 })]).pad(if small { 4.0 } else { 5.0 }, 11.0)));
    choice(t, all.collect(), cur, f)
}
/// the same with symbols: value, symbol, name
pub fn seg_ico(t: &Theme, opts: &[(&str, &str, &'static str)], cur: &str, f: impl Fn(&mut App, &str) + Clone + 'static) -> El {
    let all = opts.iter().map(|(v, icon, name)| (*v, named(row(vec![ico(icon, 17.0)]).pad(3.0, 10.0).key(format!("si:{v}")), name)));
    choice(t, all.collect(), cur, f)
}
fn choice(t: &Theme, opts: Vec<(&str, El)>, cur: &str, f: impl Fn(&mut App, &str) + Clone + 'static) -> El {
    let q = |r: f32| t.radius(if t.glass { 99.0 } else { r });
    let all = opts
        .into_iter()
        .map(|(v, e)| {
            let (on, v, f) = (v == cur, v.to_string(), f.clone());
            let e = e.center().radius(q(8.0));
            let e = if on { e.bg(t.seg_on).color(t.fg) } else { e.color(t.dim).hcolor(t.fg) };
            e.click(move |a, _| f(a, &v))
        })
        .collect();
    row(all).gap(2.0).pad(2.0, 2.0).radius(q(10.0)).bg(t.card).when(t.ctl == Controls::Outline, |e| e.ring(0.0, t.rim))
}
/// A pill and a dot side by side, like the sign of the workspaces in GNOME: the pill is on the right and green when on, on
/// the left and red when off. Going over, one shrinks into the dot while the other grows into the pill.
pub fn pill_dot(p: &Painter, t: &Theme, r: R, v: f32) {
    pills(p, r, v, t.red.mix(t.green, v), if t.light { black(0.28) } else { white(0.38) }, t.ctl == Controls::Outline)
}
/// a level as contours: what is filled has a stronger one and a faint inside
pub fn hollow(p: &Painter, r: R, q: f32, c: C, on: bool) {
    if r.w >= 2.0 {
        let q = q.min(r.w / 2.0);
        if on {
            p.fill(r, q, c.fade(0.2));
        }
        p.stroke(r, (q, q), 1.3, c);
    }
}
/// `c`: the pill, `rest`: the dot
pub fn pill_and_dot(p: &Painter, r: R, v: f32, c: C, rest: C) {
    pills(p, r, v, c, rest, false)
}
fn pills(p: &Painter, r: R, v: f32, c: C, rest: C, line: bool) {
    let h = (r.h * 0.45).min(9.0);
    let gap = h * 0.7;
    let long = r.w - h - gap;
    let y = r.mid().1 - h / 2.0;
    let left = h + (long - h) * (1.0 - v);
    let one = |x: f32, w: f32, k: f32| {
        let (r, c) = (rect(x, y, w, h), rest.mix(c, k.clamp(0.0, 1.0)));
        if line { hollow(p, r, h / 2.0, c, k > 0.5) } else { p.fill(r, h / 2.0, c) }
    };
    one(r.x, left, 1.0 - v);
    one(r.x + left + gap, r.w - left - gap, v);
}
pub fn switch(t: &Theme, key: &str, on: bool) -> El {
    let (k, t) = (format!("sw:{key}"), t.clone());
    draw(move |p, r, _, ui| pill_dot(p, &t, r, ui.to(&k, on as u8 as f32, 320.0, Ease::Glide))).w(42.0).h(20.0)
}/// A filled part, a slim upright handle with a little air around it, and the rest. `wave`: the part already heard of a song
/// that is playing, which flows.
pub fn slider(t: &Theme, key: &str, v: f32, thin: bool, wave: Option<bool>, f: impl Fn(&mut App, f32, Phase) + 'static) -> El {
    slider_at(t, key, v, thin, wave, true, f)
}
/// `run`: the wave asks for every frame; without it, it moves when the window is drawn again
pub fn slider_at(t: &Theme, key: &str, v: f32, thin: bool, wave: Option<bool>, run: bool, f: impl Fn(&mut App, f32, Phase) + 'static) -> El {
    let (h, air, line, handle) = if thin { (18.0, 3.0, 5.0, 15.0) } else { (26.0, 4.0, 14.0, 24.0) };
    let (fill, track, q) = (t.fill, t.track, t.radius(line / 2.0));
    let line_of = (t.ctl == Controls::Outline).then(|| t.ring.unwrap_or(t.track));
    let (id, k) = (hash(key) << 3, key.to_string());
    let v = v.clamp(0.0, 1.0);
    draw(move |p, r, _, ui| {
        let hov = ui.to(&format!("{k}/h"), ui.hovered(id) as u8 as f32, 180.0, Ease::Glide);
        let act = ui.to(&format!("{k}/p"), ui.pressed(id) as u8 as f32, 180.0, Ease::Glide);
        let x = r.x + 2.0 + v * (r.w - 4.0);
        let cy = r.mid().1;
        let all = rect(r.x, cy - line / 2.0, r.w, line);
        let flow = wave.map_or(0.0, |w| ui.to(&format!("{k}/w"), w as u8 as f32, 900.0, Ease::Glide));
        let (a, b) = (x - 2.0 - air, x + 2.0 + air);
        if let Some(c) = line_of {
            if wave.is_none() {
                hollow(p, rect(r.x, all.y, a - r.x, line), q, fill, true);
            }
            hollow(p, rect(b, all.y, r.right() - b, line), q, c, false);
        }
        if a > r.x && wave.is_none() && line_of.is_none() {
            p.clip(rect(r.x, r.y, a - r.x, r.h), || p.fill(all, q, fill));
        }
        if b < r.right() && line_of.is_none() {
            p.clip(rect(b, r.y, r.right() - b, r.h), || p.fill(all, q, track));
        }
        if wave.is_some() && a + 1.0 > r.x {
            if run && wave == Some(true) {
                ui.keep_calm();
            }
            // long and slow, with a breath in its height; flat at both ends, and all of it when the music stops
            let turn = |ms: f64| (ui.now.get() / ms % 1.0) as f32 * std::f32::consts::TAU;
            let (at, high) = (turn(5200.0), 2.5 * flow * (0.86 + 0.14 * turn(7000.0).sin()));
            let end = x - 3.0;
            let n = ((end - r.x) / 1.5).ceil().max(0.0) as usize;
            let soft = |d: f32| {
                let k = (d / 16.0).clamp(0.0, 1.0);
                k * k * (3.0 - 2.0 * k)
            };
            let y = |x: f32| cy + high * soft(x - r.x) * soft(end - x) * ((x - r.x) / 34.0 * std::f32::consts::TAU - at).sin();
            let pts: Vec<(f32, f32)> = (0..=n).map(|j| (r.x + 1.5 + j as f32 * 1.5).min(end - 1.0)).map(|x| (x, y(x))).collect();
            // a soft light around it, and a stronger one that goes slowly along it while the music plays
            let glow = 0.4 + 0.6 * flow;
            let few: Vec<_> = pts.iter().step_by(3).chain(pts.last()).copied().collect(); // it's soft: fewer points will do
            for (w, k) in [(7.0, 0.16), (11.0, 0.1), (16.0, 0.06)] {
                p.curve(&few, w, fill.a(k * glow), None);
            }
            let (reach, len) = (46.0, end - r.x);
            let spot = r.x - reach + (ui.now.get() / 6500.0 % 1.0) as f32 * (len + 2.0 * reach);
            p.curve_lit(&few, (spot, cy), reach, fill, &[(7.0, 0.34 * flow), (11.0, 0.24 * flow), (16.0, 0.16 * flow), (22.0, 0.09 * flow)]);
            p.curve(&pts, 3.6, fill, None);
            p.curve_lit(&pts, (spot, cy), reach * 0.8, fill.mix(white(1.0), 0.65), &[(3.6, 0.9 * flow)]);
        }
        let (hw, hh) = (4.0 * (1.0 - 0.25 * act), handle * (1.0 + 0.08 * hov.max(act)));
        if wave.is_some() {
            p.glow(rect(x - 12.0, cy - 15.0, 24.0, 30.0), (0.0, 0.0), (x, cy), (12.0, 15.0), fill.a(0.34));
        }
        p.fill(rect(x - hw / 2.0, cy - hh / 2.0, hw, hh), 2.0, fill);
    })
    .h(h)
    .grow(1.0)
    .min_w(20.0)
    .key(key)
    .drag(move |a, e| f(a, e.along(4.0), e.phase))
}
pub fn meter(t: &Theme, key: &str, v: f32, h: f32, c: C) -> El {
    let (track, q, k) = (t.track, t.radius(h / 2.0), format!("m:{key}"));
    let line_of = (t.ctl == Controls::Outline).then(|| t.ring.unwrap_or(t.track));
    draw(move |p, r, _, ui| {
        let v = ui.to(&k, v.clamp(0.0, 1.0), 600.0, Ease::Glide);
        if let Some(l) = line_of {
            hollow(p, r, q, l, false);
            return hollow(p, rect(r.x, r.y, r.w * v, r.h), q, c, true);
        }
        p.fill(r, q, track);
        p.fill(rect(r.x, r.y, r.w * v, r.h), q, c);
    })
    .h(h)
}
/// the last values of something, as a line over a soft area
pub fn spark(vals: Vec<f32>, max: f32, c: C) -> El {
    draw(move |p, r, _, _| {
        let n = (vals.len() - 1).max(1) as f32;
        let y = |v: f32| r.bottom() - 3.0 - (v / max.max(1e-6)).min(1.0) * (r.h - 10.0);
        let pts: Vec<(f32, f32)> = vals.iter().enumerate().map(|(i, v)| (r.x + i as f32 / n * r.w, y(*v))).collect();
        p.curve(&pts, 1.3, c, Some((r.bottom(), c.a(0.32), c.a(0.0))));
    })
}
/// a picture in a rounded box, or a symbol while there is none
pub fn icon_box(a: &App, src: &str, size: f32, z: f32, radius: f32, letter: &str) -> El {
    let n = (size * z).round();
    match a.icons.get(src, n as u32, false) {
        Some(p) => pic(&p, n / z, n / z),
        None => stack(vec![text(letter).bold().mid()]).center().sq(n / z).radius(radius).bg(a.ptheme.card_hi),
    }
}

// ---------------------------------------------------------------- text being typed
/// the box around a field
pub fn txt(t: &Theme, focused: bool, e: El) -> El {
    let r = t.radius(if t.glass { 99.0 } else { 11.0 });
    let e = e.pad(7.0, 11.0).radius(r).bg(t.card).lit(glow(t));
    if focused {
        e.ring(0.0, if t.light { black(0.3) } else { white(0.28) })
    } else if t.ctl == Controls::Outline {
        e.ring(0.0, t.rim)
    } else {
        e
    }
}
/// a line of text one can write in; what it holds is in `panel.fields`
pub fn field(a: &App, id: &'static str, hint: &str, size: f32) -> El {
    let t = &a.ptheme;
    let f = a.panel.fields.get(id).cloned().unwrap_or_default();
    let on = a.panel.focus == Some(id);
    let font = Font { size, ..Default::default() };
    let (hint, faint, sel, fill) = (hint.to_string(), t.faint, t.accent.a(0.35), t.fg);
    let shown = f.text.clone();
    draw(move |p, r, c, ui| {
        let at = if on { p.g.caret_x(&f.text, font, f.at) } else { 0.0 };
        let off = (at - r.w + 3.0).max(0.0);
        let h = size * font.lh;
        let l = rect(r.x - off, r.y + (r.h - h) / 2.0, 1e6, h);
        p.clip(r.grow(1.0), || {
            if on && f.at != f.sel {
                let o = p.g.caret_x(&f.text, font, f.sel);
                p.fill(rect(l.x + at.min(o), l.y, (at - o).abs(), h), 2.0, sel);
            }
            if f.text.is_empty() {
                p.text(&hint, font, rect(r.x, l.y, r.w, h), faint);
            } else {
                p.text(&f.text, font, l, c);
            }
            if on && ((ui.now.get() - f.blink) / 530.0) as i64 % 2 == 0 {
                p.fill(rect(l.x + at, l.y + 1.0, 1.2, h - 2.0), 0.0, fill);
            }
        });
    })
    .h(size * 1.35)
    .grow(1.0)
    .min_w(30.0)
    .drag(move |a, e| {
        let now = a.now();
        if e.phase == Phase::Down {
            crate::panel::focus(a, Some(id));
        }
        let at = a.g.caret_at(&shown, font, (e.x - e.rect.x).max(0.0));
        if let Some(f) = a.panel.fields.get_mut(id) {
            f.at = at.min(f.len());
            f.blink = now;
            if e.phase == Phase::Down && !e.shift {
                f.sel = f.at;
            }
        }
    })
}
/// a volume or brightness: symbol, slider, figure
pub fn level(t: &Theme, key: &str, icon: &str, v: f32, f: impl Fn(&mut App, f32) + Clone + 'static) -> El {
    let g = f.clone();
    row(vec![ico(icon, 15.0).color(t.dim), slider(t, key, v / 100.0, false, None, move |a, v, ph| if ph != Phase::Up { f(a, (v * 100.0).round()) }), text(format!("{v:.0}%")).size(11.5).bold().end().w(34.0)])
        .gap(10.0)
        .wheel(move |a, e| g(a, (v + if e.delta > 0.0 { 2.0 } else { -2.0 }).clamp(0.0, 100.0)))
}
