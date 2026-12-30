//! The pages about how it looks: every choice is a small picture of how the dock would be, made with the real wallpaper, icons and colours
use crate::app::App;
use crate::color::*;
use crate::config::Config;
use crate::gfx::*;
use crate::kit::*;
use crate::theme::*;
use crate::ui::*;
use crate::*;
use serde_json::{json, Value};

/// the settings as they would be with one of them changed
fn with(a: &App, key: &str, v: &str) -> Config {
    let mut raw = a.cfg.raw.clone();
    raw.insert(key.into(), Value::String(v.into()));
    Config::checked(raw)
}
/// one question: what it is about, what the choice means, and a picture for each answer
fn group(t: &Theme, l: &str, now: &str, n: usize, tiles: Vec<El>) -> El {
    let head = vec![text(l).size(13.0).bold(), text(now).size(11.5).color(t.dim).grow(1.0).shrink()];
    card(t, col(vec![row(head).gap(9.0).h(20.0), grid(n, tiles).gap(10.0)]).gap(9.0))
}
/// a picture, its name, and a frame with a tick around the chosen one
fn tile(a: &App, key: &'static str, v: &'static str, name: &str, on: bool, h: f32, picture: El) -> El {
    let t = &a.ptheme;
    let full = |e: El| e.at(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert(true);
    let (q, c, w) = (t.radius(13.0), if on { t.accent } else { t.line }, if on { 2.5 } else { 0.0 });
    let mut p = vec![full(picture), full(draw(move |p, r, _, _| p.stroke(r, (q, q), f32::max(w, p.px()), c)))];
    if on {
        p.push(row(vec![ico("check", 12.0).color(t.accent_fg)]).center().sq(19.0).radius(9.5).bg(t.accent_bg).shade(1.0, 4.0, 0.35).at(Some(7.0), Some(7.0), None, None));
    }
    col(vec![stack(p).h(h).radius(q).lit_over(glow(t)), text(name).size(12.0).mid().when(on, |e| e.bold())])
        .gap(5.0)
        .color(if on { t.fg } else { t.dim })
        .when(!on, |e| e.hcolor(t.fg))
        .key(format!("pick:{key}:{v}"))
        .press(0.97)
        .click(move |a, _| dock::save(a, json!({ key: v })))
}

/// what stands behind and around the small docks
struct Scene {
    /// the wide bar is in three pieces
    islands: bool,
    wall: Option<Img>,
    glass: Option<Img>,
    back: C,
}
fn scene(a: &App, t: &Theme) -> Scene {
    let m = &a.look.mini;
    Scene {
        islands: a.cfg.bar_islands,
        wall: m.as_ref().map(|m| m.0.clone()),
        glass: m.as_ref().filter(|_| t.glass).map(|m| m.1[t.blur].clone()),
        back: a.seed.mix(black(1.0), 0.55),
    }
}
impl Scene {
    fn wall(&self, p: &Painter, r: R, q: f32) {
        match &self.wall {
            Some(w) => p.through(w, r, r, (q, q)),
            None => p.fill(r, q, self.back),
        }
    }
    /// the same paint as the dock's own (shell.rs)
    fn shape(&self, p: &Painter, t: &Theme, all: R, r: R, q: f32) {
        self.shape2(p, t, all, r, (q, q))
    }
    /// with corners of its own above and below
    fn shape2(&self, p: &Painter, t: &Theme, all: R, r: R, q2: (f32, f32)) {
        if let Some(g) = &self.glass {
            p.through(g, all, r, q2);
        }
        p.fill_shape(r, q2, if r.h < 24.0 { t.bar } else { t.base });
        if r.h >= 24.0 {
            p.stroke(r, q2, p.px(), t.edge); // panels only
        }
    }
}
/// an app's window on the small desktop
fn window(p: &Painter, r: R, light: bool) {
    let (back, ink) = if light { (rgb(0xf4f6fa), black(0.22)) } else { (rgb(0x272a32), white(0.24)) };
    p.shadow(r, 5.0, 2.0, 8.0, 0.35);
    p.fill(r, 5.0, back);
    for (i, c) in [0xff5f57, 0xfebc2e, 0x28c840].into_iter().enumerate() {
        p.fill(rect(r.x + 7.0 + 7.0 * i as f32, r.y + 6.0, 4.0, 4.0), 2.0, rgb(c));
    }
    for (i, w) in [0.7, 0.5, 0.62].into_iter().enumerate() {
        let y = r.y + 18.0 + 8.0 * i as f32;
        if y + 8.0 < r.bottom() {
            p.fill(rect(r.x + 8.0, y, (r.w - 16.0) * w, 3.0), 1.5, ink);
        }
    }
}
/// a small desktop with the dock in one of its shapes; `out`: how much of it is in sight
fn dock_at(s: &Scene, p: &Painter, t: &Theme, r: R, kind: &str, q: f32, out: f32) {
    let (w, h) = match kind {
        "notch" => (56.0, 17.0),
        "top" | "bottom" => (r.w, 15.0),
        _ => ((r.w * 0.76).min(170.0), 21.0),
    };
    let top = kind == "top";
    let y = if top { r.y - (h + 1.0) * (1.0 - out) } else { r.bottom() - (h + if kind == "bottom" { 0.0 } else { 7.0 }) * out };
    let b = rect(r.mid().0 - w / 2.0, y, w, h);
    if s.islands && matches!(kind, "top" | "bottom") {
        let q2 = if top { (0.0, 6.0) } else { (6.0, 0.0) };
        let side = |x: f32, w: f32, own: (f32, f32)| s.shape2(p, t, r, rect(x, y, w, h), own);
        let k = t.outer(6.0);
        let q2 = (k.min(q2.0), k.min(q2.1));
        side(b.x, 56.0, (q2.0, if top { q2.1 } else { q * out }));
        side(b.mid().0 - 22.0, 44.0, q2);
        side(b.right() - 44.0, 44.0, (q2.0, if top { q2.1 } else { q * out }));
    } else {
        s.shape2(p, t, r, b, if top { (q * out, 0.0) } else if kind == "bottom" { (0.0, q * out) } else { let k = t.radius(if kind == "notch" { h / 2.0 } else { 7.0 }); (k, k) });
    }
    let cy = b.mid().1;
    let line = |x: f32, w: f32| p.fill(rect(x, cy - 1.5, w, 3.0), 1.5, t.fg);
    match kind {
        "notch" => line(b.x + 13.0, w - 26.0),
        "top" | "bottom" => {
            for i in 0..4 {
                p.fill(rect(b.x + 11.0 + 10.0 * i as f32, cy - 3.5, 7.0, 7.0), t.radius(3.5), if i == 0 { t.fg } else { t.accent });
            }
            line(b.mid().0 - 13.0, 26.0);
            for i in 0..3 {
                p.fill(rect(b.right() - 16.0 - 9.0 * i as f32, cy - 2.5, 5.0, 5.0), 2.5, t.fg);
            }
        }
        _ => {
            for i in 0..5 {
                p.fill(rect(b.x + 9.0 + 14.0 * i as f32, cy - 5.0, 10.0, 10.0), t.radius(4.0), if i == 0 { t.fg } else { t.accent });
            }
            line(b.right() - 30.0, 21.0);
        }
    }
}
fn shape_pic(a: &App, kind: &str) -> El {
    let (t, q, kind) = (a.theme.clone(), a.ptheme.radius(13.0), kind.to_string());
    let s = scene(a, &t);
    draw(move |p, r, _, _| {
        s.wall(p, r, q);
        window(p, rect(r.x + r.w * 0.24, r.y + r.h * 0.27, r.w * 0.52, r.h * 0.4), t.light);
        dock_at(&s, p, &t, r, &kind, q, 1.0);
    })
}
/// when the dock is in sight, for the shape it has now
fn when_pic(a: &App, how: &str) -> El {
    let (t, q, how, kind) = (a.theme.clone(), a.ptheme.radius(13.0), how.to_string(), a.cfg.layout.clone());
    let s = scene(a, &t);
    draw(move |p, r, _, _| {
        s.wall(p, r, q);
        let top = kind == "top";
        let (x, w) = (r.x + r.w * 0.2, r.w * 0.6);
        p.clip(r, || match how.as_str() {
            // the window stops at the dock
            "always" => {
                window(p, rect(x, r.y + if top { 24.0 } else { 9.0 }, w, r.h - 44.0), t.light);
                dock_at(&s, p, &t, r, &kind, q, 1.0);
            }
            // the window reaches the side of the screen: the dock is going away
            "smart" => {
                dock_at(&s, p, &t, r, &kind, q, 0.55);
                window(p, rect(x, r.y + if top { 4.0 } else { 9.0 }, w, r.h - 13.0), t.light);
            }
            // it comes out where the pointer touches the edge
            _ => {
                dock_at(&s, p, &t, r, &kind, q, 0.6);
                let (cx, cy) = (r.mid().0 + 20.0, if top { r.y + 9.0 } else { r.bottom() - 11.0 });
                for (g, c) in [(11.0, white(0.18)), (6.5, white(0.35)), (3.5, white(1.0))] {
                    p.fill(rect(cx - g, cy - g, g * 2.0, g * 2.0), g, c);
                }
            }
        });
    })
}
/// a piece of the open panel over the wallpaper
fn panel_pic(a: &App, cfg: &Config) -> El {
    let (t, q) = (Theme::new(cfg, a.seed), a.ptheme.radius(11.0));
    let (s, c) = (scene(a, &t), t.panel());
    draw(move |p, r, _, _| {
        s.wall(p, r, q);
        // the bar, and the panel over it
        s.shape(p, &t, r, rect(r.x + 13.0, r.bottom() - 19.0, r.w - 26.0, 12.0), t.radius(4.0));
        let b = rect(r.x + 13.0, r.y + 9.0, r.w - 26.0, r.h - 32.0);
        s.shape(p, &t, r, b, t.radius(8.0));
        let k = rect(b.x + 6.0, b.y + 6.0, b.w * 0.42, b.h - 12.0);
        p.fill(k, c.radius(5.0), c.card_hi);
        p.fill(rect(k.x + 6.0, k.y + 7.0, k.w - 16.0, 3.5), 1.75, c.fg);
        p.fill(rect(k.x + 6.0, k.y + 14.5, k.w - 24.0, 3.0), 1.5, c.faint);
        let x = k.right() + 7.0;
        let w = b.right() - 8.0 - x;
        p.fill(rect(x, b.y + 9.0, 11.0, 11.0), 5.5, c.accent_bg);
        p.fill(rect(x + 15.0, b.y + 9.0, 11.0, 11.0), 5.5, c.track);
        p.fill(rect(x, b.bottom() - 13.0, w, 4.0), 2.0, c.track);
        p.fill(rect(x, b.bottom() - 13.0, w * 0.6, 4.0), 2.0, c.fill);
    })
}
/// three of the user's own apps
fn icons_pic(a: &App, mode: &str, z: f32) -> El {
    let t = &a.theme;
    let style = look::style(&a.cfg, mode, a.seed);
    let mut apps: Vec<String> = a.d.bars.first().map(|b| b.items.iter().map(|i| i.path.clone()).collect()).unwrap_or_default();
    for p in [r"C:\Windows\explorer.exe", r"C:\Windows\regedit.exe", r"C:\Windows\System32\cmd.exe"] {
        if !apps.iter().any(|x| x.eq_ignore_ascii_case(p)) {
            apps.push(p.into());
        }
    }
    let n = (30.0 * z).round();
    let v = apps.iter().take(3).map(|p| match a.icons.sample(p, n as u32, style.clone()) {
        Some(i) => pic(&i, n / z, n / z),
        None => el(Dir::Stack).sq(n / z),
    });
    row(v.collect()).center().gap(8.0).radius(a.ptheme.radius(13.0)).bg(plain(t))
}
/// the colour of the panel without what shows through it
fn plain(t: &Theme) -> C {
    if t.glass { rgb(0x1c1f27) } else { t.base.a(1.0) }
}
fn controls_pic(a: &App, mode: &str) -> El {
    let t = Theme::new(&with(a, "controls", mode), a.seed).panel();
    let q = a.ptheme.radius(13.0);
    draw(move |p, r, _, _| {
        p.fill(r, q, plain(&t));
        let (x, cy) = (r.x + 31.0, r.mid().1);
        let disc = rect(x - 16.0, cy - 16.0, 32.0, 32.0);
        match t.ctl {
            Controls::Glyph => {}
            Controls::Outline => p.stroke(disc, (16.0, 16.0), 1.5, t.fg),
            _ => p.fill(disc, 16.0, t.accent_bg),
        }
        p.icon("wifi", 17.0, x, cy, if t.bare() { t.fg } else { t.accent_fg });
        let (l, w) = (r.x + 57.0, r.w - 71.0);
        let y = cy - 9.0;
        let heard = rect(l, y - 4.0, w * 0.6, 8.0);
        if t.ctl == Controls::Outline {
            hollow(p, rect(l + w * 0.6 + 3.0, y - 4.0, w * 0.4 - 3.0, 8.0), 4.0, t.ring.unwrap_or(t.track), false);
        } else {
            p.fill(rect(l, y - 4.0, w, 8.0), 4.0, t.track);
        }
        if t.ctl == Controls::Outline { hollow(p, heard, 4.0, t.fill, true) } else { p.fill(heard, 4.0, t.fill) }
        pill_dot(p, &t, rect(l, cy + 3.0, 34.0, 17.0), 1.0);
    })
}

type Pic<'a> = &'a dyn Fn(&str) -> El;
fn all(a: &App, key: &'static str, cur: &str, h: f32, opts: &[(&'static str, &str)], f: Pic) -> Vec<El> {
    opts.iter().map(|(v, l)| tile(a, key, v, l, cur == *v, h, f(v))).collect()
}
/// lightness, strength, hue
type Lch = (f32, f32, f32);
/// a line to choose one of the three sides of a colour: `paint` gives the colour at each point, `set` the new one
fn picker(t: &Theme, key: &'static str, name: &str, now: Lch, v: f32, paint: impl Fn(f32) -> C + 'static, set: impl Fn(Lch, f32) -> Lch + 'static) -> El {
    let q = t.radius(7.0);
    let (ring, here) = (if t.light { black(0.45) } else { white(1.0) }, oklch(now.0, now.1, now.2));
    let bar = draw(move |p, r, _, _| {
        const N: usize = 18;
        let l = rect(r.x, r.mid().1 - 7.0, r.w, 14.0);
        let w = l.w / N as f32;
        for i in 0..N {
            let (from, to) = (paint(i as f32 / N as f32), paint((i + 1) as f32 / N as f32));
            let one = rect(l.x + w * i as f32, l.y, w + if i + 1 < N { 0.6 } else { 0.0 }, l.h);
            if i == 0 || i == N - 1 {
                // the two ends are round: drawn wider, and cut
                let half = rect(if i == 0 { l.x } else { l.x + l.w / 2.0 }, l.y, l.w / 2.0, l.h);
                p.clip(one, || p.fill(half, q, from.mix(to, 0.5)));
            } else {
                p.gradient(one, (0.0, 0.0), from, to, true);
            }
        }
        let x = l.x + 8.0 + v * (l.w - 16.0);
        let c = rect(x - 9.0, l.mid().1 - 9.0, 18.0, 18.0);
        p.shadow(c, 9.0, 1.0, 5.0, 0.4);
        p.fill(c, 9.0, ring);
        p.fill(c.grow(-2.5), 6.5, here);
    });
    let bar = bar.h(22.0).grow(1.0).min_w(60.0).key(key).drag(move |a, e| {
        let own = set(now, e.along(8.0).clamp(0.0, 1.0));
        a.set.own = Some(own);
        let hex = oklch(own.0, own.1, own.2).to_hex();
        // the rest of the dock follows when it is let go: the icons are drawn anew each time
        if e.phase == Phase::Up { settings::own_color(a, &hex) } else { panel::set_text(a, "hex", &hex) }
        a.dirty();
    });
    row(vec![text(name).size(11.5).color(t.dim).w(66.0), bar]).gap(8.0)
}
/// the colour chosen by hand: its three sides, some ready ones, its code
fn mixer(a: &App) -> El {
    let t = &a.ptheme;
    let now = a.set.own.unwrap_or_else(|| C::hex(&a.cfg.accent_color).unwrap_or(look::BLUE).lch());
    let (l, s, h) = now;
    let mine = oklch(l, s, h);
    // the two tones it gives, one on the other as in the icons
    let (sign, plate) = signs(mine, true, t.light);
    let q = t.radius(14.0);
    let shown = draw(move |p, r, _, _| {
        p.fill(r, q, plate);
        p.fill(rect(r.mid().0 - 17.0, r.mid().1 - 17.0, 34.0, 34.0), 17.0, sign);
    });
    let lines = col(vec![
        picker(t, "own:hue", "Color", now, h / 360.0, |v| oklch(0.74, 0.14, v * 360.0), |o, v| (o.0, o.1, (v * 360.0).min(359.9))),
        picker(t, "own:strong", "Strength", now, (s / 0.2).min(1.0), move |v| oklch(l, v * 0.2, h), |o, v| (o.0, v * 0.2, o.2)),
        picker(t, "own:light", "Lightness", now, ((l - 0.5) / 0.36).clamp(0.0, 1.0), move |v| oklch(0.5 + v * 0.36, s, h), |o, v| (0.5 + v * 0.36, o.1, o.2)),
    ]);
    const READY: [u32; 10] = [0xff5c6c, 0xff8a4c, 0xf5b93d, 0x5ecb6b, 0x2fc4b2, 0x3fa9f5, 0x5b7cff, 0x8b6cff, 0xd56bdc, 0x9aa3b2];
    let mut v: Vec<El> = READY
        .iter()
        .map(|n| {
            let (c, hex) = (rgb(*n), rgb(*n).to_hex());
            let on = hex == a.cfg.accent_color;
            let e = row(vec![el(Dir::Stack).sq(18.0).radius(9.0).bg(c)]).center().sq(26.0).radius(13.0).when(on, |e| e.ring(1.8, t.fg));
            e.press(0.9).key(format!("own:{hex}")).click(move |a, _| {
                a.set.own = None;
                settings::own_color(a, &hex)
            })
        })
        .collect();
    v.push(el(Dir::Stack).grow(1.0));
    v.push(txt(t, a.panel.focus == Some("hex"), row(vec![field(a, "hex", "#8b6cff", 12.0)])).pad(5.0, 11.0).w(96.0).key("hexbox"));
    col(vec![row(vec![shown.w(120.0).h(74.0), lines.gap(4.0).grow(1.0)]).gap(16.0), row(v).gap(4.0)]).gap(8.0).pad(8.0, 10.0)
}
/// when the dock is in sight (in Behavior)
pub fn when(a: &App) -> El {
    let c = &a.cfg;
    let key = if c.full() { "topVisibility" } else { "visibility" };
    let says = match c.shows() {
        "always" => "it never goes away, except in full screen",
        "hover" => "it comes out when the pointer touches the edge of the screen",
        _ => "it makes room when a window needs its place",
    };
    group(&a.ptheme, "Show the dock", says, 3, all(a, key, c.shows(), 84.0, &[("always", "Always"), ("smart", "Hide behind apps"), ("hover", "On hover")], &|v| when_pic(a, v)))
}
pub fn layout(a: &App) -> Vec<El> {
    let (t, c) = (&a.ptheme, &a.cfg);
    let says = match c.layout.as_str() {
        "notch" => "a small notch that opens into everything",
        "top" => "a thin bar across the top of the screen",
        "bottom" => "a thin bar across the bottom of the screen",
        _ => "a floating bar with all your apps",
    };
    let shape = group(t, "Shape", says, 4, all(a, "layout", &c.layout, if c.full() { 88.0 } else { 104.0 }, &[("bottom", "Bar at the bottom"), ("top", "Bar on top"), ("floating", "Dock"), ("notch", "Notch")], &|v| shape_pic(a, v)));
    let size = seg(t, &[("0.9", "90%"), ("1", "100%"), ("1.15", "115%"), ("1.3", "130%")], &c.scale.to_string(), true, |a, v| dock::save(a, json!({ "scale": v.parse::<f64>().unwrap_or(1.0) })));
    let mut v = vec![settings::line(t, "Size", "", size.key("seg:scale"))];
    if c.full() {
        v.push(settings::choose(a, "barSize", "Bar thickness", "", &[("thin", "Thin"), ("normal", "Normal"), ("tall", "Tall")]));
    }
    v.push(settings::choose(a, "corners", "Corners", "", &[("default", "Default"), ("rounded", "Rounder"), ("square", "Square")]));
    v.push(if c.full() { settings::flag(a, "barFloat", "Space around the bar", "") } else { settings::flag(a, "snapEdge", "Attached to the edge", "") });
    if c.full() {
        v.push(settings::flag(a, "barIslands", "Three islands", "Apps, time and controls, each on its own"));
    }
    vec![shape, settings::list(t, v)]
}
pub fn theme(a: &App) -> Vec<El> {
    let (t, c) = (&a.ptheme, &a.cfg);
    let says = match c.theme.as_str() {
        "nimbus" => "true black, dark on OLED screens",
        "white" => "white, with dark words",
        _ => "the wallpaper shows through, blurred",
    };
    let glass = c.theme == "glass";
    let h = if glass { 76.0 } else { 100.0 }; // all of it in sight, without scrolling
    let mut v = vec![group(t, "Style", says, 3, all(a, "theme", &c.theme, h, &[("nimbus", "Black"), ("white", "White"), ("glass", "See-through")], &|v| panel_pic(a, &with(a, "theme", v))))];
    if glass {
        let kinds = look::BLURS.map(|b| (b.id, b.name));
        v.push(group(t, "Blur", look::BLURS[look::blur_of(c)].says, 3, all(a, "blur", &c.blur, h, &kinds, &|v| panel_pic(a, &with(a, "blur", v)))));
    }
    let (key, now) = if glass { ("glassTransparency", c.glass_transparency) } else { ("transparency", c.transparency) };
    let bar = slider(t, "clear", now, false, None, move |a, v, ph| {
        let v = (v.clamp(0.0, 1.0) * 100.0).round() / 100.0;
        if ph == Phase::Up {
            let now = if glass { a.cfg.glass_transparency } else { a.cfg.transparency };
            return dock::save(a, json!({ key: (now as f64 * 100.0).round() / 100.0 }));
        }
        // seen at once, written down when it is let go
        if glass { a.cfg.glass_transparency = v } else { a.cfg.transparency = v }
        a.theme = Theme::new(&a.cfg, a.seed);
        a.ptheme = a.theme.panel();
        a.dirty();
    });
    let body = row(vec![bar.named("Transparency").w(210.0), text(format!("{:.0}%", now * 100.0)).size(11.5).bold().end().w(38.0)]).gap(8.0);
    v.push(settings::list(t, vec![settings::line(t, "Transparency", if glass { "How much of the wallpaper is seen" } else { "Of the bar; the panels stay easy to read" }, body)]));
    v
}
/// which colour, then what takes it: two switches that don't touch each other
pub fn color(a: &App) -> Vec<El> {
    let (t, c) = (&a.ptheme, &a.cfg);
    let says = match c.accent.as_str() {
        "wallpaper" => "It changes when the wallpaper does",
        "own" => if t.light { "The light tone goes under the icons, the dark one draws them" } else { "The dark tone goes under the icons, the light one draws them" },
        _ => "",
    };
    let from = seg(t, &[("wallpaper", "From the wallpaper"), ("own", "My color"), ("blue", "Blue")], &c.accent, true, |a, v| {
        if v == "own" {
            // the first time it starts from the colour there is now
            let hex = if a.cfg.raw["accentPicked"] == true { a.cfg.accent_color.clone() } else { a.seed.to_hex() };
            return settings::own_color(a, &hex);
        }
        dock::save(a, json!({ "accent": v }))
    });
    let mut first = vec![settings::line(t, "Color", says, from.key("seg:accent"))];
    if c.accent == "own" {
        first.push(mixer(a));
    }
    let takes = |key: &'static str, now: &str, l: &str| {
        let on = now == "themed";
        settings::on_off(t, key, on, l, "", move |a| dock::save(a, json!({ key: if on { "original" } else { "themed" } })))
    };
    vec![
        settings::list(t, first),
        settings::head("Use it on"),
        settings::list(t, vec![takes("iconTheme", &c.icon_theme, "App icons"), takes("controls", &c.controls, "Buttons and sliders")]),
    ]
}
pub fn icons(a: &App) -> Vec<El> {
    let (t, c) = (&a.ptheme, &a.cfg);
    let z = a.wins[a.panel.open.unwrap_or(a.main_win())].z;
    let kinds = [("original", "Original"), ("themed", "Themed"), ("glyph", "Symbols"), ("outline", "Outline")];
    let says = |v: &str| match v {
        "themed" => "in the color chosen in Color",
        "glyph" => "plain, without a background",
        "outline" => "only the contours",
        _ => "as they are",
    };
    vec![
        group(t, "App icons", says(&c.icon_theme), 4, all(a, "iconTheme", &c.icon_theme, 100.0, &kinds, &|v| icons_pic(a, v, z))),
        group(t, "Buttons and sliders", says(&c.controls), 4, all(a, "controls", &c.controls, 100.0, &kinds, &|v| controls_pic(a, v))),
    ]
}
