//! The shape: the bar (or the notch) and the panel are the same one, which grows, shrinks and slides away
use crate::app::App;
use crate::bar::{self, bounce, px};
use crate::color::*;
use crate::gfx::*;
use crate::theme::{Controls, Corners, Theme};
use crate::ui::*;
use crate::*;

/// what is seen through the glass, and where all of it is
pub fn behind(a: &App, i: usize) -> (Option<Img>, R) {
    let (w, s) = (&a.wins[i], a.screens[a.wins[i].screen].r);
    let desk = rect((s[0] - w.at[0]) as f32 / w.z, (s[1] - w.at[1]) as f32 / w.z, (s[2] - s[0]) as f32 / w.z, (s[3] - s[1]) as f32 / w.z);
    (a.look.glass.clone().filter(|_| a.theme.glass), desk)
}
/// what the bar, the panel and the notch are painted with. `edge`: how much of the panels' thin
/// contour shows: none around the bar, the dock and the notch. `flat`: attached to the side of the screen, without a shadow. `fused`: it grows out of the bar, and
/// has the shade of the bar however large it is
pub fn ground(a: &App, i: usize, r: R, q: (f32, f32), edge: f32, flat: bool, fused: bool) -> El {
    // a floating dock becomes its panel: one shade turns into the other as it grows
    let shade = a.theme.bar.mix(a.theme.base, if fused { 0.0 } else { grown(r.h) });
    ground_in(a, i, r, q, edge, flat, shade)
}
fn grown(h: f32) -> f32 {
    ((h - 70.0) / 130.0).clamp(0.0, 1.0)
}
fn ground_in(a: &App, i: usize, r: R, q: (f32, f32), edge: f32, flat: bool, shade: C) -> El {
    let t = a.theme.clone();
    let (glass, desk) = behind(a, i);
    draw(move |p, _, _, _| {
        let (dy, blur, k) = if t.glass { (10.0, 34.0, 0.28) } else { (8.0, 26.0, 0.42) };
        let shadow = || p.shadow(r, q.0, dy, blur, k);
        // through a see-through shape its own shadow would show
        if flat {
        } else if glass.is_none() && shade.a < 1.0 {
            p.outside(r, q, shadow)
        } else {
            shadow()
        }
        if let Some(g) = &glass {
            p.through(g, desk, r, q);
        }
        p.fill_shape(r, q, shade);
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
/// how the dock takes its own size back; what stands on it moves the same way
pub const BACK: (f32, f32) = (400.0, 1.0);
/// the room between the wide bar and what opens from it
pub const BELOW: f32 = 8.0;
pub fn view(a: &App, i: usize, ui: &Ui) -> (El, R) {
    a.bar(i).unwrap().band.set(R::default());
    a.bar(i).unwrap().islands.set(None);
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
    // the panel sinks back into the dock, as a drop (liquid.rs)
    let melt = liquid::melt(ui, "dockm", open || b.goal.get().h <= 0.0);
    let (less, clear) = liquid::held(melt);
    let mut faces = Vec::new();
    let mut size = (0.0, 0.0);
    let mut hung = None;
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
    if open || fp.0 > 0.0 || (melt < 1.0 && clear > 0.0 && a.panel.mode_at > 0.0) {
        let e = panel::face(a, i, ui, vw, open);
        let n = whole(e.natural(&cx));
        if open {
            size = n;
        }
        hung = Some((e, n));
    }
    let (ms, ease) = if open { (440.0, Ease::Glide) } else { (360.0, Ease::Settle) };
    let (sms, damp) = if open { (460.0, 0.88) } else { BACK };
    let (sw, sh) = (ui.spring("w", size.0, sms, damp), ui.spring("h", size.1, if open { sms } else { 520.0 }, damp));
    if let Some((mut e, n)) = hung {
        let hangs = open && panel::turned(a);
        // the strip of the notch stays at the bottom
        let mut n = n;
        if hangs && a.cfg.notch() {
            if let Some(s) = e.kids.pop() {
                e.kids.push(stack(vec![s]).mar(sh - n.1, 0.0, 0.0, 0.0));
                n.1 = sh;
            }
        }
        let e = dress(stack(vec![e]), n, if open { (fp.0 * clear, fp.1 * less) } else { (clear, less) }, open);
        // from one section to another its top is what holds it: the size follows, nothing jumps
        faces.push(if hangs { e.at(Some(0.0), None, None, None) } else { e });
    }
    let radius = t.outer(match (open, t.glass, a.cfg.notch()) { (true, ..) => 28.0, (_, true, true) => 23.0, (_, true, _) => 25.0, (_, _, true) => 22.0, _ => 24.0 });
    let q = ui.to("r", radius, ms, ease).min(sh / 2.0);
    let radii = (q, if a.cfg.snap_edge { 0.0 } else { q });
    let r = rect((vw - sw) / 2.0, vh - gap - sh + slide * (sh + 16.0), sw, sh);
    // back from the panel it lands, and quivers
    let quiver = liquid::quiver(ui, "land", open);
    let (qw, qh) = (sw + quiver * if a.cfg.notch() { 14.0 } else { 18.0 }, sh - quiver * 5.0);
    let r = rect((vw - qw) / 2.0, r.bottom() - qh, qw, qh);

    let mut all = Vec::new();
    if slide < 1.0 {
        let mut hold = stack(faces).w(r.w).h(r.h).at(Some(r.y), None, None, Some(r.x)).clip().radius(radii.0);
        hold.radius_b = Some(radii.1);
        let edge = ui.to("edge", open as u8 as f32, ms, Ease::Linear);
        // the dock itself, and what is still above it
        let base = b.goal.get().h.min(r.h);
        let above = r.h - base;
        let mut under = Vec::new();
        if melt > 0.0 && above > 0.5 {
            let turn = q.min(base / 2.0) * melt;
            let line = r.bottom() - base;
            let shade = t.bar.mix(t.base, grown(r.h));
            let d = liquid::Drop { r: rect(r.x, r.y, r.w, above), q: q.min(above), melt, line, top: false, room: (-turn, -turn), wave: false, deep: 0.0 };
            under.push(d.shade(rect(0.0, 0.0, vw, line), if t.sheer() { 0.0 } else { 0.42 * (above / 90.0).min(1.0) }));
            under.push(ground_in(a, i, rect(r.x, line, r.w, base), (turn, radii.1), 0.0, false, shade));
            under.push(d.ground(a, i, shade, 0.0));
            hold.cut = Some(liquid::Drop { deep: base, ..d }.outline());
        } else {
            under.push(ground(a, i, r, radii, edge, false, false));
        }
        under.push(hold);
        all.push(stack(under).at(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).opacity(seen));
    }
    let spot = match (b.hidden, a.cfg.notch() && !open) {
        (true, _) => island::Spot { from: (110.0, 20.0), off0: -34.0, off: 8.0, least: (0.0, 0.0), bar: None, flat: 0.0, sunk: 0.0, most: 460.0, same: false },
        (_, true) => island::Spot { from: (b.goal.get().w, b.goal.get().h), off0: gap, off: gap, least: (b.goal.get().w, 0.0), bar: None, flat: 0.0, sunk: 0.0, most: 460.0, same: !t.sheer() },
        // it rises out of the edge of the dock, when there is enough of it and it has a ground to share
        _ if !t.sheer() && size.0 >= 440.0 => {
            let edge = gap + size.1;
            island::Spot { from: (140.0, 26.0), off0: edge - 26.0, off: edge - 26.0, least: (0.0, 0.0), bar: Some(edge), flat: size.0 - 2.0 * t.outer(size.1 / 2.0), sunk: 26.0, most: (size.0 - 76.0).min(460.0), same: true }
        }
        // from behind the dock, to just above it
        _ => island::Spot { from: (140.0, 30.0), off0: gap + size.1 - 36.0, off: gap + size.1 + 8.0, least: (0.0, 0.0), bar: None, flat: 0.0, sunk: 0.0, most: 460.0, same: false },
    };
    let behind = !b.hidden && (!a.cfg.notch() || open);
    if let Some((e, r)) = island::view(a, i, ui, spot) {
        // over a game the mouse stays the game's
        b.band.set(if a.d.fullscreen && !open { R::default() } else { r });
        all.insert(if behind { 0 } else { all.len() }, e);
    }
    // the dock is still opening for the song, or closing after it
    let room = if open || fp.0 > 0.0 { island::song_w(a) } else if island::has_place(a, i) { island::song_w(a) + 8.0 - (size.0 - sw) } else { sw - size.0 };
    let room = room.clamp(0.0, island::song_w(a));
    if !a.cfg.notch() {
        let place = island::Place { at: island::place(a, i, (vw + sw) / 2.0, room), room, off: gap - slide * (sh + 16.0), high: vh - gap - b.goal.get().y };
        song(a, i, ui, place, &mut all, false);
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

    let (inside, parts) = bar::wide(a, i, ui, !b.hidden, bar.w, high);
    // the time, and what is at its two sides, each on a ground of its own
    let whole = |v: f32| (v * z).round() / z;
    let islands = a.cfg.bar_islands.then(|| parts.map(|(x, w)| rect(whole(bar.x + x), bar.y, whole(w), high)));
    b.islands.set(islands.map(|p| (bar, p)));
    let mut all = Vec::new();
    let mut hot = if b.hidden { R::default() } else { bar };
    let mut o = ui.to("drop", open as u8 as f32, if open { 200.0 } else { 640.0 }, Ease::Linear);
    if open || o > 0.0 {
        let e = panel::face(a, i, ui, vw, open);
        let n = e.natural(&cx);
        let n = ((n.0 * z / 2.0 - 0.05).ceil() * 2.0 / z, (n.1 * z - 0.05).ceil() / z);
        let edge = air.max(10.0);
        let side = a.panel.at.map_or(edge + (vw - n.0 - edge * 2.0) * a.panel.side, |x| (x - n.0 / 2.0).min(vw - edge - n.0).max(edge));
        if o == 0.0 {
            // out of the bar, or out of an island that was already there
            let r = a.panel.from.unwrap_or(rect(side + n.0 * 0.04, 0.0, n.0 * 0.92, n.1 * 0.72));
            [("w", r.w), ("h", r.h), ("px", r.x)].iter().for_each(|(k, v)| ui.jump(k, *v));
            if a.panel.from.is_some() {
                o = 1.0;
                ui.set("drop", 1.0);
                ui.jump("dropk", 1.0 - BELOW / 26.0);
            } else {
                ui.jump("dropk", 0.0);
            }
            ui.jump("dropm", 0.0);
        }
        // it goes back into the bar where its button is, as a drop (liquid.rs)
        let melt = liquid::melt(ui, "dropm", open);
        let (sw, sh, x) = if open {
            (ui.spring("w", n.0, 460.0, 0.88), ui.spring("h", n.1, 460.0, 0.88), ui.spring("px", side, 460.0, 0.88))
        } else {
            let (to, w) = (a.panel.at.unwrap_or(side + n.0 / 2.0), 120.0);
            (ui.spring("w", w, 600.0, 1.0), ui.spring("h", 0.0, 520.0, 1.0).max(0.0), ui.spring("px", to - w / 2.0, 600.0, 1.0))
        };
        let k = if open { ui.spring("dropk", 1.0, 440.0, 0.86) } else { ui.spring("dropk", 1.0, 360.0, 1.0) };
        let off = air + high + px(z, BELOW);
        let y = if top { off } else { vh - off - sh } + away * 26.0 * (1.0 - k);
        let r = rect((x * z).round() / z, y, sw, sh);
        let q = t.outer(28.0).min(sh / 2.0);
        let line = if top { bar.bottom() } else { bar.y };
        let drop = (melt > 0.0 && sh > 0.5).then(|| liquid::Drop { r, q, melt, line, top, room: (60.0, 60.0), wave: false, deep: 0.0 });
        let (size, clear) = liquid::held(melt);
        // it grows on the side away from the bar
        let e = stack(vec![e]).w(n.0).h(n.1).inert(!open).opacity(clear).shift(0.0, n.1 / 2.0 * (1.0 - size) * if top { -1.0 } else { 1.0 }, size);
        let left = Some(if melt > 0.0 { (r.w - n.0) / 2.0 } else { 0.0 });
        let e = if top || (open && panel::turned(a)) { e.at(Some(0.0), None, None, left) } else { e.at(None, None, Some(0.0), left) };
        let mut hold = stack(vec![e]).w(r.w).h(r.h).at(Some(r.y), None, None, Some(r.x)).clip().radius(q);
        hold.cut = drop.map(|d| d.outline());
        let (sheer, grown) = (t.sheer(), (sh / 90.0).min(1.0));
        let under = match drop {
            Some(d) => vec![d.shade(rect(0.0, 0.0, vw, vh), if sheer { 0.0 } else { 0.42 * grown }), d.ground(a, i, t.base.mix(t.bar, melt), 1.0)],
            None => vec![ground(a, i, r, (q, q), 1.0, false, false)],
        };
        if open || sh > 0.5 {
            all.push(full(stack(under.into_iter().chain([hold]).collect())).opacity(if open { o } else { (o * 5.0).min(1.0) }));
        }
        if !open {
            all.extend(liquid::ripples(a, i, r.mid().0, line, top, (r.mid().0 - bar.x - q, bar.right() - q - r.mid().0), 1.0 - o, 6.0));
        }
        if open {
            b.band.set(bar);
            hot = r;
        }
    }
    if slide < 1.0 {
        let hold = stack(vec![inside]).w(bar.w).h(high).at(Some(bar.y), None, None, Some(bar.x)).inert(b.hidden);
        let mut under = vec![];
        match islands {
            Some(p) if !a.cfg.bar_float => {
                let q = t.outer(if t.corners == Corners::Rounder { high / 2.0 } else { 12.0 });
                let q2 = if top { (0.0, q) } else { (q, 0.0) };
                // the corner of the screen stays full: those two begin outside of it
                let p = [rect(p[0].x - 20.0, p[0].y, p[0].w + 20.0, high), p[1], rect(p[2].x, p[2].y, p[2].w + 20.0, high)];
                for r in p {
                    if !t.square() {
                        under.push(island::joint(a, i, r, high, q, t.bar, top, (15.0, 15.0)));
                    }
                    under.push(ground(a, i, r, q2, 0.0, true, true));
                }
            }
            Some(p) => under.extend(p.map(|r| ground(a, i, r, bar_q, 0.0, false, true))),
            None => under.push(ground(a, i, bar, bar_q, 0.0, !a.cfg.bar_float, false)),
        }
        under.push(hold);
        all.push(full(stack(under)));
    }
    // the time itself grows, from where it is in the bar
    let spot = if b.hidden {
        island::Spot { from: (110.0, 20.0), off0: -34.0, off: 8.0, least: (0.0, 0.0), bar: None, flat: 0.0, sunk: 0.0, most: 460.0, same: false }
    } else if let Some(p) = islands {
        island::Spot { from: (p[1].w, high), off0: air, off: air, least: (p[1].w, high + 14.0), bar: None, flat: 0.0, sunk: 0.0, most: 460.0, same: !t.sheer() }
    } else {
        let wide = w.tree.as_ref().and_then(|t| t.find("middle")).map_or(160.0, |e| e.rect.w);
        island::Spot { from: (wide, high - 7.0), off0: air + 3.5, off: air + 3.5, least: (0.0, high + 14.0), bar: (!t.sheer()).then_some(air + high), flat: vw, sunk: 0.0, most: 460.0, same: !t.sheer() }
    };
    if let Some((e, r)) = island::view(a, i, ui, spot) {
        // with the panel open that place is the bar's; over a game the mouse stays the game's
        if r.w > 0.0 && !open && !a.d.fullscreen {
            b.band.set(r);
        }
        all.push(e);
    }
    let place = island::Place { at: island::place(a, i, bar.right(), island::song_w(a)), room: island::song_w(a), off: air - slide * (high + air + 12.0), high };
    song(a, i, ui, place, &mut all, open);
    (stack(all), hot)
}
fn song(a: &App, i: usize, ui: &Ui, place: island::Place, all: &mut Vec<El>, open: bool) {
    let Some((shade, e, r)) = island::beside_song(a, i, ui, place) else { return };
    // with the panel of the wide bar open that place is the bar's
    if r.w > 0.0 && !open {
        a.bar(i).unwrap().band.set(r);
    }
    all.insert(0, shade);
    all.push(e);
}

// ---------------------------------------------------------------- the notch
/// the cursor is on the notch, or where it will be once the panel has closed
pub fn over_pill(a: &App, i: usize) -> bool {
    a.cfg.notch() && a.bar(i).is_some_and(|b| a.wins[i].mouse.is_some_and(|m| b.goal.get().grow(6.0).has(m.0, m.1)))
}
fn pill(a: &App, i: usize, ui: &Ui) -> El {
    let (t, z, m) = (&a.theme, a.wins[i].z, &a.media);
    // paused, it says the time again, as a bar does
    let sings = island::sings(a);
    let art = m.art.as_ref().filter(|_| sings);
    // the notch wears the cover as the place of the song does in a bar
    let behind = media::worn(a, ui, sings);
    let over = media::over(t);
    let t = if behind.is_some() && !t.light { &over } else { t };
    let mut v = Vec::new();
    if let Some(p) = art {
        v.push(pic(p, px(z, 30.0), px(z, 30.0)).cover().radius(t.radius(15.0)).key("pillart").click(|a, _| media::source(a)));
    }
    match m.now.as_ref().filter(|_| sings) {
        Some(n) => {
            let mut s = vec![text(&n.title).size(13.8).bold().shrink()];
            if !n.artist.is_empty() {
                s.push(text(format!("· {}", n.artist)).size(13.8).color(t.dim).shrink());
            }
            v.push(row(s).gap(4.0).shrink());
            v.push(eq(a, t, z, false));
        }
        None => {
            let w = sys::When::now();
            v.push(row(vec![text(w.hm()).size(13.8).bold(), text(format!("· {}", w.short())).size(13.8).color(t.dim)]).gap(4.0));
        }
    }
    // from the time to the song, and back
    let come = Ease::Glide.at(ui.since(hash(&("pill", sings)), 60.0, 260.0));
    let mut v: Vec<El> = v.into_iter().map(|e| e.opacity(come)).collect();
    v.extend(bar::listening(a));
    v.extend(island::beside(a, i, 30.0));
    let mut e = row(v).gap(12.0).h(px(z, 44.0)).pads(0.0, 16.0, 0.0, if art.is_some() { 7.0 } else { 18.0 }).max_w(484.0).color(t.fg).key("pill");
    if let Some(b) = behind {
        e.kids.insert(0, b);
        e = e.clip().radius(t.outer(if t.glass { 23.0 } else { 22.0 }));
    }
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
    .wheel(island::turn(sings))
    .hover(|a, e, on| {
        stop_wait(a, e.win);
        let i = e.win;
        if on && a.media.now.is_some() {
            sysctl::sessions(a); // for the wheel
        }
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
}
pub fn stop_wait(a: &mut App, i: usize) {
    if let Some(mut t) = a.bar_mut(i).map(|b| std::mem::take(&mut b.notch_t)) {
        a.work.cancel(&mut t);
    }
}
/// four bars that dance: with the sound itself when Windows tells how loud it is; `calm`: slowly, by themselves
pub fn eq(a: &App, t: &Theme, z: f32, calm: bool) -> El {
    let (lv, live, playing) = (a.media.lv, a.media.meter, a.media.now.as_ref().is_some_and(|m| m.playing));
    // over the cover its own colour would get lost
    let c = if media::covered(a) { t.fg } else if t.ctl == Controls::Themed { t.accent } else { bright(a.media.art_c) };
    let w = px(z, 2.3);
    draw(move |p, r, _, ui| {
        match (playing, calm) {
            (true, true) => ui.keep_calm(30.0),
            (true, _) => ui.keep(),
            _ => {}
        }
        let flow = if calm { ui.to("eqflow", playing as u8 as f32, 400.0, Ease::Linear) } else { 0.0 };
        for n in 0..4 {
            let to = if live {
                0.18 + 0.82 * lv[n]
            } else if playing || flow > 0.0 {
                let at = ((ui.now.get() / if calm { 1900.0 } else { 1000.0 } + [0.0, 0.3, 0.6, 0.15][n]) % 1.0) as f32;
                0.625 - 0.375 * (at * std::f32::consts::TAU).cos()
            } else {
                0.3
            };
            // chasing its aim, a bar would ask for every frame: the calm ones follow the clock
            let k = if calm { 0.3 + (to - 0.3) * flow } else { ui.to(&format!("eq{n}"), to, 70.0, Ease::Linear) };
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
