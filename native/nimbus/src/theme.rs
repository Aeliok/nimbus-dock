//! The look: every colour the dock uses, worked out from the settings and the accent
use crate::color::*;
use crate::config::Config;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Controls {
    Original,
    Themed,
    Glyph,
    Outline,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Corners {
    /// plain, as in Windows and GNOME: a flat bar, slightly rounded panels and buttons
    Default,
    /// as round as they go
    Rounder,
    Square,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Theme {
    pub glass: bool,
    pub light: bool,
    /// which of the blurs, for the see-through one (`look::BLURS`)
    pub blur: usize,
    pub corners: Corners,
    pub ctl: Controls,
    pub fg: C,
    pub dim: C,
    pub faint: C,
    pub card: C,
    pub card_hi: C,
    pub line: C,
    pub edge: C,
    pub rim: C,
    pub track: C,
    pub seed: C,
    pub accent: C,
    pub accent_bg: C,
    pub accent_fg: C,
    pub hot: C,
    pub hot_bg: C,
    pub hot_fg: C,
    pub play: C,
    pub play_fg: C,
    pub fill: C,
    pub red: C,
    pub orange: C,
    pub green: C,
    /// day name, late events, today in the calendar
    pub day: C,
    pub day_fg: C,
    pub isl: C,
    /// menus, notifications
    pub float: C,
    /// the panel, and what it is painted with over the blurred wallpaper when that shows through
    pub base: C,
    /// the same for the bar, which lets more through
    pub bar: C,
    /// the four plates' styles
    pub tog_bg: C,
    pub seg_on: C,
    pub tab_on: C,
    pub tab_ico: C,
    pub tab_ico_on: C,
    pub btn_ico: C,
    pub run_dot: C,
    pub active_dot: C,
    pub desk_on: C,
    /// CPU, GPU, RAM, disk, network
    pub sys: [C; 5],
    /// contour of plates (outline style)
    pub ring: Option<C>,
    pub ring_on: Option<C>,
}

/// The two tones of a colour, of the same hue: the first for signs, buttons and sliders, the second for the plates under them.
/// One chosen by hand stays nearer to what it is than one taken from a picture.
pub fn duo(seed: C, own: bool, light: bool) -> (C, C) {
    let (l, c, h) = seed.lch();
    let (tl, tc) = match (own, light) {
        (true, true) => (l.clamp(0.44, 0.56), c.min(0.19)),
        (true, false) => (l.clamp(0.7, 0.86), c.min(0.17)),
        (false, true) => (0.5, (c * 1.19).min(0.14)),
        (false, false) => (0.82, (c * 0.85).min(0.1)),
    };
    (oklch(tl, tc, h), if light { oklch(0.9, (tc * 0.4).min(0.05), h) } else { oklch(0.33, (tc * 0.7).min(0.1), h) })
}
/// The same two for the icons of the apps, further from each other: they are small, and have to be told apart at a glance.
pub fn signs(seed: C, own: bool, light: bool) -> (C, C) {
    let (tone, under) = duo(seed, own, light);
    let ((l, c, h), (_, pc, _)) = (tone.lch(), under.lch());
    if light {
        (oklch((l - 0.1).clamp(0.35, 0.4), c, h), oklch(0.93, pc * 0.8, h))
    } else {
        (oklch((l + 0.1).clamp(0.84, 0.9), c * 0.75, h), oklch(0.27, pc * 0.9, h))
    }
}
impl Theme {
    pub fn new(cfg: &Config, seed: C) -> Theme {
        let (glass, light) = (cfg.theme == "glass", cfg.theme == "white");
        let ctl = match cfg.controls.as_str() {
            "themed" => Controls::Themed,
            "glyph" => Controls::Glyph,
            "outline" => Controls::Outline,
            _ => Controls::Original,
        };
        let own = cfg.accent == "own";
        let fg = rgb(0xf5f5f7);
        let mut t = Theme {
            glass,
            light,
            blur: crate::look::blur_of(cfg),
            corners: match cfg.corners.as_str() {
                "square" => Corners::Square,
                "rounded" => Corners::Rounder,
                _ => Corners::Default,
            },
            ctl,
            fg,
            dim: white(0.7),
            faint: white(0.42),
            card: white(0.06),
            card_hi: white(0.11),
            line: white(0.09),
            edge: white(0.13),
            rim: white(0.055),
            track: white(0.14),
            seed,
            accent: seed,
            accent_bg: seed,
            accent_fg: if own && seed.lch().0 > 0.72 { rgb(0x101014) } else { white(1.0) },
            hot: rgb(0xff9f0a),
            hot_bg: rgb(0xff9f0a),
            hot_fg: black(1.0),
            play: white(1.0),
            play_fg: black(1.0),
            fill: white(1.0),
            red: rgb(0xff453a),
            orange: rgb(0xff9f0a),
            green: rgb(0x30d158),
            day: rgb(0xff453a),
            day_fg: white(1.0),
            isl: white(1.0),
            base: black(1.0),
            bar: black(1.0),
            float: rgb(0x0c0c0e),
            tog_bg: NONE,
            seg_on: NONE,
            tab_on: NONE,
            tab_ico: NONE,
            tab_ico_on: NONE,
            btn_ico: NONE,
            run_dot: white(0.55),
            active_dot: seed,
            desk_on: NONE,
            sys: [rgb(0x5ee3e0), rgb(0x64c8ff), rgb(0x4a9dff), rgb(0x7a7cff), rgb(0xb48cff)],
            ring: None,
            ring_on: None,
        };
        if glass {
            // the wallpaper, blurred, under a shade: how thick is for the user to say
            let (blue, on) = (rgb(0xf2f3f5), rgb(0x17181a));
            t.day = blue;
            t.day_fg = on;
            t.accent_fg = on;
            t.accent = blue;
            t.accent_bg = blue;
            t.play = blue;
            t.play_fg = on;
            t.hot_bg = blue;
            t.hot_fg = on;
            t.card = white(0.05);
            t.fg = white(1.0);
            t.dim = white(0.82);
            t.faint = white(0.62);
            t.rim = white(0.07);
            t.edge = white(0.15);
            t.active_dot = white(1.0);
            t.float = rgba(27, 28, 29, 0.97);
            t.sys = [1.0, 0.86, 0.74, 0.64, 0.56].map(white);
            let (shade, most, least) = crate::look::BLURS[t.blur].shade;
            let a = most + (least - most) * cfg.glass_transparency;
            t.bar = shade.a(a);
            t.base = shade.a(a + (1.0 - a) * 0.3); // there is more to read in there
        }
        if light {
            let ink = rgb(0x0b0b10);
            t.fg = ink;
            t.dim = black(0.66);
            t.faint = black(0.5);
            t.card = black(0.04);
            t.card_hi = black(0.08);
            t.line = black(0.09);
            t.edge = black(0.12);
            t.rim = black(0.05);
            t.track = black(0.12);
            t.fill = ink;
            t.play = ink;
            t.play_fg = white(1.0);
            t.isl = ink;
            t.active_dot = ink;
            t.run_dot = black(0.45);
            t.base = white(1.0);
            t.bar = white(1.0);
            t.float = rgb(0xfcfcfd);
            t.sys = [rgb(0x0aa8a4), rgb(0x0a9fd8), rgb(0x2f7bff), rgb(0x5856d6), rgb(0x9b59e0)];
        }
        if !glass {
            t.bar = t.bar.a(1.0 - 0.65 * cfg.transparency);
            t.base = t.base.a(1.0 - 0.12 * cfg.transparency);
        }
        t.tog_bg = if light { black(0.07) } else if glass { white(0.1) } else { t.card_hi };
        t.seg_on = if light { white(1.0) } else if glass { white(0.17) } else { t.card_hi };

        let (_, c, h) = seed.lch();
        if ctl == Controls::Themed {
            let (tone, _) = duo(seed, own, light);
            let ink = if light { white(1.0) } else { oklch(0.25, (c * 0.51).min(0.06), h) };
            t.accent = tone;
            t.accent_bg = tone;
            t.accent_fg = ink;
            t.fill = tone;
            t.play = tone;
            t.play_fg = ink;
            t.hot = tone;
            t.hot_bg = tone;
            t.hot_fg = ink;
            t.isl = tone;
            t.day = tone;
            t.day_fg = ink;
            t.orange = tone;
            t.active_dot = tone;
            t.track = if light { oklch(0.5, (c * 0.85).min(0.1), h).a(0.2) } else { oklch(0.8, (c * 0.77).min(0.09), h).a(0.2) };
            let (sl, sc) = if light { (0.55, (c * 1.19).min(0.14)) } else { (0.82, (c * 0.85).min(0.1)) };
            t.sys = if own { [0.12, 0.06, 0.0, -0.07, -0.14].map(|d| oklch(tone.lch().0 + d, sc, h)) } else { [-44.0, -22.0, 0.0, 22.0, 44.0].map(|d| oklch(sl, sc, h + d)) };
            t.sys[2] = tone;
        }
        if t.corners == Corners::Default {
            t.rim = NONE; // plain cards, without a contour
        }
        t.tab_on = t.card_hi;
        t.tab_ico = t.dim;
        t.tab_ico_on = t.accent;
        t.btn_ico = t.fg;
        t.desk_on = t.fg;
        t
    }
    /// what is behind can be seen: nothing may be painted twice
    pub fn sheer(&self) -> bool {
        self.glass || self.bar.a < 1.0
    }
    /// inside the panel, the "only symbols" and "contours" styles change some colours
    pub fn panel(&self) -> Theme {
        let mut t = self.clone();
        if !matches!(self.ctl, Controls::Glyph | Controls::Outline) {
            return t;
        }
        t.accent = t.fg;
        t.accent_bg = t.fg;
        t.fill = t.fg;
        t.hot = t.fg;
        t.hot_bg = t.fg;
        t.play = NONE;
        t.play_fg = t.fg;
        t.accent_fg = if self.light { white(1.0) } else { rgb(0x101014) };
        t.hot_fg = t.accent_fg;
        t.tog_bg = NONE;
        t.tab_ico_on = t.fg;
        if self.ctl == Controls::Glyph {
            t.card = if self.light { black(0.03) } else { white(0.035) };
            t.rim = if self.glass { white(0.07) } else { NONE };
        } else {
            t.card = NONE;
            t.rim = t.fg.a(0.17);
            t.ring = Some(t.fg.a(0.3));
            t.ring_on = Some(t.fg);
        }
        t
    }
    /// only symbols or contours: no filled plates
    pub fn bare(&self) -> bool {
        matches!(self.ctl, Controls::Glyph | Controls::Outline)
    }
    pub fn square(&self) -> bool {
        self.corners == Corners::Square
    }
    /// `r`: the corner of a control when they are as round as they go
    pub fn radius(&self, r: f32) -> f32 {
        match self.corners {
            Corners::Default => r.min((4.0 + r * 0.25).min(8.0)),
            Corners::Rounder => r,
            Corners::Square => r.min(2.0),
        }
    }
    /// the same for the bar, the panel and what floats on the screen
    pub fn outer(&self, r: f32) -> f32 {
        match self.corners {
            Corners::Default => r.min(12.0),
            Corners::Rounder => r,
            Corners::Square => 0.0,
        }
    }
    pub fn wx(&self, kind: &str) -> C {
        match (kind, self.light) {
            ("sun" | "storm", true) => rgb(0xe09a00),
            ("rain", true) => rgb(0x1f7fd6),
            (_, true) => rgb(0x5b6b8c),
            ("sun", _) => rgb(0xffd60a),
            ("moon", _) => rgb(0xc9d4ff),
            ("rain", _) => rgb(0x6cb8ff),
            ("snow", _) => rgb(0xcfe9ff),
            ("storm", _) => rgb(0xffc531),
            _ => rgb(0xc5cad3),
        }
    }
}
