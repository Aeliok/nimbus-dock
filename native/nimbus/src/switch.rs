//! Alt+Tab: the open windows, live, in the middle of the screen. The helper catches the keys; a quick press goes straight to
//! the last window, without showing anything.
use crate::app::{App, Kind};
use crate::color::*;
use crate::dock::W;
use crate::gfx::*;
use crate::kit::glow;
use crate::ui::*;
use crate::*;
use serde_json::{json, Value};

/// held for less than this (ms), it only switches
const QUICK: f64 = 80.0;
const COME: f32 = 110.0;
const OUT: f64 = 90.0;
/// from one window to the one beside it
const MOVE: f32 = 120.0;
/// around the panel, for its shadow
const AIR: f32 = 56.0;
const PAD: f32 = 14.0;
const GAP: f32 = 6.0;
const HEAD: f32 = 26.0;
const IN: f32 = 8.0;
const HEAD_ICON: f32 = 17.0;

#[derive(Default)]
pub struct Switch {
    win: Option<usize>,
    /// in the order they were last used: fixed as long as it is open
    list: Vec<W>,
    sel: usize,
    on: bool,
    out: Option<f64>,
    show_t: u64,
    free_t: u64,
    gen: u32,
    /// the light slides to a window beside the last one; elsewhere it starts anew
    leap: u32,
    pressed: f64,
    move_ms: f32,
    grid: Grid,
    /// the last used windows, whatever stands above the others
    used: Vec<i64>,
    live: Vec<pop::Live>,
}
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Grid {
    cols: usize,
    rows: usize,
    /// a window's place
    w: f32,
    h: f32,
}
impl Grid {
    /// as large as there is room for
    fn of(n: usize, room: (f32, f32)) -> Grid {
        let n = n.max(1);
        let mut last = Grid::default();
        for w in [390.0, 344.0, 300.0, 264.0, 236.0, 208.0, 184.0, 160.0, 136.0, 112.0] {
            let h = (HEAD + (w - 2.0 * IN) * 0.6 + 2.0 * IN).round();
            let fit = |room: f32, one: f32| (((room - 2.0 * PAD + GAP) / (one + GAP)) as usize).max(1);
            let (most, high) = (fit(room.0, w), fit(room.1, h));
            let rows = n.div_ceil(most);
            last = Grid { cols: n.div_ceil(rows.min(high)).min(most), rows: rows.min(high), w, h };
            if rows <= high {
                break;
            }
        }
        last
    }
    fn at(&self, k: usize, n: usize) -> R {
        let (c, r) = (k % self.cols, k / self.cols);
        // the last row stands in the middle
        let short = self.cols - (n - r * self.cols).min(self.cols);
        rect(PAD + (c as f32 + short as f32 / 2.0) * (self.w + GAP), PAD + r as f32 * (self.h + GAP), self.w, self.h)
    }
    fn size(&self) -> (f32, f32) {
        (2.0 * PAD - GAP + self.cols as f32 * (self.w + GAP), 2.0 * PAD - GAP + self.rows as f32 * (self.h + GAP))
    }
}
/// where an arrow or Tab leads from `k`
fn step(k: usize, n: usize, cols: usize, go: &str) -> usize {
    match go {
        "next" | "right" => (k + 1) % n,
        "prev" | "left" => (k + n - 1) % n,
        "down" if k + cols < n => k + cols,
        // onto the shorter last row
        "down" if k / cols < (n - 1) / cols => n - 1,
        "up" if k >= cols => k - cols,
        _ => k,
    }
}
/// the last used first, minimized ones at the end
fn order(mut v: Vec<W>, used: &[i64]) -> Vec<W> {
    v.sort_by_key(|w| (w.min, used.iter().position(|h| *h == w.hwnd).unwrap_or(usize::MAX)));
    v
}

/// the open windows, or the one in front, have changed
pub fn windows(a: &mut App) {
    // their icons are ready before they are needed
    let z = a.wins[a.main_win()].z;
    for w in &a.d.real {
        a.icons.get(&w.exe, (HEAD_ICON * z).round() as u32, true);
    }
    let s = &mut a.switch;
    if let Some(h) = a.d.real.iter().find(|w| w.active && !w.min).map(|w| w.hwnd) {
        s.used.retain(|x| *x != h);
        s.used.insert(0, h);
        s.used.truncate(200);
    }
    if !s.on {
        return;
    }
    let was = s.list.len();
    s.list.retain(|w| a.d.real.iter().any(|r| r.hwnd == w.hwnd));
    if s.list.len() != was {
        s.sel = s.sel.min(s.list.len().saturating_sub(1));
        if s.list.is_empty() {
            return cancel(a);
        }
        if s.show_t == 0 {
            place(a);
        }
    }
}
pub fn key(a: &mut App, what: &str) {
    match what {
        "end" => {
            if let Some(h) = a.switch.list.get(a.switch.sel).filter(|_| a.switch.on).map(|w| w.hwnd) {
                a.tell("winact", json!({ "hwnd": h, "toggle": false }));
            }
            hide(a);
        }
        "cancel" => hide(a),
        "close" => {
            if let Some(h) = a.switch.list.get(a.switch.sel).filter(|_| a.switch.on).map(|w| w.hwnd) {
                a.tell("winclose", json!({ "hwnds": [h] }));
            }
        }
        _ if a.switch.on => {
            let now = a.now();
            let s = &mut a.switch;
            let (was, cols) = (s.sel, s.grid.cols.max(1));
            s.sel = step(was, s.list.len(), cols, what);
            // held down, it keeps up with the keys
            let fast = now - std::mem::replace(&mut s.pressed, now) < 90.0;
            s.move_ms = if fast { 45.0 } else { MOVE };
            let beside = was / cols == s.sel / cols && was.abs_diff(s.sel) == 1;
            if !beside && was != s.sel {
                s.leap += 1;
            }
            if let Some(w) = s.win {
                a.dirty_win(w);
            }
        }
        "next" | "prev" => open(a, what),
        _ => {}
    }
}
fn open(a: &mut App, what: &str) {
    let list = order(a.d.real.clone(), &a.switch.used);
    if list.is_empty() {
        return a.tell("switched", json!({}));
    }
    // with the desktop in front, the first one is already the one to go to
    let here = list[0].active && !list[0].min;
    let s = &mut a.switch;
    s.sel = if what == "prev" { list.len() - 1 } else { (here as usize).min(list.len() - 1) };
    (s.list, s.on, s.out) = (list, true, None);
    s.gen += 1;
    s.leap += 1;
    let mut t = std::mem::take(&mut a.switch.free_t);
    a.work.cancel(&mut t);
    pop::no_pictures(&mut a.switch.live);
    a.switch.show_t = a.after(QUICK, |a| {
        a.switch.show_t = 0;
        place(a);
    });
}
/// on the screen where the pointer is
fn place(a: &mut App) {
    let d = a.cursor_win();
    let (screen, z) = (a.wins[d].screen, a.wins[d].z);
    let r = a.screens[screen].r;
    let (sw, sh) = ((r[2] - r[0]) as f32, (r[3] - r[1]) as f32);
    let grid = Grid::of(a.switch.list.len(), (sw / z * 0.86, sh / z * 0.8));
    a.switch.grid = grid;
    let i = match a.switch.win {
        Some(i) => i,
        None => {
            let i = a.add_win(Kind::Switch, screen);
            a.switch.win = Some(i);
            i
        }
    };
    let (w, h) = grid.size();
    let px = |v: f32, most: f32| ((v + 2.0 * AIR) * z).ceil().min(most) as i32;
    let (w, h) = (px(w, sw), px(h, sh));
    a.wins[i].screen = screen;
    if !a.bench {
        let (vis, s) = (a.wins[i].vis, &mut a.switch);
        s.list.iter().for_each(|w| pop::picture(&mut s.live, vis, w.hwnd, f64::MIN));
    }
    a.place_win(i, [r[0] + (sw as i32 - w) / 2, r[1] + (sh as i32 - h) / 2, w, h], z);
    a.show_win(i, true);
    a.dirty_win(i);
}
fn cancel(a: &mut App) {
    a.tell("switched", json!({}));
    hide(a);
}
fn hide(a: &mut App) {
    let mut t = std::mem::take(&mut a.switch.show_t);
    a.work.cancel(&mut t);
    if !std::mem::take(&mut a.switch.on) {
        return;
    }
    let Some(i) = a.switch.win.filter(|i| a.wins[*i].shown) else { return };
    a.switch.out = Some(a.now());
    a.dirty_win(i);
    let gen = a.switch.gen;
    a.after(OUT + 10.0, move |a| {
        // opened again meanwhile, it takes over the same window
        if a.switch.gen == gen || !a.switch.on {
            pop::no_pictures(&mut a.switch.live);
            a.show_win(i, false);
        }
    });
    // often used again right after: its memory goes back only later
    let mut t = std::mem::take(&mut a.switch.free_t);
    a.work.cancel(&mut t);
    a.switch.free_t = a.after(30_000.0, move |a| {
        a.switch.free_t = 0;
        a.free_win(i);
    });
}

fn one(a: &App, z: f32, k: usize, w: &W, r: R, on: bool) -> El {
    let (t, h) = (&a.ptheme, w.hwnd);
    let q = |v: f32| t.radius(v);
    let icon = |s: f32| a.icons.get(&w.exe, (s * z).round() as u32, true).map(|p| pic(&p, s, s));
    let mut head: Vec<El> = icon(HEAD_ICON).into_iter().collect();
    head.push(text(&w.title).size(12.0).color(if on { t.fg } else { t.dim }).when(on, |e| e.bold()).grow(1.0).shrink());
    head.push(notes::cross(18.0).key(format!("swx:{h}")).click(move |a, _| a.tell("winclose", json!({ "hwnds": [h] }))));
    let high = r.h - HEAD - 2.0 * IN;
    let hold = if pop::pictured(&a.switch.live, h) { None } else { icon((high * 0.4).round()) };
    let hold = stack(hold.map(|e| e.opacity(0.7)).into_iter().collect()).center().h(high).radius(q(8.0)).bg(if t.light { black(0.05) } else { white(0.04) }).key(format!("swl:{h}"));
    col(vec![row(head).gap(7.0).h(HEAD - 5.0).mar(0.0, 2.0, 5.0, 3.0), hold])
        .pad(IN, IN)
        .w(r.w)
        .h(r.h)
        .radius(q(14.0))
        .hbg(t.card)
        .key(format!("sw:{h}"))
        .click(move |a, _| {
            a.switch.sel = k;
            a.tell("switched", json!({}));
            key(a, "end");
        })
        .middle(move |a, _| a.tell("winclose", json!({ "hwnds": [h] })))
        .at(Some(r.y), None, None, Some(r.x))
}
/// how much of it is there: the live pictures come and go with the rest
fn there(a: &App, ui: &Ui) -> f32 {
    let come = ui.since(hash(&("switch", a.switch.gen)), 0.0, COME);
    come * a.switch.out.map_or(1.0, |x| 1.0 - (((a.now() - x) / OUT) as f32).min(1.0))
}
pub fn view(a: &App, i: usize, ui: &Ui) -> (El, R) {
    let (s, t, z) = (&a.switch, &a.ptheme, a.wins[i].z);
    let (vw, vh) = (a.wins[i].at[2] as f32 / z, a.wins[i].at[3] as f32 / z);
    if s.list.is_empty() || s.grid.cols == 0 {
        return (el(Dir::Stack), R::default());
    }
    let there = there(a, ui);
    if s.out.is_some() {
        ui.keep();
    }
    let (w, h) = s.grid.size();
    let n = s.list.len();
    let to = s.grid.at(s.sel, n);
    // the light goes from one to the next; from one end to the other it doesn't cross everything
    let go = |k: &str, v: f32| ui.to(&format!("sw/{k}{}", s.leap), v, s.move_ms, Ease::Glide);
    let lit = 0.35 + 0.65 * ui.since(hash(&("swl", s.leap)), 0.0, 90.0);
    let at = rect(go("x", to.x), go("y", to.y), go("w", to.w), go("h", to.h));
    let (c, card, q, line) = (glow(t), t.card_hi, t.radius(14.0), t.accent);
    let out = t.radius(if t.glass { 30.0 } else { 24.0 });
    let light = draw(move |p, r, _, _| {
        let here = rect(r.x + at.x, r.y + at.y, at.w, at.h);
        p.glow(r, (out, out), here.mid(), (at.w * 0.95, at.h * 1.05), c.a(0.26 * lit));
        p.fill(here, q, card.a(card.a * lit));
        p.stroke(here, (q, q), 1.8, line.a(line.a * lit));
    })
    .at(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
    .inert(true);
    let mut v = vec![light];
    v.extend(s.list.iter().enumerate().take(s.grid.cols * s.grid.rows).map(|(k, x)| one(a, z, k, x, s.grid.at(k, n), k == s.sel)));
    let r = rect((vw - w) / 2.0, (vh - h) / 2.0, w, h);
    let e = stack(v).w(w).h(h).radius(out).bg(t.float).ring(0.0, t.edge).shade(14.0, 40.0, 0.5).color(t.fg).key("switch");
    let e = e.at(Some(r.y), None, None, Some(r.x)).opacity(there).inert(!s.on);
    (stack(vec![e]), if s.on { r } else { R::default() })
}
/// after each frame: the live pictures
pub fn drawn(a: &mut App, i: usize) {
    if a.bench || !a.wins[i].shown {
        return;
    }
    let now = a.now();
    let (tree, z, vis) = (a.wins[i].tree.clone(), a.wins[i].z, a.wins[i].vis);
    let there = there(a, &a.wins[i].ui) as f64;
    let boxes: Vec<(i64, R)> = tree.iter().flat_map(|t| a.switch.list.iter().filter_map(|w| Some((w.hwnd, t.find(&format!("swl:{}", w.hwnd))?.rect)))).collect();
    pop::pictures(&mut a.switch.live, vis, z, now, &boxes, true, Some(there));
}
/// for the checks
pub fn check(a: &App) -> Value {
    let s = &a.switch;
    json!({ "on": s.on, "shown": s.win.is_some_and(|i| a.wins[i].shown), "win": s.win, "sel": s.list.get(s.sel).map(|w| w.hwnd), "list": s.list.iter().map(|w| w.hwnd).collect::<Vec<_>>(), "grid": [s.grid.cols, s.grid.rows], "live": s.live.len() })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn w(hwnd: i64, min: bool) -> W {
        W { hwnd, title: String::new(), exe: String::new(), active: false, min, mid: (0, 0), z: 0 }
    }
    #[test]
    fn last_used_first_and_minimized_last() {
        let v = order(vec![w(1, false), w(2, true), w(3, false), w(4, false)], &[4, 2, 3]);
        assert_eq!(v.iter().map(|w| w.hwnd).collect::<Vec<_>>(), [4, 3, 1, 2]);
    }
    #[test]
    fn everything_fits_and_stays_inside() {
        for room in [(1600.0, 800.0), (900.0, 420.0)] {
            for n in 1..=20 {
                let g = Grid::of(n, room);
                let (w, h) = g.size();
                assert!(w <= room.0 && h <= room.1 && g.cols * g.rows >= n, "{n} in {room:?}: {g:?}");
                let r = g.at(n - 1, n);
                assert!(r.x >= PAD - 0.1 && r.right() <= w - PAD + 0.1 && r.bottom() <= h - PAD + 0.1);
            }
        }
    }
    #[test]
    fn arrows_and_tab() {
        // two rows: 0 1 2 / 3 4
        let s = |k, go| step(k, 5, 3, go);
        assert_eq!([s(4, "next"), s(0, "prev"), s(0, "down"), s(2, "down"), s(3, "down"), s(4, "up"), s(1, "up")], [0, 4, 3, 4, 3, 1, 1]);
        assert_eq!(step(0, 1, 1, "next"), 0);
    }
}