//! The interface as a tree of boxes, made anew for every frame from the state of the dock: measured, placed, drawn, and kept
//! to find out what is under the cursor. What must survive between frames (animations, scrolling) lives in `Ui`.
use crate::app::App;
use crate::color::*;
use crate::gfx::*;
use std::cell::{Cell, RefCell};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    Down,
    Move,
    Up,
}
/// what happened, and to what
#[derive(Clone, Debug)]
pub struct Ev {
    pub win: usize,
    pub rect: R,
    pub x: f32,
    pub y: f32,
    pub phase: Phase,
    pub delta: f32,
    pub shift: bool,
    pub ctrl: bool,
}
impl Ev {
    /// position along the element, 0 to 1
    pub fn along(&self, handle: f32) -> f32 {
        ((self.x - self.rect.x - handle / 2.0) / (self.rect.w - handle).max(1.0)).clamp(0.0, 1.0)
    }
}
pub type Act = Rc<dyn Fn(&mut App, &Ev)>;
pub type Draw = Rc<dyn Fn(&Painter, R, C, &Ui)>;

#[derive(Clone, Copy, PartialEq)]
pub enum Dir {
    Row,
    Col,
    Stack,
    Grid(usize),
}
#[derive(Clone, Copy, PartialEq)]
pub enum Al {
    Start,
    Center,
    End,
    Stretch,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Ju {
    Start,
    Center,
    Between,
}
pub enum Body {
    None,
    Text(String, Font),
    Icon(String, f32),
    Pic(Img, bool),
    Draw(Draw),
}
type Memo = (f32, bool, f32, f32);

pub struct El {
    pub dir: Dir,
    pub body: Body,
    pub kids: Vec<El>,
    pub key: Option<String>,
    /// what it is, for who can't see it; without one its own words say it
    pub label: Option<String>,
    /// a switch: on or off
    pub on: Option<bool>,
    pub w: Option<f32>,
    pub h: Option<f32>,
    pub min_w: f32,
    pub min_h: f32,
    pub max_w: f32,
    pub max_h: f32,
    pub grow: f32,
    pub shrink: bool,
    pub pad: [f32; 4],
    pub mar: [f32; 4],
    pub gap: f32,
    pub gap_y: Option<f32>,
    pub align: Al,
    pub justify: Ju,
    /// out of the flow, held by its parent's sides: top, right, bottom, left
    pub abs: Option<[Option<f32>; 4]>,
    pub bg: C,
    pub hover_bg: Option<C>,
    pub color: Option<C>,
    pub hover_color: Option<C>,
    pub radius: f32,
    pub ring: Option<(f32, C)>,
    pub shade: Option<(f32, f32, f32)>,
    /// catches the light of the cursor, in this colour; true: also over what it holds
    pub lit: Option<(C, bool)>,
    pub opacity: f32,
    /// seen only while the parent is under the cursor
    pub on_hover: bool,
    pub press: f32,
    pub hover_scale: f32,
    /// moved and scaled when drawn, without changing its place: dx, dy, scale
    pub shift: (f32, f32, f32),
    pub clip: bool,
    pub scroll: Option<bool>, // true: down, false: sideways
    pub fade: bool,
    pub enter: Option<(u32, f32)>,
    /// and from where: dx, dy, scale, and how long it takes
    way: (f32, f32, f32, f32),
    pub stretch_rows: bool,
    pub click: Option<Act>,
    pub right: Option<Act>,
    pub middle: Option<Act>,
    pub wheel: Option<Act>,
    pub drag: Option<Act>,
    pub hover: Option<Rc<dyn Fn(&mut App, &Ev, bool)>>,
    pub off: bool,
    /// seen but not touched: a face on its way out
    pub inert: bool,
    /// bottom corners, when they differ from the top ones
    pub radius_b: Option<f32>,
    /// clipped to this shape instead of its own box
    pub cut: Option<Vec<(f32, f32)>>,
    pub rect: R,
    memo: RefCell<Vec<Memo>>,
}

pub fn el(dir: Dir) -> El {
    El {
        dir,
        body: Body::None,
        kids: Vec::new(),
        key: None,
        label: None,
        on: None,
        w: None,
        h: None,
        min_w: 0.0,
        min_h: 0.0,
        max_w: f32::INFINITY,
        max_h: f32::INFINITY,
        grow: 0.0,
        shrink: false,
        pad: [0.0; 4],
        mar: [0.0; 4],
        gap: 0.0,
        gap_y: None,
        align: if dir == Dir::Row { Al::Center } else { Al::Stretch },
        justify: Ju::Start,
        abs: None,
        bg: NONE,
        hover_bg: None,
        color: None,
        hover_color: None,
        radius: 0.0,
        ring: None,
        shade: None,
        lit: None,
        opacity: 1.0,
        on_hover: false,
        press: 1.0,
        hover_scale: 1.0,
        shift: (0.0, 0.0, 1.0),
        clip: false,
        scroll: None,
        fade: false,
        enter: None,
        way: (0.0, 6.0, 1.0, 340.0),
        stretch_rows: false,
        click: None,
        right: None,
        middle: None,
        wheel: None,
        drag: None,
        hover: None,
        off: false,
        inert: false,
        radius_b: None,
        cut: None,
        rect: R::default(),
        memo: RefCell::new(Vec::new()),
    }
}
pub fn row(kids: Vec<El>) -> El {
    El { kids, ..el(Dir::Row) }
}
pub fn col(kids: Vec<El>) -> El {
    El { kids, ..el(Dir::Col) }
}
pub fn stack(kids: Vec<El>) -> El {
    El { kids, ..el(Dir::Stack) }
}
pub fn grid(n: usize, kids: Vec<El>) -> El {
    El { kids, ..el(Dir::Grid(n.max(1))) }
}
/// one line, cut with an ellipsis when there is no room
pub fn text(s: impl Into<String>) -> El {
    El { body: Body::Text(s.into(), Font::default()), ..el(Dir::Stack) }
}
pub fn ico(name: &str, size: f32) -> El {
    El { body: Body::Icon(name.into(), size), ..el(Dir::Stack) }
}
pub fn pic(p: &Img, w: f32, h: f32) -> El {
    El { body: Body::Pic(p.clone(), false), w: Some(w), h: Some(h), ..el(Dir::Stack) }
}
pub fn draw(f: impl Fn(&Painter, R, C, &Ui) + 'static) -> El {
    El { body: Body::Draw(Rc::new(f)), ..el(Dir::Stack) }
}
pub fn space() -> El {
    el(Dir::Stack).grow(1.0)
}

macro_rules! set {
    ($($name:ident $field:ident $t:ty;)*) => { $(pub fn $name(mut self, v: $t) -> El { self.$field = v; self })* };
}
impl El {
    set! { grow grow f32; gap gap f32; align align Al; radius radius f32; bg bg C; opacity opacity f32; press press f32; off off bool; min_w min_w f32; min_h min_h f32; max_w max_w f32; max_h max_h f32; pop hover_scale f32; }
    fn font(mut self, f: impl FnOnce(&mut Font)) -> El {
        if let Body::Text(_, x) = &mut self.body {
            f(x);
        }
        self
    }
    pub fn size(self, v: f32) -> El {
        self.font(|f| f.size = v)
    }
    pub fn bold(self) -> El {
        self.font(|f| f.weight = 600)
    }
    pub fn weight(self, v: u16) -> El {
        self.font(|f| f.weight = v)
    }
    pub fn lh(self, v: f32) -> El {
        self.font(|f| f.lh = v)
    }
    pub fn spacing(self, v: f32) -> El {
        self.font(|f| f.spacing = v)
    }
    pub fn face(self, v: u8) -> El {
        self.font(|f| f.face = v)
    }
    pub fn lines(self, n: u8) -> El {
        self.font(|f| f.lines = n).shrink()
    }
    pub fn mid(self) -> El {
        self.font(|f| f.align = 1)
    }
    pub fn end(self) -> El {
        self.font(|f| f.align = 2)
    }
    pub fn shrink(mut self) -> El {
        self.shrink = true;
        self
    }
    pub fn w(mut self, v: f32) -> El {
        self.w = Some(v);
        self
    }
    pub fn h(mut self, v: f32) -> El {
        self.h = Some(v);
        self
    }
    pub fn sq(self, v: f32) -> El {
        self.w(v).h(v)
    }
    pub fn pad(mut self, y: f32, x: f32) -> El {
        self.pad = [y, x, y, x];
        self
    }
    /// top, right, bottom, left
    pub fn pads(mut self, t: f32, r: f32, b: f32, l: f32) -> El {
        self.pad = [t, r, b, l];
        self
    }
    pub fn mar(mut self, t: f32, r: f32, b: f32, l: f32) -> El {
        self.mar = [t, r, b, l];
        self
    }
    pub fn gap_y(mut self, v: f32) -> El {
        self.gap_y = Some(v);
        self
    }
    /// contents in the middle, both ways
    pub fn center(mut self) -> El {
        self.align = Al::Center;
        self.justify = Ju::Center;
        self
    }
    pub fn at(mut self, t: Option<f32>, r: Option<f32>, b: Option<f32>, l: Option<f32>) -> El {
        self.abs = Some([t, r, b, l]);
        self
    }
    pub fn hbg(mut self, c: C) -> El {
        self.hover_bg = Some(c);
        self
    }
    pub fn color(mut self, c: C) -> El {
        self.color = Some(c);
        self
    }
    pub fn hcolor(mut self, c: C) -> El {
        self.hover_color = Some(c);
        self
    }
    pub fn ring(mut self, width: f32, c: C) -> El {
        self.ring = Some((width, c));
        self
    }
    pub fn lit(mut self, c: C) -> El {
        self.lit = Some((c, false));
        self
    }
    pub fn lit_over(mut self, c: C) -> El {
        self.lit = Some((c, true));
        self
    }
    /// lower by, softness, strength
    pub fn shade(mut self, dy: f32, blur: f32, a: f32) -> El {
        self.shade = Some((dy, blur, a));
        self
    }
    pub fn key(mut self, k: impl Into<String>) -> El {
        self.key = Some(k.into());
        self
    }
    pub fn named(mut self, s: impl Into<String>) -> El {
        self.label = Some(s.into());
        self
    }
    pub fn state(mut self, on: bool) -> El {
        self.on = Some(on);
        self
    }
    pub fn cover(mut self) -> El {
        if let Body::Pic(_, c) = &mut self.body {
            *c = true;
        }
        self
    }
    pub fn clip(mut self) -> El {
        self.clip = true;
        self
    }
    pub fn scroll_y(mut self, key: &str) -> El {
        self.scroll = Some(true);
        self.clip = true;
        self.key(key)
    }
    pub fn scroll_x(mut self, key: &str) -> El {
        self.scroll = Some(false);
        self.clip = true;
        self.key(key)
    }
    /// comes in from a little below the first time it is seen; `gen` starts it over, `delay` in ms
    pub fn enter(mut self, gen: u32, delay: f32) -> El {
        self.enter = Some((gen, delay));
        self
    }
    pub fn way(mut self, way: (f32, f32, f32, f32)) -> El {
        self.way = way;
        self
    }
    pub fn on_hover(mut self) -> El {
        self.on_hover = true;
        self
    }
    pub fn shift(mut self, dx: f32, dy: f32, k: f32) -> El {
        self.shift = (dx, dy, k);
        self
    }
    pub fn rows_fill(mut self) -> El {
        self.stretch_rows = true;
        self
    }
    pub fn click(mut self, f: impl Fn(&mut App, &Ev) + 'static) -> El {
        self.click = Some(Rc::new(f));
        self
    }
    pub fn right(mut self, f: impl Fn(&mut App, &Ev) + 'static) -> El {
        self.right = Some(Rc::new(f));
        self
    }
    pub fn middle(mut self, f: impl Fn(&mut App, &Ev) + 'static) -> El {
        self.middle = Some(Rc::new(f));
        self
    }
    pub fn wheel(mut self, f: impl Fn(&mut App, &Ev) + 'static) -> El {
        self.wheel = Some(Rc::new(f));
        self
    }
    pub fn drag(mut self, f: impl Fn(&mut App, &Ev) + 'static) -> El {
        self.drag = Some(Rc::new(f));
        self
    }
    pub fn hover(mut self, f: impl Fn(&mut App, &Ev, bool) + 'static) -> El {
        self.hover = Some(Rc::new(f));
        self
    }
    pub fn inert(mut self, v: bool) -> El {
        self.inert = v;
        self
    }
    pub fn when(self, yes: bool, f: impl FnOnce(El) -> El) -> El {
        if yes { f(self) } else { self }
    }
    pub fn push(mut self, k: El) -> El {
        self.kids.push(k);
        self
    }

    // ------------------------------------------------------------ measuring
    fn mx(&self) -> f32 {
        self.mar[1] + self.mar[3]
    }
    fn my(&self) -> f32 {
        self.mar[0] + self.mar[2]
    }
    fn flow(&self) -> impl Iterator<Item = &El> {
        self.kids.iter().filter(|k| k.abs.is_none())
    }
    /// the size it takes when nothing holds it
    pub fn natural(&self, cx: &Cx) -> (f32, f32) {
        let r = self.measure(cx, f32::INFINITY, false);
        self.memo.borrow_mut().clear(); // asked while it is still being put together
        r
    }
    /// size with its margins, in at most `avail` of width; `exact`: it will fill that width
    fn measure(&self, cx: &Cx, avail: f32, exact: bool) -> (f32, f32) {
        if let Some(m) = self.memo.borrow().iter().find(|m| m.0 == avail && m.1 == exact) {
            return (m.2, m.3);
        }
        let room = (avail - self.mx()).max(0.0);
        let aw = self.w.unwrap_or(room.min(self.max_w));
        let exact_in = (exact && room.is_finite()) || self.w.is_some();
        let (px, py) = (self.pad[1] + self.pad[3], self.pad[0] + self.pad[2]);
        let (cw, ch) = self.content(cx, (aw - px).max(0.0), exact_in);
        let w = self.w.unwrap_or_else(|| if exact_in { aw } else { (cw + px).min(aw) }).max(self.min_w);
        let h = self.h.unwrap_or(ch + py).max(self.min_h).min(self.max_h);
        let out = (w + self.mx(), h + self.my());
        self.memo.borrow_mut().push((avail, exact, out.0, out.1));
        out
    }
    fn content(&self, cx: &Cx, iw: f32, exact: bool) -> (f32, f32) {
        match &self.body {
            Body::Text(s, f) => {
                let (w, h) = cx.g.measure(s, *f, if f.lines == 0 || iw > 1e5 { 1e6 } else { iw });
                return (w.min(iw), h);
            }
            Body::Icon(_, s) => {
                let v = Painter::ico_size(cx.z, *s);
                return (v, v);
            }
            _ => {}
        }
        let n = self.flow().count();
        let gaps = |g: f32, n: usize| g * n.saturating_sub(1) as f32;
        match self.dir {
            Dir::Row => {
                let ws = self.widths(cx, iw, exact);
                let h = self.flow().zip(&ws).map(|(k, w)| k.measure(cx, *w, true).1).fold(0.0, f32::max);
                (ws.iter().sum::<f32>() + gaps(self.gap, n), h)
            }
            Dir::Col => {
                let w = if exact { iw } else { self.flow().map(|k| k.measure(cx, iw, false).0).fold(0.0, f32::max).min(iw) };
                let h = self.flow().map(|k| k.measure(cx, w, self.align == Al::Stretch && k.w.is_none()).1).sum::<f32>();
                (w, h + gaps(self.gap, n))
            }
            Dir::Stack => self.flow().fold((0.0, 0.0), |m, k| {
                let s = k.measure(cx, iw, false);
                (f32::max(m.0, s.0), f32::max(m.1, s.1))
            }),
            Dir::Grid(c) => {
                let cw = if iw.is_finite() { (iw - gaps(self.gap, c)) / c as f32 } else { self.flow().map(|k| k.measure(cx, iw, false).0).fold(0.0, f32::max) };
                let hs = self.row_heights(cx, c, cw);
                (cw * c as f32 + gaps(self.gap, c), hs.iter().sum::<f32>() + gaps(self.gap_y.unwrap_or(self.gap), hs.len()))
            }
        }
    }
    fn row_heights(&self, cx: &Cx, c: usize, cw: f32) -> Vec<f32> {
        let k: Vec<&El> = self.flow().collect();
        k.chunks(c).map(|r| r.iter().map(|k| k.measure(cx, cw, true).1).fold(0.0, f32::max)).collect()
    }
    /// how a row shares out its width
    fn widths(&self, cx: &Cx, iw: f32, exact: bool) -> Vec<f32> {
        let k: Vec<&El> = self.flow().collect();
        let mut ws: Vec<f32> = k.iter().map(|k| if exact && k.grow > 0.0 { k.min_w + k.mx() } else { k.measure(cx, f32::INFINITY, false).0 }).collect();
        if !iw.is_finite() {
            return ws;
        }
        let free = iw - ws.iter().sum::<f32>() - self.gap * k.len().saturating_sub(1) as f32;
        if free > 0.0 && exact {
            let g: f32 = k.iter().map(|k| k.grow).sum();
            if g > 0.0 {
                ws.iter_mut().zip(&k).for_each(|(w, k)| *w += free * k.grow / g);
            }
        } else if free < 0.0 {
            let can: f32 = k.iter().zip(&ws).filter(|(k, _)| k.shrink).map(|(_, w)| w).sum();
            if can > 0.0 {
                let f = (1.0 + free / can).max(0.0);
                ws.iter_mut().zip(&k).filter(|(_, k)| k.shrink).for_each(|(w, _)| *w *= f);
            }
        }
        ws
    }

    // ------------------------------------------------------------ placing
    pub fn place(&mut self, cx: &Cx, outer: R) {
        let m = self.mar;
        let r = rect(outer.x + m[3], outer.y + m[0], (outer.w - m[1] - m[3]).max(0.0), (outer.h - m[0] - m[2]).max(0.0));
        self.rect = r;
        let p = self.pad;
        let mut i = rect(r.x + p[3], r.y + p[0], (r.w - p[1] - p[3]).max(0.0), (r.h - p[0] - p[2]).max(0.0));
        if let (Some(down), Some(key)) = (self.scroll, &self.key) {
            let c = self.content(cx, if down { i.w } else { f32::INFINITY }, down);
            let max = if down { c.1 - i.h } else { c.0 - i.w }.max(0.0);
            let at = cx.ui.scroll_to(key, max);
            if down {
                i.y -= at;
                i.h = i.h.max(c.1);
            } else {
                i.x -= at;
                i.w = i.w.max(c.0);
            }
        }
        for k in self.kids.iter_mut().filter(|k| k.abs.is_some()) {
            let [t, rr, b, l] = k.abs.unwrap();
            let s = k.measure(cx, r.w, false);
            let w = if let (Some(l), Some(q)) = (l, rr) { r.w - l - q } else { s.0 };
            let h = if let (Some(t), Some(q)) = (t, b) { r.h - t - q } else { s.1 };
            let x = match (l, rr) {
                (Some(l), _) => r.x + l,
                (_, Some(q)) => r.right() - q - w,
                _ => r.x + (r.w - w) / 2.0,
            };
            let y = match (t, b) {
                (Some(t), _) => r.y + t,
                (_, Some(q)) => r.bottom() - q - h,
                _ => r.y + (r.h - h) / 2.0,
            };
            k.place(cx, rect(x, y, w, h));
        }
        let n = self.flow().count();
        if n == 0 {
            return;
        }
        let (align, justify, gap) = (self.align, self.justify, self.gap);
        // start and step along the main side
        let run = |used: f32, room: f32| match justify {
            Ju::Start => (0.0, gap),
            Ju::Center => ((room - used).max(0.0) / 2.0, gap),
            Ju::Between => (0.0, if n > 1 { gap + (room - used).max(0.0) / (n - 1) as f32 } else { gap }),
        };
        let cross = |size: f32, room: f32| match align {
            Al::Center => (room - size) / 2.0,
            Al::End => room - size,
            _ => 0.0,
        };
        match self.dir {
            Dir::Row => {
                let ws = self.widths(cx, i.w, true);
                let (s, step) = run(ws.iter().sum::<f32>() + gap * (n - 1) as f32, i.w);
                let mut x = i.x + s;
                for (k, w) in self.kids.iter_mut().filter(|k| k.abs.is_none()).zip(ws) {
                    let h = if align == Al::Stretch && k.h.is_none() { i.h } else { k.measure(cx, w, true).1 };
                    k.place(cx, rect(x, i.y + cross(h, i.h), w, h));
                    x += w + step;
                }
            }
            Dir::Col => {
                let sizes: Vec<(f32, f32)> = self
                    .flow()
                    .map(|k| {
                        let full = align == Al::Stretch && k.w.is_none();
                        let s = k.measure(cx, i.w, full);
                        (if full { i.w } else { s.0 }, if k.grow > 0.0 { k.min_h + k.my() } else { s.1 })
                    })
                    .collect();
                let used = sizes.iter().map(|s| s.1).sum::<f32>() + gap * (n - 1) as f32;
                let g: f32 = self.flow().map(|k| k.grow).sum();
                let extra = if g > 0.0 { (i.h - used).max(0.0) / g } else { 0.0 };
                let (s, step) = if g > 0.0 { (0.0, gap) } else { run(used, i.h) };
                let mut y = i.y + s;
                for (k, (w, h)) in self.kids.iter_mut().filter(|k| k.abs.is_none()).zip(sizes) {
                    let h = h + extra * k.grow;
                    k.place(cx, rect(i.x + cross(w, i.w), y, w, h));
                    y += h + step;
                }
            }
            Dir::Stack => {
                for k in self.kids.iter_mut().filter(|k| k.abs.is_none()) {
                    let full = align == Al::Stretch;
                    let s = k.measure(cx, i.w, full && k.w.is_none());
                    let (w, h) = (if full && k.w.is_none() { i.w } else { s.0 }, if full && k.h.is_none() { i.h } else { s.1 });
                    k.place(cx, rect(i.x + cross(w, i.w), i.y + cross(h, i.h), w, h));
                }
            }
            Dir::Grid(c) => {
                let gy = self.gap_y.unwrap_or(gap);
                let cw = (i.w - gap * (c - 1) as f32) / c as f32;
                let mut hs = self.row_heights(cx, c, cw);
                if self.stretch_rows {
                    let h = (i.h - gy * (hs.len() - 1) as f32) / hs.len() as f32;
                    hs.iter_mut().for_each(|x| *x = x.max(h));
                }
                let mut y = i.y;
                for (j, k) in self.kids.iter_mut().filter(|k| k.abs.is_none()).enumerate() {
                    let h = hs[j / c];
                    k.place(cx, rect(i.x + (cw + gap) * (j % c) as f32, y, cw, h));
                    if j % c == c - 1 {
                        y += h + gy;
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------ drawing
    pub fn paint(&self, p: &Painter, ui: &Ui, inherited: C, id: u64, view: R, over: bool) {
        if self.opacity <= 0.0 || self.rect.and(&view).w <= 0.0 || self.rect.and(&view).h <= 0.0 {
            if self.scroll.is_none() && self.body_is_none() && self.opacity > 0.0 && !self.clip {
                self.paint_kids(p, ui, inherited, id, view, over); // its children may stick out of it
            }
            return;
        }
        let hov = !self.off && ui.hovered(id);
        let hk = if self.hover_bg.is_some() || self.hover_color.is_some() || self.hover_scale != 1.0 { ui.to_id(id ^ 1, hov as u8 as f32, 160.0, Ease::Linear) } else { 0.0 };
        let mut c = self.color.unwrap_or(inherited);
        if let Some(h) = self.hover_color {
            c = c.mix(h, hk);
        }
        let mut op = self.opacity * if self.off { 0.4 } else { 1.0 };
        if self.on_hover {
            op *= ui.to_id(id ^ 2, over as u8 as f32, 120.0, Ease::Linear);
        }
        let (mut dx, mut dy, mut k) = self.shift;
        if let Some((gen, delay)) = self.enter {
            let (x, y, s, ms) = self.way;
            let e = if ui.frozen.get() { 1.0 } else { Ease::Glide.at(ui.since(id ^ 3 ^ ((gen as u64) << 32), delay, ms)) };
            op *= e;
            dx += x * (1.0 - e);
            dy += y * (1.0 - e);
            k *= s + (1.0 - s) * e;
        }
        if self.press != 1.0 {
            k *= 1.0 + (self.press - 1.0) * ui.to_id(id ^ 4, ui.pressed(id) as u8 as f32, 160.0, Ease::Glide);
        }
        k *= 1.0 + (self.hover_scale - 1.0) * hk;
        if op <= 0.002 {
            return;
        }
        let light = self.lit.filter(|_| !self.off).and_then(|(c, over)| {
            let (at, s, inside) = ui.light(self.rect.and(&view));
            let on = ui.to_id(id ^ 5, inside as u8 as f32, 240.0, Ease::Glide) * s;
            let (nx, ny) = (at.0.clamp(self.rect.x, self.rect.right()), at.1.clamp(self.rect.y, self.rect.bottom()));
            ((nx - at.0).hypot(ny - at.1) < REACH && s > 0.004).then_some((c, over, at, s, on))
        });
        let (mx, my) = self.rect.mid();
        dx = (dx * p.z).round() / p.z;
        let all = || {
            p.moved(dx, dy, k, k, mx, my, || {
                let r = self.rect;
                if let Some((sy, blur, a)) = self.shade {
                    p.shadow(r, self.radius, sy, blur, a);
                }
                p.fill(r, self.radius, self.hover_bg.map_or(self.bg, |h| self.bg.mix(h, hk)));
                if let Some((w, rc)) = self.ring {
                    p.stroke(r, (self.radius, self.radius), w.max(p.px()), rc);
                }
                if let Some((c, false, at, _, on)) = light {
                    p.lit(r, self.radius, at, REACH * 1.25, c, 0.0, 0.0, 0.13 * on);
                }
                let pd = self.pad;
                let i = rect(r.x + pd[3], r.y + pd[0], r.w - pd[1] - pd[3], r.h - pd[0] - pd[2]);
                match &self.body {
                    Body::Text(s, f) => {
                        // in the middle of a taller box
                        let h = if f.lines == 0 { f.size * f.lh } else { p.g.measure(s, *f, i.w).1 };
                        p.text(s, *f, rect(i.x, i.y + ((i.h - h) / 2.0).max(0.0), i.w, h), c);
                    }
                    Body::Icon(n, s) => p.icon(n, *s, i.mid().0, i.mid().1, c),
                    Body::Pic(im, cover) => p.image(im, i, *cover, self.radius),
                    Body::Draw(f) => f(p, i, c, ui),
                    Body::None => {}
                }
                self.paint_kids(p, ui, c, id, view, hov || (over && self.click.is_none() && self.hover_bg.is_none()));
                if let Some((c, above, at, s, on)) = light {
                    p.lit(r, self.radius, at, REACH, c, s * if above || self.bg.a > 0.0 { 0.45 + 0.5 * on } else { 0.95 * on }, 0.8 * on, if above { 0.2 * on } else { 0.0 });
                }
            })
        };
        if op < 0.998 { p.faded(op, all) } else { all() }
    }
    fn body_is_none(&self) -> bool {
        matches!(self.body, Body::None)
    }
    fn paint_kids(&self, p: &Painter, ui: &Ui, c: C, id: u64, view: R, over: bool) {
        if self.kids.is_empty() {
            return;
        }
        let kids = |v: R| {
            // the one under the cursor goes last when it grows, over its neighbours
            for pass in 0..2 {
                for (j, k) in self.kids.iter().enumerate() {
                    let kid = k.id(id, j);
                    if (k.hover_scale != 1.0 && ui.hovered(kid)) == (pass == 1) {
                        k.paint(p, ui, c, kid, v, over);
                    }
                }
            }
        };
        if let Some(cut) = &self.cut {
            return p.clip_shape(cut, || kids(view));
        }
        if !self.clip {
            return kids(view);
        }
        let v = self.rect.and(&view);
        if self.scroll == Some(false) && self.fade {
            let s = self.key.as_ref().map_or((0.0, 0.0), |k| ui.scroll_state(k));
            p.clip_fade(self.rect, s.0.min(18.0), (s.1 - s.0).min(18.0), || kids(v));
        } else {
            let q = if self.scroll.is_some() { 0.0 } else { self.radius };
            p.clip_round(self.rect, (q, self.radius_b.unwrap_or(q)), || kids(v));
        }
        if self.scroll == Some(true) {
            if let Some((at, max)) = self.key.as_ref().map(|k| ui.scroll_state(k)).filter(|s| s.1 > 0.5) {
                let r = self.rect;
                let h = (r.h * r.h / (r.h + max)).max(24.0);
                p.fill(rect(r.right() - 5.0, r.y + (r.h - h) * at / max, 5.0, h), 2.5, c.a(0.11));
            }
        }
    }
    pub fn id(&self, parent: u64, index: usize) -> u64 {
        match &self.key {
            Some(k) => hash(k) << 3,
            None => hash(&(parent, index)) << 3,
        }
    }

    // ------------------------------------------------------------ what is under the cursor
    /// the elements at a point, from the outermost in, with their identities
    pub fn hit<'a>(&'a self, x: f32, y: f32, id: u64, out: &mut Vec<(&'a El, u64)>) -> bool {
        let inside = self.rect.has(x, y);
        if self.off || self.inert || self.opacity <= 0.01 || (self.clip && !inside) {
            return false;
        }
        out.push((self, id));
        for (j, k) in self.kids.iter().enumerate().rev() {
            if k.hit(x, y, k.id(id, j), out) {
                return true;
            }
        }
        if inside && (self.takes() || self.kids.is_empty() || self.bg.a > 0.0) {
            return true;
        }
        out.pop();
        false
    }
    fn takes(&self) -> bool {
        self.click.is_some() || self.right.is_some() || self.drag.is_some() || self.wheel.is_some() || self.hover.is_some() || self.scroll.is_some() || self.hover_bg.is_some()
    }
    pub fn find(&self, key: &str) -> Option<&El> {
        if self.key.as_deref() == Some(key) {
            return Some(self);
        }
        self.kids.iter().find_map(|k| k.find(key))
    }
    /// every text and every name inside, for the checks
    pub fn words(&self) -> Vec<String> {
        let mine = if let Body::Text(s, _) = &self.body { Some(s.clone()) } else { None };
        mine.into_iter().chain(self.kids.iter().flat_map(|k| k.words())).collect()
    }
    pub fn keys(&self) -> Vec<String> {
        self.key.iter().cloned().chain(self.kids.iter().flat_map(|k| k.keys())).collect()
    }
}
pub struct Cx<'a> {
    pub g: &'a Gfx,
    pub z: f32,
    pub ui: &'a Ui,
}

pub fn hash<T: Hash + ?Sized>(v: &T) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

// ---------------------------------------------------------------- motion
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ease {
    Linear,
    /// opening: starts at once, long soft landing
    Glide,
    /// closing: answers right away
    Settle,
    /// leaving the screen: speeds up
    Exit,
}
impl Ease {
    pub fn at(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        let (x1, y1, x2, y2) = match self {
            Ease::Linear => return t,
            Ease::Glide => (0.2, 0.8, 0.2, 1.0),
            Ease::Settle => (0.3, 0.7, 0.1, 1.0),
            Ease::Exit => (0.4, 0.0, 1.0, 1.0),
        };
        let f = |a: f32, b: f32, s: f32| 3.0 * a * s * (1.0 - s) * (1.0 - s) + 3.0 * b * s * s * (1.0 - s) + s * s * s;
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..22 {
            let m = (lo + hi) / 2.0;
            if f(x1, x2, m) < t { lo = m } else { hi = m }
        }
        f(y1, y2, (lo + hi) / 2.0)
    }
}
struct Anim {
    from: f32,
    to: f32,
    start: f64,
    dur: f32,
    ease: Ease,
    seen: u64,
}
/// A weight on a spring: it leaves slowly, lands softly, and keeps its speed when the goal changes on the way
#[derive(Default)]
struct Spring {
    pos: f32,
    to: f32,
    /// per ms
    speed: f32,
    /// how long the way was: what is left is measured against it
    span: f32,
    seen: u64,
}
impl Spring {
    /// `ms`: about how long it takes; `damp`: 1 stops there, a little less goes slightly past it and comes back
    fn step(&mut self, dt: f32, ms: f32, damp: f32) {
        let (x, v, w) = (self.pos - self.to, self.speed, std::f32::consts::TAU / ms);
        let (x, v) = if damp >= 1.0 {
            let (k, e) = ((v + w * x) * dt, (-w * dt).exp());
            ((x + k) * e, (v - w * k) * e)
        } else {
            let (d, z) = (w * (1.0 - damp * damp).sqrt(), w * damp);
            let ((s, c), e, b) = ((d * dt).sin_cos(), (-z * dt).exp(), (v + z * x) / d);
            (e * (x * c + b * s), e * ((b * d - z * x) * c - (x * d + z * b) * s))
        };
        (self.pos, self.speed) = (self.to + x, v);
        if x.abs() < 0.0006 * self.span && v.abs() * 16.0 < 0.0006 * self.span {
            (self.pos, self.speed) = (self.to, 0.0);
        }
    }
    fn rests(&self) -> bool {
        self.pos == self.to && self.speed == 0.0
    }
}
#[derive(Default)]
struct Scroll {
    pos: f32,
    target: f32,
    max: f32,
    /// per ms
    speed: f32,
    /// 0: stops where asked, at once; 1: runs on and slows down gently
    soft: f32,
    /// how quickly the wheel is being turned, in notches of the last moments
    heat: f32,
    last: Option<std::time::Instant>,
}
impl Scroll {
    /// towards the target like a damped spring: whatever changes on the way, the speed never jumps
    fn step(&mut self, dt: f32) -> bool {
        let x = self.pos - self.target;
        if x.abs() < 0.2 && self.speed.abs() < 0.01 {
            (self.pos, self.speed, self.soft) = (self.target, 0.0, 0.0);
            return false;
        }
        let w = 0.02 + (0.0058 - 0.02) * self.soft;
        let (k, e) = ((self.speed + w * x) * dt, (-w * dt).exp());
        self.speed = (self.speed - w * k) * e;
        self.pos = self.target + (x + k) * e;
        true
    }
    fn wheel(&mut self, d: f32, gap: f32) -> bool {
        if d * (self.target - self.pos) < 0.0 {
            (self.target, self.heat) = (self.pos, 0.0); // the other way: no way to go back over
        }
        self.heat = self.heat * (-gap / 200.0).exp() + d.abs() / 96.0;
        self.soft = ((self.heat - 1.4) / 2.2).clamp(0.0, 1.0);
        let t = (self.target + d * (1.0 + 1.2 * self.soft)).clamp(0.0, self.max);
        let moved = t != self.target;
        self.target = t;
        moved
    }
}

/// how far the light of the cursor gets
const REACH: f32 = 130.0;

/// what a window remembers from one frame to the next
/// "Animation effects" are off in Windows' own settings: here too things go straight to their place
pub static STILL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn still() -> bool {
    STILL.load(std::sync::atomic::Ordering::Relaxed)
}
#[derive(Default)]
pub struct Ui {
    pub now: Cell<f64>, // ms
    /// what is being drawn has already gone: nothing of it comes in again
    pub frozen: Cell<bool>,
    dt: Cell<f32>,
    frame: Cell<u64>,
    anims: RefCell<HashMap<u64, Anim>>,
    springs: RefCell<HashMap<u64, Spring>>,
    first: RefCell<HashMap<u64, (f64, u64)>>,
    scrolls: RefCell<HashMap<String, Scroll>>,
    /// something is still moving: another frame is needed
    pub moving: Cell<bool>,
    /// only something slow is moving, for as long as it's shown: fewer frames will do
    /// (how many ms until the next one, 0: there is none)
    pub calm: Cell<f64>,
    /// its next frame is already asked for
    pub waits: Cell<bool>,
    pub over: RefCell<Vec<u64>>,
    pub held: Cell<u64>,
    pub mouse: Cell<Option<(f32, f32)>>,
    /// the light that goes after the cursor: where, how strong
    glow: Cell<((f32, f32), f32)>,
    /// something in the last frame catches it
    pub lit: Cell<bool>,
}
impl Ui {
    /// one step of the light; it isn't moved for windows where nothing catches it
    fn follow(&self) {
        let ((x, y), s) = self.glow.get();
        let (lit, m) = (self.lit.replace(false), self.mouse.get());
        let to = if m.is_some() && lit { 1.0 } else { 0.0 };
        let near = |ms: f32| 1.0 - (-self.dt.get() / ms).exp();
        let (mx, my) = m.unwrap_or((x, y));
        let k = if s < 0.01 { 1.0 } else { near(55.0) };
        let (mut at, mut s) = ((x + (mx - x) * k, y + (my - y) * k), if lit { s + (to - s) * near(90.0) } else { 0.0 });
        if (at.0 - mx).hypot(at.1 - my) < 0.3 {
            at = (mx, my);
        }
        if (s - to).abs() < 0.01 {
            s = to;
        }
        if lit && (at != (mx, my) || s != to) {
            self.moving.set(true);
        }
        self.glow.set((at, s));
    }
    /// where the light is, its strength, and whether the cursor is in this part of the window
    fn light(&self, r: R) -> ((f32, f32), f32, bool) {
        let ((at, s), m) = (self.glow.get(), self.mouse.get());
        if !self.lit.replace(true) && m.is_some() && s == 0.0 {
            self.moving.set(true); // it lights up from the next frame
        }
        (at, s, m.is_some_and(|m| r.has(m.0, m.1)))
    }
    pub fn begin(&self, now: f64) {
        // after a pause the first step is a normal one, not a leap
        self.dt.set(((now - self.now.get()) as f32).clamp(1.0, 34.0));
        self.now.set(now);
        self.moving.set(false);
        self.calm.set(0.0);
        self.follow();
        let n = self.frame.get() + 1;
        self.frame.set(n);
        if n % 512 == 0 {
            self.anims.borrow_mut().retain(|_, a| a.seen + 600 > n);
            self.springs.borrow_mut().retain(|_, a| a.seen + 600 > n);
            self.first.borrow_mut().retain(|_, a| a.1 + 600 > n);
        }
    }
    pub fn hovered(&self, id: u64) -> bool {
        self.over.borrow().contains(&id)
    }
    pub fn pressed(&self, id: u64) -> bool {
        self.held.get() == id
    }
    /// a value on its way to `to`: turns round from wherever it is when the goal changes
    pub fn to(&self, key: &str, to: f32, ms: f32, ease: Ease) -> f32 {
        self.to_id(hash(key), to, ms, ease)
    }
    pub fn to_id(&self, id: u64, to: f32, ms: f32, ease: Ease) -> f32 {
        let (now, ms) = (self.now.get(), if still() { 1.0 } else { ms });
        let mut m = self.anims.borrow_mut();
        let a = m.entry(id).or_insert(Anim { from: to, to, start: 0.0, dur: 1.0, ease, seen: 0 });
        a.seen = self.frame.get();
        let at = |a: &Anim| {
            let t = ((now - a.start) as f32 / a.dur).clamp(0.0, 1.0);
            (a.from + (a.to - a.from) * a.ease.at(t), t < 1.0)
        };
        if a.to != to {
            (a.from, a.start, a.to, a.dur, a.ease) = (at(a).0, now, to, ms.max(1.0), ease);
        }
        let (v, going) = at(a);
        if going {
            self.moving.set(true);
        }
        v
    }
    /// jump there without any animation
    pub fn set(&self, key: &str, v: f32) {
        self.anims.borrow_mut().insert(hash(key), Anim { from: v, to: v, start: 0.0, dur: 1.0, ease: Ease::Linear, seen: self.frame.get() });
    }
    /// the size and the place of what grows and shrinks
    pub fn spring(&self, key: &str, to: f32, ms: f32, damp: f32) -> f32 {
        let (mut m, n) = (self.springs.borrow_mut(), self.frame.get());
        let s = m.entry(hash(key)).or_insert(Spring { pos: to, to, seen: n, ..Default::default() });
        let again = std::mem::replace(&mut s.seen, n) == n;
        if still() {
            (s.pos, s.to, s.speed) = (to, to, 0.0);
            return to;
        }
        let rested = s.rests();
        if s.to != to {
            (s.to, s.span) = (to, (s.pos - to).abs().max(if rested { 0.0 } else { s.span }));
        }
        // it leaves from the next frame: the time since the last one was a pause
        if !rested && !again {
            s.step(self.dt.get(), ms, damp);
        }
        if !s.rests() {
            self.moving.set(true);
        }
        s.pos
    }
    /// there at once
    pub fn jump(&self, key: &str, v: f32) {
        self.springs.borrow_mut().insert(hash(key), Spring { pos: v, to: v, seen: self.frame.get(), ..Default::default() });
    }
    /// how far along (0 to 1) since something was first seen
    pub fn since(&self, id: u64, delay: f32, ms: f32) -> f32 {
        let now = self.now.get();
        let mut m = self.first.borrow_mut();
        let e = m.entry(id).or_insert((now, 0));
        e.1 = self.frame.get();
        let t = if still() { 1.0 } else { (((now - e.0) as f32 - delay) / ms).clamp(0.0, 1.0) };
        if t < 1.0 {
            self.moving.set(true);
        }
        t
    }
    pub fn dt(&self) -> f32 {
        self.dt.get()
    }
    /// keeps frames coming, for things that never stop while they're shown
    pub fn keep(&self) {
        self.moving.set(true);
    }
    pub fn keep_calm(&self, ms: f64) {
        let was = self.calm.get();
        self.calm.set(if was > 0.0 { was.min(ms) } else { ms });
    }

    fn scroll_to(&self, key: &str, max: f32) -> f32 {
        let mut m = self.scrolls.borrow_mut();
        let s = m.entry(key.to_string()).or_default();
        s.max = max;
        s.target = s.target.clamp(0.0, max);
        s.pos = s.pos.min(max.max(s.target));
        if s.step(self.dt.get()) {
            self.moving.set(true);
        }
        if s.pos < 0.0 || s.pos > max {
            (s.pos, s.speed) = (s.pos.clamp(0.0, max), 0.0);
        }
        s.pos
    }
    /// position and end
    pub fn scroll_state(&self, key: &str) -> (f32, f32) {
        self.scrolls.borrow().get(key).map_or((0.0, 0.0), |s| (s.pos, s.max))
    }
    /// by an amount; false when it was already at the end
    pub fn scroll_by(&self, key: &str, d: f32) -> bool {
        let mut m = self.scrolls.borrow_mut();
        let Some(s) = m.get_mut(key) else { return false };
        let now = std::time::Instant::now();
        let gap = s.last.replace(now).map_or(1e4, |l| (now - l).as_secs_f32() * 1000.0);
        s.wheel(d, gap)
    }
    pub fn scroll_set(&self, key: &str, v: f32, now: bool) {
        let mut m = self.scrolls.borrow_mut();
        let s = m.entry(key.to_string()).or_default();
        (s.target, s.soft) = (v.max(0.0), 0.0);
        if now {
            (s.pos, s.speed) = (s.target, 0.0);
        }
    }
    /// there, without hurry
    pub fn scroll_glide(&self, key: &str, v: f32) {
        self.scroll_set(key, v, false);
        if let Some(s) = self.scrolls.borrow_mut().get_mut(key) {
            s.soft = 0.6;
        }
    }
    /// a value that goes after `to` with some weight; asked once per frame
    pub fn trail(&self, key: &str, to: f32, soft: f32) -> f32 {
        let mut m = self.scrolls.borrow_mut();
        let s = m.entry(key.to_string()).or_insert(Scroll { pos: to, ..Scroll::default() });
        (s.target, s.soft) = (to, soft);
        if s.step(self.dt.get()) {
            self.moving.set(true);
        }
        s.pos
    }
}

// ---------------------------------------------------------------- text being typed
#[derive(Default, Clone)]
pub struct Field {
    pub text: String,
    /// caret and the other end of the selection, in UTF-16 units
    pub at: usize,
    pub sel: usize,
    pub blink: f64,
}
impl Field {
    fn u(&self) -> Vec<u16> {
        self.text.encode_utf16().collect()
    }
    pub fn len(&self) -> usize {
        self.text.encode_utf16().count()
    }
    pub fn set(&mut self, s: &str) {
        self.text = s.to_string();
        self.at = self.len();
        self.sel = self.at;
    }
    fn range(&self) -> (usize, usize) {
        let n = self.len();
        (self.at.min(self.sel).min(n), self.at.max(self.sel).min(n))
    }
    pub fn selected(&self) -> String {
        let (a, b) = self.range();
        String::from_utf16_lossy(&self.u()[a..b])
    }
    pub fn insert(&mut self, s: &str) {
        let (a, b) = self.range();
        let mut u = self.u();
        u.splice(a..b, s.encode_utf16());
        self.text = String::from_utf16_lossy(&u);
        self.at = a + s.encode_utf16().count();
        self.sel = self.at;
    }
    /// the next stop in a direction; never in the middle of a character made of two units
    fn step(&self, from: usize, fwd: bool, word: bool) -> usize {
        let u = self.u();
        let mut i = from.min(u.len());
        let blank = |c: u16| c == 32 || c == 9;
        let one = |i: usize| {
            if fwd {
                let j = (i + 1).min(u.len());
                if j < u.len() && (0xDC00..0xE000).contains(&u[j]) { j + 1 } else { j }
            } else {
                let j = i.saturating_sub(1);
                if j > 0 && (0xDC00..0xE000).contains(&u[j]) { j - 1 } else { j }
            }
        };
        if !word {
            return one(i);
        }
        if fwd {
            while i < u.len() && !blank(u[i]) { i += 1 }
            while i < u.len() && blank(u[i]) { i += 1 }
        } else {
            while i > 0 && blank(u[i - 1]) { i -= 1 }
            while i > 0 && !blank(u[i - 1]) { i -= 1 }
        }
        i
    }
    /// moving, erasing, selecting; true if the key was for the text. Text changed: second value
    pub fn key(&mut self, vk: u16, ctrl: bool, shift: bool) -> (bool, bool) {
        let before = self.text.clone();
        let (a, b) = self.range();
        let go = |f: &mut Field, to: usize| {
            f.at = to;
            if !shift {
                f.sel = to;
            }
        };
        match vk {
            0x25 => { let to = if a != b && !shift { a } else { self.step(self.at, false, ctrl) }; go(self, to) }
            0x27 => { let to = if a != b && !shift { b } else { self.step(self.at, true, ctrl) }; go(self, to) }
            0x24 => go(self, 0),
            0x23 => { let n = self.len(); go(self, n) }
            0x08 | 0x2E => {
                if a == b {
                    self.sel = self.step(self.at, vk == 0x2E, ctrl);
                }
                self.insert("");
            }
            0x41 if ctrl => { self.sel = 0; self.at = self.len(); }
            _ => return (false, false),
        }
        (true, self.text != before)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typing() {
        let mut f = Field::default();
        f.insert("ciao mondo 😀");
        assert_eq!(f.len(), 13);
        assert!(f.key(0x08, false, false).1);
        assert_eq!(f.text, "ciao mondo ");
        f.key(0x08, true, false);
        assert_eq!(f.text, "ciao ");
        f.key(0x24, false, true);
        assert_eq!(f.selected(), "ciao ");
        f.insert("x");
        assert_eq!((f.text.as_str(), f.at), ("x", 1));
    }
    #[test]
    fn eases_start_and_end() {
        for e in [Ease::Linear, Ease::Glide, Ease::Settle, Ease::Exit] {
            assert!(e.at(0.0).abs() < 1e-3 && (e.at(1.0) - 1.0).abs() < 1e-3);
            assert!((0..20).all(|i| e.at(i as f32 / 20.0) <= e.at((i + 1) as f32 / 20.0) + 1e-4), "{e:?}");
        }
    }
    #[test]
    fn a_flick_runs_on_and_a_notch_stops() {
        // notches every `gap` ms: how far it goes, and how long it still moves after the last one
        let run = |n: usize, gap: f32| {
            let mut s = Scroll { max: 1e6, ..Scroll::default() };
            let (mut jump, mut before) = (0.0f32, 0.0);
            let mut go = |s: &mut Scroll, ms: f32| {
                let mut t = 0.0;
                while t < ms && s.step(6.0) {
                    jump = jump.max((s.speed - before).abs());
                    before = s.speed;
                    t += 6.0;
                }
                t
            };
            for _ in 0..n {
                s.wheel(96.0, gap);
                go(&mut s, gap);
            }
            let left = go(&mut s, 5000.0);
            assert!((s.pos - s.target).abs() < 0.2);
            (s.pos, left, jump)
        };
        let (slow, fast) = (run(3, 600.0), run(8, 30.0));
        println!("slow {slow:?} fast {fast:?}");
        assert!((slow.0 - 288.0).abs() < 1.0 && fast.0 > 8.0 * 96.0 * 1.4);
        assert!(fast.1 > 700.0 && fast.1 < 2200.0);
        // turning the wheel back answers at once
        let mut s = Scroll { max: 1e6, ..Scroll::default() };
        (0..8).for_each(|_| { s.wheel(96.0, 30.0); (0..5).for_each(|_| { s.step(6.0); }) });
        let at = s.pos;
        s.wheel(-96.0, 30.0);
        assert!(s.target < at);
    }
    #[test]
    fn a_spring_leaves_softly_and_lands() {
        let ui = Ui::default();
        let mut now = 1000.0;
        let mut go = |to: f32, damp: f32| {
            now += 4.0;
            ui.begin(now);
            ui.spring("s", to, 400.0, damp)
        };
        assert_eq!(go(0.0, 1.0), 0.0);
        assert_eq!(go(100.0, 1.0), 0.0); // the pause before is not counted
        let (mut was, mut step, mut most) = (0.0, 0.0f32, 0.0f32);
        for n in 0..200 {
            let v = go(100.0, 1.0);
            assert!(v >= was - 1e-3 && v <= 100.0, "{n}: {v}");
            most = most.max((v - was - step).abs()); // the speed never jumps
            (step, was) = (v - was, v);
        }
        assert_eq!(was, 100.0);
        assert!(most < 0.6, "{most}");
        // turned round halfway it slows down before it goes back
        (0..20).for_each(|_| _ = go(0.0, 1.0));
        let (a, b) = (go(0.0, 1.0), go(100.0, 1.0));
        assert!(b < a);
        let top = (0..200).map(|_| go(100.0, 0.85)).fold(0.0, f32::max);
        assert!(top > 100.0 && top < 104.0 && go(100.0, 0.85) == 100.0, "{top}");
    }
    #[test]
    fn an_animation_turns_round_where_it_is() {
        let ui = Ui::default();
        ui.begin(1000.0);
        assert_eq!(ui.to("a", 0.0, 100.0, Ease::Linear), 0.0);
        ui.to("a", 10.0, 100.0, Ease::Linear);
        ui.begin(1050.0);
        assert!((ui.to("a", 10.0, 100.0, Ease::Linear) - 5.0).abs() < 0.01);
        assert!((ui.to("a", 0.0, 100.0, Ease::Linear) - 5.0).abs() < 0.01);
        ui.begin(1150.0);
        assert_eq!(ui.to("a", 0.0, 100.0, Ease::Linear), 0.0);
    }
}
