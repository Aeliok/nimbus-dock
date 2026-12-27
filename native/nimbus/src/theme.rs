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
    pub album: bool,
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
    /// the bar, the panel
    pub base: C,
    /// menus, notifications
    pub float: C,
    /// over the glass
    pub tint: C,
    /// the same over the bar alone, darker than the panels
    pub bar_tint: C,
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
impl Theme {
    pub fn new(cfg: &Config, seed: C, base_l: Option<f32>) -> Theme {
        let glass = cfg.theme != "nimbus";
        let light = cfg.theme == "glasslight";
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
            album: cfg.material == "album",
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
            base: match cfg.material.as_str() {
                "smoked" => black(0.72),
                "album" => black(0.86),
                _ => black(1.0),
            },
            float: rgb(0x0c0c0e),
            tint: NONE,
            bar_tint: NONE,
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
            // dark glass after GNOME's: smoky neutral grey that barely lets the wallpaper through, a hairline around it, and
            // white for what is on
            let blue = if light { rgb(0x0a84ff) } else { rgb(0xf2f3f5) };
            let on = if light { white(1.0) } else { rgb(0x17181a) };
            t.accent_fg = on;
            if !light {
                t.day = blue;
                t.day_fg = on;
            }
            t.accent = blue;
            t.accent_bg = blue;
            t.play = blue;
            t.play_fg = on;
            t.hot = rgb(0xff9f0a);
            t.hot_bg = blue;
            t.hot_fg = on;
            t.card = white(0.05);
            t.card_hi = white(0.11);
            t.line = white(0.09);
            t.fg = white(1.0);
            t.dim = white(0.82);
            t.faint = white(0.62);
            t.rim = if light { NONE } else { white(0.07) };
            t.edge = if light { NONE } else { white(0.15) };
            t.active_dot = white(1.0);
            t.base = rgba(27, 28, 29, 0.9);
            t.float = rgba(27, 28, 29, 0.97);
            t.tint = rgba(23, 24, 25, if cfg.material == "solid" { 0.92 } else { 0.8 });
            t.bar_tint = rgba(6, 7, 8, if cfg.material == "solid" { 0.85 } else { 0.7 });
            if !light {
                t.sys = [1.0, 0.86, 0.74, 0.64, 0.56].map(white);
            }
        }
        if light {
            t.fg = rgb(0x0b0b10);
            t.dim = black(0.7);
            t.faint = black(0.56);
            t.card = white(0.42);
            t.card_hi = white(0.72);
            t.line = black(0.1);
            t.track = black(0.12);
            t.fill = rgb(0x0a84ff);
            t.active_dot = rgb(0x0b0b10);
            t.run_dot = black(0.45);
            t.base = rgba(236, 239, 245, 0.85);
            t.float = rgba(250, 250, 252, 0.96);
            t.tint = match cfg.material.as_str() {
                "solid" => rgba(244, 246, 250, 0.6),
                "album" => white(0.22),
                _ => white(0.26),
            };
            t.sys = [rgb(0x0aa8a4), rgb(0x0a9fd8), rgb(0x2f7bff), rgb(0x5856d6), rgb(0x9b59e0)];
        }
        t.tog_bg = if light { white(0.45) } else if glass { white(0.1) } else { t.card_hi };
        t.seg_on = if light { white(0.85) } else if glass { white(0.17) } else { t.card_hi };

        let (_, c, h) = seed.lch();
        let before = t.clone();
        if ctl == Controls::Themed || cfg.bar_color {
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
            let plate = oklch(0.8, (c * 0.77).min(0.09), h);
            if light {
                t.card = oklch(0.96, (c * 0.26).min(0.03), h).a(0.5);
                t.card_hi = oklch(0.98, (c * 0.17).min(0.02), h).a(0.8);
                t.track = oklch(0.5, (c * 0.85).min(0.1), h).a(0.2);
            } else {
                t.card = plate.a(0.085);
                t.card_hi = plate.a(0.16);
                t.track = plate.a(0.2);
                t.fg = oklch(0.965, (c * 0.1).min(0.012), h);
                t.dim = oklch(0.9, (c * 0.3).min(0.035), h).a(0.76);
                t.faint = oklch(0.9, (c * 0.3).min(0.035), h).a(0.5);
            }
            if !glass {
                t.rim = plate.a(0.08);
                t.edge = oklch(0.8, (c * 0.51).min(0.06), h).a(0.16);
            }
            let (sl, sc) = if light { (0.55, (c * 1.19).min(0.14)) } else { (0.82, (c * 0.85).min(0.1)) };
            t.sys = if own { [0.12, 0.06, 0.0, -0.07, -0.14].map(|d| oklch(tone.lch().0 + d, sc, h)) } else { [-44.0, -22.0, 0.0, 22.0, 44.0].map(|d| oklch(sl, sc, h + d)) };
            t.sys[2] = tone;
            // a colour chosen by hand is plainly seen on the bar: its dark tone, darker than the plates
            let l = base_l.unwrap_or(if own { 0.215 } else { 0.185 });
            let dark = if own { (c * 0.45).min(0.065) } else { (c * 0.32).min(0.045) };
            let float = oklch((l + 0.025).max(0.13), dark, h);
            if !glass {
                t.base = oklch(l, dark, h).a(match cfg.material.as_str() {
                    "smoked" => 0.78,
                    "album" => 0.9,
                    _ => 1.0,
                });
                t.float = float;
            } else if !light {
                t.float = float.a(0.94);
                let solid = cfg.material == "solid";
                t.tint = oklch(0.21, if own { dark } else { (c * 0.2).min(0.022) }, h).a(if solid { 0.92 } else { 0.8 });
                t.bar_tint = oklch(if own { 0.17 } else { 0.13 }, if own { dark } else { (c * 0.15).min(0.016) }, h).a(if solid { 0.85 } else { 0.7 });
            } else {
                t.tint = oklch(0.95, (c * 0.3).min(0.035), h).a(if cfg.material == "solid" { 0.66 } else { 0.36 });
            }
            if !glass {
                t.tog_bg = t.card_hi;
                t.seg_on = t.card_hi;
            }
            t.run_dot = tone.fade(0.6);
            t.active_dot = tone;
            t = match (ctl == Controls::Themed, cfg.bar_color) {
                (true, true) => t,
                (true, false) => t.over(before),
                (false, _) => before.over(t),
            };
        }
        let tinted = cfg.bar_color;
        if light {
            t.bar_tint = t.tint;
        }
        if t.corners == Corners::Default {
            t.rim = NONE; // plain cards, without a contour
        }
        t.tab_on = if tinted { t.accent.a(0.24) } else { t.card_hi };
        t.tab_ico = if tinted { t.accent.mix_lab(t.fg, 0.28) } else { t.dim };
        t.tab_ico_on = t.accent;
        t.btn_ico = if tinted { t.accent.mix_lab(t.fg, 0.28) } else { t.fg };
        t.desk_on = if tinted { t.accent } else { t.fg };
        t
    }
    /// these buttons, sliders and symbols on the bar and the panels of another
    fn over(self, b: Theme) -> Theme {
        Theme { card: b.card, card_hi: b.card_hi, fg: b.fg, dim: b.dim, faint: b.faint, rim: b.rim, edge: b.edge, base: b.base, float: b.float, tint: b.tint, bar_tint: b.bar_tint, tog_bg: b.tog_bg, seg_on: b.seg_on, run_dot: b.run_dot, ..self }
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
            t.card = white(if self.light { 0.24 } else { 0.035 });
            t.rim = if self.glass && !self.light { white(0.07) } else { NONE };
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
