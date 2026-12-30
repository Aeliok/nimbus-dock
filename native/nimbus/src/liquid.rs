//! How what has come out of the bar goes back into it: not a box that gets shorter, but a drop. What it holds is drawn
//! towards the bar, the box melts, narrows at the neck and becomes a swell of the bar; the swell sinks, and runs away
//! along the edge in two small ripples.
use crate::app::*;
use crate::color::*;
use crate::gfx::*;
use crate::ui::*;
use crate::*;
use std::f32::consts::PI;

/// how long all of it takes, ripples included
pub const GOES: f64 = 760.0;
/// after how much of it the ripples leave
const LEAVE: f32 = 0.4;

/// how much it has melted (0: it is out, 1: only a swell). Turned round halfway, it takes its shape again
pub fn melt(ui: &Ui, key: &str, out: bool) -> f32 {
    if out { ui.spring(key, 0.0, 260.0, 1.0) } else { ui.spring(key, 1.0, 430.0, 1.0) }.clamp(0.0, 1.0)
}
/// how far the going back is, from when `out` ended; 1 also when there was nothing to go back
pub fn gone(ui: &Ui, key: &str, out: bool) -> f32 {
    ui.to(key, !out as u8 as f32, if out { 1.0 } else { GOES as f32 }, Ease::Linear)
}
/// what it holds: how large and how clear it still is
pub fn held(m: f32) -> (f32, f32) {
    let clear = (1.0 - m * 1.45).max(0.0);
    (1.0 - 0.55 * m * (2.0 - m), clear * clear * (3.0 - 2.0 * clear))
}

#[derive(Clone, Copy)]
pub struct Drop {
    /// the box it would be, without what lies inside the bar
    pub r: R,
    pub q: f32,
    pub melt: f32,
    /// the edge of the bar, and whether it grows downwards from it
    pub line: f32,
    pub top: bool,
    /// how wide the swell may be on the left and on the right; none: no curve at the foot of the box
    pub room: (f32, f32),
    pub wave: bool,
    /// how much of it lies inside the bar
    pub deep: f32,
}
impl Drop {
    /// from the foot on the left, over the top, to the foot on the right
    pub fn outline(&self) -> Vec<(f32, f32)> {
        let (hw, h, mid) = (self.r.w / 2.0, self.r.h, self.r.mid().0);
        let e = self.melt * self.melt * (3.0 - 2.0 * self.melt);
        let up = if self.top { 1.0 } else { -1.0 };
        // off the bar, it comes down to it as it melts
        let apart = if self.top { self.r.y - self.line } else { self.line - self.r.bottom() }.max(0.0) * (1.0 - e);
        let half = |room: f32| {
            let q = self.q.min(h / 2.0).min(hw);
            let mut v: Vec<(f32, f32)> = vec![];
            let mut from = 0.0;
            if self.wave {
                let (w, turn) = island::wave(h, self.q, room);
                v.extend(w.iter().step_by(2).map(|p| (hw + p.0, p.1)));
                from = turn;
            } else {
                // a corner at the foot too, while it stands apart
                let q = q * (apart / 4.0).min(1.0);
                v.extend((0..=12).map(|n| (n as f32 / 12.0 * PI / 2.0).sin_cos()).map(|(s, c)| (hw - q + q * s, q - q * c)));
            }
            let q = if self.wave { self.q } else { q };
            let (foot, high) = (v[12], h - q);
            v.extend((1..=8).map(|n| if high > foot.1 { (hw, foot.1 + (high - foot.1) * n as f32 / 8.0) } else { foot }));
            v.extend((0..=12).map(|n| (from + (PI / 2.0 - from) * n as f32 / 12.0).sin_cos()).map(|(s, c)| (hw - q + q * c, high + q * s)));
            v.extend((1..=14).map(|n| ((hw - q) * (1.0 - n as f32 / 14.0), h)));
            let (last, wide) = ((v.len() - 1) as f32, (hw * 0.72 + 34.0).min(hw + room));
            for (n, p) in v.iter_mut().enumerate() {
                let d = wide * (1.0 - n as f32 / last);
                let bell = ((1.0 + (PI * d / wide).cos()) / 2.0).powf(1.15) * h;
                *p = (p.0 + (d - p.0) * e, p.1 + (bell - p.1) * e);
                // the neck
                let at = (p.1 / h.max(1.0) - 0.3) / 0.22;
                p.0 -= (p.0 * 0.2).min(30.0) * (PI * e).sin() * (h / 90.0).min(1.0) * (-at * at).exp();
            }
            v
        };
        let y = |v: f32| self.line + up * (v + apart);
        let mut all: Vec<_> = half(self.room.0).into_iter().map(|p| (mid - p.0, y(p.1))).collect();
        all.extend(half(self.room.1).into_iter().rev().skip(1).map(|p| (mid + p.0, y(p.1))));
        if self.deep > 0.0 {
            let low = self.line - up * self.deep;
            let (a, b) = (all[0], all[all.len() - 1]);
            all.splice(0..0, [(mid - hw, low), (mid - hw, a.1)]);
            all.extend([(mid + hw, b.1), (mid + hw, low)]);
        }
        all
    }
    /// its ground, in the shade of the bar; `edge`: how much of a contour it has
    pub fn ground(&self, a: &App, i: usize, base: C, edge: f32) -> El {
        let (pts, edge, line) = (self.outline(), a.theme.edge.fade(edge * (1.0 - self.melt)), edge > 0.0);
        let e = fill(a, i, pts.clone(), base, if self.deep > 0.0 { 0.0 } else if self.top { -1.0 } else { 1.0 });
        over(stack(vec![e, over(draw(move |p, _, _, _| if line { p.curve(&pts, p.px(), edge, None) }))]))
    }
    /// its shadow, only on the side of `side`
    pub fn shade(&self, side: R, k: f32) -> El {
        let (d, pts) = (*self, self.outline());
        over(draw(move |p, _, _, _| {
            p.clip(side, || {
                // the shadow of the box gives way to one along the drop
                let box_k = (1.0 - d.melt * 1.8).max(0.0).powi(2) * k;
                if box_k > 0.01 {
                    let less = d.r.w * 0.2 * d.melt;
                    p.shadow(rect(d.r.x + less, d.r.y, d.r.w - less * 2.0, d.r.h), d.q, 10.0, 30.0, box_k);
                }
                for w in 1..=10 {
                    p.curve(&pts, w as f32 * 4.0, black(0.055 * k * (d.melt * 1.8).min(1.0)), None);
                }
            })
        }))
    }
}
/// the two ripples and the last breath of the bar; `t`: how far the going back is, `high`: how high they may be
pub fn ripples(a: &App, i: usize, mid: f32, line: f32, top: bool, room: (f32, f32), t: f32, high: f32) -> Option<El> {
    let t = (t - LEAVE) / (1.0 - LEAVE);
    if t <= 0.0 || t >= 1.0 || high < 0.5 {
        return None;
    }
    let run = 26.0 + 130.0 * (1.0 - (1.0 - t).powi(2));
    let (fade, breath) = ((t / 0.22).min(1.0) * (1.0 - t).powf(1.4), (t * 2.5 * PI).sin().max(0.0) * (1.0 - t).powi(2));
    let up = if top { 1.0 } else { -1.0 };
    let (l, r) = (room.0.min(210.0), room.1.min(210.0));
    if l + r < 20.0 {
        return None;
    }
    let pts = (0..=140)
        .map(|n| {
            let x = -l + (l + r) * n as f32 / 140.0;
            // nothing where the bar turns round
            let end = ((x + l).min(r - x) / 24.0).clamp(0.0, 1.0);
            let hill = |d: f32, w: f32| (-(d / w) * (d / w)).exp();
            let v = high * (fade * hill(x.abs() - run, 19.0) + 0.8 * breath * hill(x, 40.0));
            (mid + x, line + up * v * end * end * (3.0 - 2.0 * end))
        })
        .collect();
    Some(fill(a, i, pts, a.theme.bar, -up))
}
/// a shape standing on the bar, with a hair of it inside unless one sees through it
fn fill(a: &App, i: usize, pts: Vec<(f32, f32)>, base: C, down: f32) -> El {
    let (glass, desk) = shell::behind(a, i);
    let sheer = glass.is_some() || base.a < 1.0;
    over(draw(move |p, _, _, _| {
        let mut pts = pts.clone();
        if !sheer && down != 0.0 {
            let (a, b) = (pts[0], pts[pts.len() - 1]);
            pts.insert(0, (a.0, a.1 + down * p.px()));
            pts.push((b.0, b.1 + down * p.px()));
        }
        p.through_shape(glass.as_ref().map(|g| (g, desk)), &pts, base);
    }))
}
fn over(e: El) -> El {
    e.at(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert(true)
}
/// what has no bar to sink into (the notch, the small dock) lands instead, and quivers: how much wider and lower it is
pub fn quiver(ui: &Ui, key: &str, out: bool) -> f32 {
    let t = (gone(ui, key, out) - 0.22) / 0.78;
    if t <= 0.0 || t >= 1.0 { 0.0 } else { (t * 3.4 * PI).sin() * (1.0 - t).powi(2) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_drop_stays_whole() {
        for (w, h, wave, gap) in [(300.0, 200.0, true, 0.0), (300.0, 3.0, true, 0.0), (120.0, 40.0, false, 8.0), (60.0, 0.5, true, 0.0)] {
            for n in 0..=20 {
                let d = Drop { r: rect(100.0, 400.0 - gap - h, w, h), q: 24.0_f32.min(h), melt: n as f32 / 20.0, line: 400.0, top: false, room: (38.0, 10.0), wave, deep: 0.0 };
                let v = d.outline();
                assert!(v.iter().all(|p| p.0.is_finite() && p.1.is_finite() && p.1 <= 400.01 && p.1 >= 400.0 - gap - h - 0.01), "{w} {h} {n}");
                assert!(v.iter().all(|p| p.0 >= 100.0 - 38.1 && p.0 <= 100.0 + w + 38.1), "{w} {h} {n}");
            }
        }
    }
}