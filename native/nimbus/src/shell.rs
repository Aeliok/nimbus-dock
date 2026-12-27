//! The shape: the bar (or the notch) and the panel are the same one, which grows, shrinks and slides away
use crate::app::App;
use crate::bar::{self, bounce, px};
use crate::color::*;
use crate::gfx::*;
use crate::theme::{Controls, Corners, Theme};
use crate::ui::*;
use crate::*;

/// light spreading from two corners, in the colour of the cover
fn album(p: &Painter, r: R, q: (f32, f32), c: C, k: (f32, f32)) {
    p.glow(r, q, (r.x, r.bottom()), (r.w * 1.2 * 0.6, r.h * 1.6 * 0.6), c.a(k.0));
    p.glow(r, q, (r.right(), r.y), (r.w * 0.8 * 0.7, r.h * 1.4 * 0.7), c.a(k.1));
}
/// what the bar, the panel and the notch are painted with. `edge`: how much of the panels' thin
/// contour shows: none around the bar, the dock and the notch. `flat`: attached to the side of the screen, without a shadow
fn ground(a: &App, i: usize, ui: &Ui, r: R, q: (f32, f32), edge: f32, flat: bool) -> El {
    let t = a.theme.clone();
    let art = a.media.art_c;
    let ch = |n: &str, v: f32| ui.to(&format!("art{n}"), v, 800.0, Ease::Linear);
    let art = C { r: ch("r", art.r), g: ch("g", art.g), b: ch("b", art.b), a: 1.0 };
    let glass = a.look.glass.clone().filter(|_| t.glass);
    let (w, s) = (&a.wins[i], a.screens[a.wins[i].screen].r);
    let desk = rect((s[0] - w.at[0]) as f32 / w.z, (s[1] - w.at[1]) as f32 / w.z, (s[2] - s[0]) as f32 / w.z, (s[3] - s[1]) as f32 / w.z);
    draw(move |p, _, _, _| {
        if t.light {
            p.halo.set(Some(white(0.5)));
        }
        let (dy, blur, k) = if t.glass { (10.0, 34.0, 0.28) } else { (8.0, 26.0, 0.42) };
        let shadow = || p.shadow(r, q.0, dy, blur, k);
        // through a see-through shape its own shadow would show
        if flat {
        } else if glass.is_none() && t.base.a < 1.0 {
            p.outside(r, q, shadow)
        } else {
            shadow()
        }
        match &glass {
            Some(g) => p.through(g, desk, r, q),
            None => p.fill_shape(r, q, t.base),
        }
        let k = if t.glass || t.ctl == Controls::Themed { (0.5, 0.22) } else { (0.55, 0.25) };
        if t.glass {
            // a floating dock becomes its panel: one shade turns into the other as it grows
            p.fill_shape(r, q, t.bar_tint.mix(t.tint, ((r.h - 70.0) / 130.0).clamp(0.0, 1.0)));
            if t.light && !t.album {
                p.sheen(r, q, r.h * 0.3, white(0.14));
            }
        }
        if t.album {
            album(p, r, q, art, k);
        }
        if edge > 0.0 {
            p.stroke(r, q, p.px(), t.edge.fade(edge));
        }
    })
    .at(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
    .inert(true)
}

pub fn gap(a: &App, z: f32) -> f32 {
    if a.cfg.snap_edge { 0.0 } else { px(z, 8.0) }
}
/// the room between the wide bar and what opens from it
pub const BELOW: f32 = 8.0;
pub fn view(a: &App, i: usize, ui: &Ui) -> (El, R) {
    a.bar(i).unwrap().band.set(R::default());
    if a.cfg.full() {
        return wide(a, i, ui);
    }
    let w = &a.wins[i];
    let z = w.z;
    let (vw, vh) = (w.at[2] as f32 / z, w.at[3] as f32 / z);
    let (b, t) = (a.bar(i).unwrap(), &a.theme);
    let open = a.panel.open == Some(i);
    let cx = Cx { g: &a.g, z, ui };
    let gap = gap(a, z);
    // whole real pixels, an even number across: the shape is centred, and its edges never fall between two of them
    let whole = |s: (f32, f32)| ((s.0 * z / 2.0 - 0.05).ceil() * 2.0 / z, (s.1 * z - 0.05).ceil() / z);

    let slide = ui.to("hide", b.hidden as u8 as f32, if b.hidden { 260.0 } else { 420.0 }, if b.hidden { Ease::Exit } else { Ease::Glide });
    let seen = ui.to("seen", !b.hidden as u8 as f32, if b.hidden { 260.0 } else { 160.0 }, Ease::Linear);
    let seen = if b.hidden { (seen * 2.6).min(1.0) } else { seen };
    // one face comes while the other goes
    let face = |k: &str, on: bool| {
        let v = ui.to(k, on as u8 as f32, if on { 250.0 } else { 120.0 }, Ease::Linear);
        let s = ui.to(&format!("{k}/s"), if on { 1.0 } else { 0.97 }, if on { 440.0 } else { 360.0 }, if on { Ease::Glide } else { Ease::Settle });
        (if on { ((v - 0.2) / 0.8).max(0.0) } else { v }, s)
    };
    let (fb, fp) = (face("bar", !open), face("panel", open));
    let mut faces = Vec::new();
    let mut size = (0.0, 0.0);
    let dress = |e: El, n: (f32, f32), f: (f32, f32), on: bool| e.w(n.0).h(n.1).at(None, None, Some(0.0), None).opacity(f.0).inert(!on).shift(0.0, n.1 / 2.0 * (1.0 - f.1), f.1);
    if !open || fb.0 > 0.0 {
        let e = if a.cfg.notch() { pill(a, i, ui) } else { bar::face(a, i, ui, !open && !b.hidden) };
        let n = whole(e.natural(&cx));
        if !open {
            size = n;
            b.goal.set(rect((vw - n.0) / 2.0, vh - gap - n.1, n.0, n.1));
        }
        let e = stack(vec![e]);
        faces.push(dress(e, n, fb, !open));
    }
    if open || fp.0 > 0.0 {
        let e = panel::face(a, i, ui, vw, open);
        let n = whole(e.natural(&cx));
        if open {
            size = n;
        }
        faces.push(dress(stack(vec![e]), n, fp, open));
    }
    let (ms, ease) = if open { (440.0, Ease::Glide) } else { (360.0, Ease::Settle) };
    let (sw, sh) = (ui.to("w", size.0, ms, ease), ui.to("h", size.1, ms, ease));
    let radius = t.outer(match (open, t.glass, a.cfg.notch()) { (true, true, _) if t.light => 34.0, (true, ..) => 28.0, (_, true, true) => 23.0, (_, true, _) => 25.0, (_, _, true) => 22.0, _ => 24.0 });
    let q = ui.to("r", radius, ms, ease).min(sh / 2.0);
    let radii = (q, if a.cfg.snap_edge { 0.0 } else { q });
    let r = rect((vw - sw) / 2.0, vh - gap - sh + slide * (sh + 16.0), sw, sh);

    let mut all = Vec::new();
    if slide < 1.0 {
        let mut hold = stack(faces).w(r.w).h(r.h).at(Some(r.y), None, None, Some(r.x)).clip().radius(radii.0);
        hold.radius_b = Some(radii.1);
        all.push(stack(vec![ground(a, i, ui, r, radii, ui.to("edge", open as u8 as f32, ms, Ease::Linear), false), hold]).at(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).opacity(seen));
    }
    let spot = match (b.hidden, a.cfg.notch()) {
        (true, _) => island::Spot { from: (110.0, 20.0), off0: -34.0, off: 8.0, least: (0.0, 0.0), bar: None, sunk: 0.0, most: 460.0, same: false },
        (_, true) => island::Spot { from: (b.goal.get().w, b.goal.get().h), off0: gap, off: gap, least: (b.goal.get().w, 0.0), bar: None, sunk: 0.0, most: 460.0, same: !t.glass },
        // it rises out of the edge of the dock, when there is enough of it and it has a ground to share
        _ if !t.glass && size.0 >= 440.0 => {
            let edge = gap + size.1;
            island::Spot { from: (140.0, 26.0), off0: edge - 26.0, off: edge - 26.0, least: (0.0, 0.0), bar: Some(edge), sunk: 26.0, most: (size.0 - 76.0).min(460.0), same: true }
        }
        // from behind the dock, to just above it
        _ => island::Spot { from: (140.0, 30.0), off0: gap + size.1 - 36.0, off: gap + size.1 + 8.0, least: (0.0, 0.0), bar: None, sunk: 0.0, most: 460.0, same: false },
    };
    let behind = !b.hidden && !a.cfg.notch();
    if let Some((e, r)) = island::view(a, i, ui, spot) {
        b.band.set(r);
        all.insert(if behind { 0 } else { all.len() }, e);
    }
    (stack(all), if b.hidden { R::default() } else { r })
}
/// A bar as wide as the screen, at its top or bottom. It always stays where it is: the panel is a shape of its own that
/// comes out from behind it, near the button it was opened with.
fn wide(a: &App, i: usize, ui: &Ui) -> (El, R) {
    let w = &a.wins[i];
    let (z, vw, vh) = (w.z, w.at[2] as f32 / w.z, w.at[3] as f32 / w.z);
    let top = a.cfg.top();
    let (b, t) = (a.bar(i).unwrap(), &a.theme);
    let open = a.panel.open == Some(i);
    let cx = Cx { g: &a.g, z, ui };
    let full = |e: El| e.at(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    let slide = ui.to("hide", b.hidden as u8 as f32, if b.hidden { 260.0 } else { 420.0 }, if b.hidden { Ease::Exit } else { Ease::Glide });
    let high = px(z, a.cfg.thick().0);
    // detached from the edge it is round all over; else only on the side of the windows, and flat in the plain look
    let air = if a.cfg.bar_float { px(z, 6.0) } else { 0.0 };
    let q = if t.corners == Corners::Default && !a.cfg.bar_float { 0.0 } else { t.outer(high / 2.0) };
    let bar_q = if a.cfg.bar_float { (q, q) } else if top { (0.0, q) } else { (q, 0.0) };
    let (at, away) = if top { (air, -1.0) } else { (vh - high - air, 1.0) };
    let bar = rect(air, at + away * slide * (high + air + 12.0), vw - air * 2.0, high);
    b.goal.set(rect(air, at, bar.w, high));

    let mut all = Vec::new();
    let mut hot = if b.hidden { R::default() } else { bar };
    let o = ui.to("drop", open as u8 as f32, if open { 200.0 } else { 150.0 }, Ease::Linear);
    let k = ui.to("dropk", open as u8 as f32, if open { 420.0 } else { 200.0 }, if open { Ease::Glide } else { Ease::Exit });
    if open || o > 0.0 {
        let e = panel::face(a, i, ui, vw, open);
        let n = e.natural(&cx);
        let n = ((n.0 * z / 2.0 - 0.05).ceil() * 2.0 / z, (n.1 * z - 0.05).ceil() / z);
        let edge = air.max(10.0);
        let side = edge + (vw - n.0 - edge * 2.0) * a.panel.side;
        if o == 0.0 {
            [("w", n.0), ("h", n.1), ("px", side)].iter().for_each(|(k, v)| ui.set(k, *v));
        }
        let (sw, sh, x) = (ui.to("w", n.0, 440.0, Ease::Glide), ui.to("h", n.1, 440.0, Ease::Glide), ui.to("px", side, 440.0, Ease::Glide));
        let off = air + high + px(z, BELOW);
        let y = if top { off } else { vh - off - sh } + away * 26.0 * (1.0 - k);
        let r = rect((x * z).round() / z, y, sw, sh);
        let q = t.outer(if t.light { 34.0 } else { 28.0 });
        // it grows on the side away from the bar
        let e = stack(vec![e]).w(n.0).h(n.1).inert(!open);
        let e = if top { e.at(Some(0.0), None, None, Some(0.0)) } else { e.at(None, None, Some(0.0), Some(0.0)) };
        let hold = stack(vec![e]).w(r.w).h(r.h).at(Some(r.y), None, None, Some(r.x)).clip().radius(q);
        all.push(full(stack(vec![ground(a, i, ui, r, (q, q), 1.0, false), hold])).opacity(o));
        if open {
            b.band.set(bar);
            hot = r;
        }
    }
    if slide < 1.0 {
        let hold = stack(vec![bar::wide(a, i, ui, !b.hidden, bar.w, high)]).w(bar.w).h(high).at(Some(bar.y), None, None, Some(bar.x)).inert(b.hidden);
        all.push(full(stack(vec![ground(a, i, ui, bar, bar_q, 0.0, !a.cfg.bar_float), hold])));
    }
    // the time itself grows, from where it is in the bar
    let spot = if b.hidden {
        island::Spot { from: (110.0, 20.0), off0: -34.0, off: 8.0, least: (0.0, 0.0), bar: None, sunk: 0.0, most: 460.0, same: false }
    } else {
        let wide = w.tree.as_ref().and_then(|t| t.find("middle")).map_or(160.0, |e| e.rect.w);
        island::Spot { from: (wide, high - 7.0), off0: air + 3.5, off: air + 3.5, least: (0.0, high + 14.0), bar: (!t.glass).then_some(air + high), sunk: 0.0, most: 460.0, same: !t.glass }
    };
    if let Some((e, r)) = island::view(a, i, ui, spot) {
        if r.w > 0.0 {
            b.band.set(r);
        }
        all.push(e);
    }
    (stack(all), hot)
}

// ---------------------------------------------------------------- the notch
/// the cursor is on the notch, or where it will be once the panel has closed
pub fn over_pill(a: &App, i: usize) -> bool {
    a.cfg.notch() && a.bar(i).is_some_and(|b| a.wins[i].mouse.is_some_and(|m| b.goal.get().grow(6.0).has(m.0, m.1)))
}
fn pill(a: &App, i: usize, ui: &Ui) -> El {
    let (t, z, m) = (&a.theme, a.wins[i].z, &a.media);
    let art = m.art.as_ref().filter(|_| m.now.is_some());
    let mut v = Vec::new();
    if let Some(p) = art {
        v.push(pic(p, px(z, 30.0), px(z, 30.0)).cover().radius(t.radius(15.0)).key("pillart").click(|a, _| media::source(a)));
    }
    match &m.now {
        Some(n) => {
            let mut s = vec![text(&n.title).size(13.8).bold().shrink()];
            if !n.artist.is_empty() {
                s.push(text(format!("· {}", n.artist)).size(13.8).color(t.dim).shrink());
            }
            v.push(row(s).gap(4.0).shrink());
            v.push(eq(a, t, z));
        }
        None => {
            let w = sys::When::now();
            v.push(row(vec![text(w.hm()).size(13.8).bold(), text(format!("· {}", w.short())).size(13.8).color(t.dim)]).gap(4.0));
        }
    }
    v.extend(island::beside(a, i, 30.0));
    let mut e = row(v).gap(12.0).h(px(z, 44.0)).pads(0.0, 16.0, 0.0, if art.is_some() { 7.0 } else { 18.0 }).max_w(484.0).key("pill");
    if let Some(at) = a.d.landed.get("pill").map(|t0| ((a.now() - t0) / 340.0) as f32).filter(|v| *v < 1.0) {
        ui.keep();
        e = e.shift(0.0, 0.0, bounce(at, false).1);
    }
    // the notch grows into the island
    let e = e.opacity(ui.to("pillo", if island::up(a) && i == a.main_win() { 0.0 } else { 1.0 }, 150.0, Ease::Linear).max(0.012));
    e.click(|a, e| {
        stop_wait(a, e.win);
        panel::open(a, e.win, "home")
    })
    .right(|a, e| {
        stop_wait(a, e.win);
        pop::of_bar(a, e)
    })
    .hover(|a, e, on| {
        stop_wait(a, e.win);
        let i = e.win;
        if on && a.panel.open.is_none() && a.bar(i).is_some_and(|b| !b.rests && !b.hidden) {
            let id = a.after(180.0, move |a| {
                a.bar_mut(i).unwrap().notch_t = 0;
                if a.panel.open.is_none() {
                    panel::open_hover(a, i);
                }
            });
            a.bar_mut(i).unwrap().notch_t = id;
        }
    })
    .wheel(|a, e| bar::volume(a, e.win, e.delta, e.rect))
}
pub fn stop_wait(a: &mut App, i: usize) {
    if let Some(mut t) = a.bar_mut(i).map(|b| std::mem::take(&mut b.notch_t)) {
        a.work.cancel(&mut t);
    }
}
/// four bars that dance: with the sound itself when Windows tells how loud it is
fn eq(a: &App, t: &Theme, z: f32) -> El {
    let (lv, live, playing) = (a.media.lv, a.media.meter, a.media.now.as_ref().is_some_and(|m| m.playing));
    let c = if t.ctl == Controls::Themed { t.accent } else { bright(a.media.art_c) };
    let w = px(z, 2.3);
    draw(move |p, r, _, ui| {
        if playing {
            ui.keep();
        }
        for n in 0..4 {
            let to = if live {
                0.18 + 0.82 * lv[n]
            } else if playing {
                let at = ((ui.now.get() / 1000.0 + [0.0, 0.3, 0.6, 0.15][n]) % 1.0) as f32;
                0.625 - 0.375 * (at * std::f32::consts::TAU).cos()
            } else {
                0.3
            };
            let k = ui.to(&format!("eq{n}"), to, 70.0, Ease::Linear);
            let h = 16.0 * k;
            p.fill(rect(r.x + n as f32 * 2.0 * w, r.mid().1 - h / 2.0, w, h), w / 2.0, c);
        }
    })
    .w(w * 7.0)
    .h(16.0)
}
/// a colour lively enough to stand on black
fn bright(c: C) -> C {
    let k = |v: f32| v * 1.8;
    let (r, g, b) = (k(c.r), k(c.g), k(c.b));
    let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let s = |v: f32| (l + (v - l) * 1.2).clamp(0.0, 1.0);
    C { r: s(r), g: s(g), b: s(b), a: 1.0 }
}
