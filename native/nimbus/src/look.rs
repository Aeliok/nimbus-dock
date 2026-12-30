//! The wallpaper: its colour becomes the accent, its blurred picture stands behind the see-through theme
use crate::app::App;
use crate::color::*;
use crate::gfx::*;
use crate::images::{self, Style};
use crate::sys::{env, log};
use crate::theme::Theme;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Default)]
pub struct Look {
    /// which wallpaper the accent was taken from
    wall: String,
    /// and what the glass was made of
    glass_of: String,
    pub glass: Option<Img>,
    /// small, for the samples in the settings: the wallpaper, then behind each blur
    pub mini: Option<(Img, [Img; 3])>,
    mini_of: String,
}
/// A way to let the wallpaper through
pub struct Blur {
    pub id: &'static str,
    pub name: &'static str,
    pub says: &'static str,
    /// how soft (on a picture 960 wide), how strong the colours, how bright the bright parts may be
    soft: f32,
    colors: f32,
    bright: f32,
    /// what goes over it, and how much of it at least and at most transparent
    pub shade: (C, f32, f32),
}
pub const BLURS: [Blur; 3] = [
    Blur { id: "mica", name: "Mica", says: "dark, with a hint of the wallpaper", soft: 26.0, colors: 1.1, bright: 0.34, shade: (rgb(0x17191a), 0.94, 0.5) },
    Blur { id: "clear", name: "Clear", says: "the wallpaper in full color", soft: 9.0, colors: 1.35, bright: 0.44, shade: (rgb(0x0a0c0c), 0.6, 0.0) },
    Blur { id: "frost", name: "Frosted", says: "a grey veil over soft shapes", soft: 15.0, colors: 0.95, bright: 0.42, shade: (rgb(0x2a2d2e), 0.85, 0.2) },
];
pub fn blur_of(c: &crate::config::Config) -> usize {
    BLURS.iter().position(|b| b.id == c.blur).unwrap_or(0)
}
/// the wallpaper behind the dock. Bright ones are turned down, so that white words can be read on any
fn behind(p: &crate::gfx::Pic, b: &Blur) -> crate::gfx::Pic {
    let q = images::blur(p, b.soft * p.w as f32 / 960.0, b.colors, 1.0);
    let mut l: Vec<u8> = q.px.chunks_exact(4).step_by(7).map(|c| (0.0722 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.2126 * c[2] as f32) as u8).collect();
    l.sort_unstable();
    let top = l.get(l.len() * 97 / 100).copied().unwrap_or(0) as f32 / 255.0;
    if top <= b.bright { q } else { images::blur(&q, 0.1, 1.0, b.bright / top) }
}
pub const BLUE: C = rgb(0x2f7bff);

/// the colour when it doesn't come from the wallpaper. One chosen by hand is kept within what can be seen on the dock
fn fixed(c: &crate::config::Config) -> Option<C> {
    match c.accent.as_str() {
        "wallpaper" => None,
        "own" => C::hex(&c.accent_color).map(|c| {
            let (l, q, h) = c.lch();
            if (0.5..=0.86).contains(&l) { c } else { oklch(l.clamp(0.5, 0.86), q, h) }
        }),
        _ => Some(BLUE),
    }
}
/// how the icons of the apps are drawn; none: as they are
pub fn style(c: &crate::config::Config, mode: &str, seed: C) -> Option<Style> {
    let light = c.theme == "white";
    let (ink, plate) = crate::theme::signs(seed, c.accent == "own", light);
    let of = |c: C| if mode == "themed" { c.to_hex() } else { String::new() };
    (mode != "original").then(|| Style { mode: mode.into(), ink: of(ink), plate: of(plate), light, square: c.corners == "square" })
}
/// the colours follow the settings and the accent
pub fn retheme(a: &mut App) {
    let style = style(&a.cfg, &a.cfg.icon_theme, a.seed);
    a.icons.restyle(style);
    a.theme = Theme::new(&a.cfg, a.seed);
    a.ptheme = a.theme.panel();
    firefox(a);
    a.dirty();
}
/// the file of the wallpaper: what Windows says, or else the copy it keeps. That copy, a plain JPEG, also stands for the kinds
/// that take seconds to read (HDR pictures)
fn wall_file(said: Option<&str>) -> Option<PathBuf> {
    let kept = Path::new(&env("APPDATA")).join(r"Microsoft\Windows\Themes\TranscodedWallpaper");
    let said = PathBuf::from(said.unwrap_or(""));
    let slow = matches!(crate::sys::ext(&said.to_string_lossy()).as_str(), "jxr" | "wdp" | "hdp" | "heic" | "heif" | "avif" | "tif" | "tiff");
    let all = if slow { [kept, said] } else { [said, kept] };
    all.into_iter().find(|p| p.is_file())
}
fn stamp(p: &Path) -> String {
    let when = std::fs::metadata(p).and_then(|m| m.modified()).map(|t| format!("{t:?}")).unwrap_or_default();
    format!("{}|{when}", p.display())
}
/// the small wallpapers of the settings, when they are opened
pub fn minis(a: &mut App) {
    a.ask("wallget", json!({}), |a, r| {
        let Some(p) = wall_file(r.ok().as_ref().and_then(|v| v.as_str())) else { return };
        let key = stamp(&p);
        if a.look.mini_of == key {
            return;
        }
        a.job(
            move || {
                let p = images::read(&std::fs::read(&p).ok()?, 320, 0)?;
                let all = BLURS.map(|b| behind(&p, &b));
                Some((p, all))
            },
            move |a, r| {
                let Some((p, all)) = r else { return };
                a.look.mini = Some((Rc::new(p), all.map(Rc::new)));
                a.look.mini_of = key;
                a.dirty();
            },
        );
    });
}
/// the wallpaper may have changed: a slideshow, another program, the settings
pub fn refresh(a: &mut App) {
    if let Some(c) = fixed(&a.cfg).filter(|c| a.seed != *c) {
        a.seed = c;
        a.look.wall.clear();
        retheme(a);
    }
    let glass = a.cfg.theme == "glass";
    if a.cfg.accent != "wallpaper" && !glass {
        a.look.glass = None;
        a.look.glass_of.clear();
        return;
    }
    a.ask("wallget", json!({}), move |a, r| {
        let Some(p) = wall_file(r.ok().as_ref().and_then(|v| v.as_str())) else { return };
        let key = stamp(&p);
        let kind = blur_of(&a.cfg);
        let gkey = format!("{key}|{kind}");
        let (want_c, want_g) = (a.cfg.accent == "wallpaper" && a.look.wall != key, glass && a.look.glass_of != gkey);
        if !want_c && !want_g {
            return;
        }
        a.job(
            move || {
                let bytes = std::fs::read(&p).ok()?;
                let c = if want_c { images::read(&bytes, 160, 0).map(|p| of_wallpaper(&p.px)) } else { None };
                let g = if want_g { images::read(&bytes, 960, 0).map(|p| behind(&p, &BLURS[kind])) } else { None };
                Some((c, g))
            },
            move |a, r| {
                let Some((c, g)) = r else { return };
                if let Some(c) = c {
                    a.look.wall = key;
                    a.seed = c;
                    retheme(a);
                }
                if let Some(g) = g {
                    a.look.glass_of = gkey;
                    a.look.glass = Some(Rc::new(g));
                    a.dirty();
                }
            },
        );
    });
}

// ---------------------------------------------------------------- the Nimbus theme for Firefox
fn seeds() -> Vec<PathBuf> {
    let dir = Path::new(&env("APPDATA")).join(r"Mozilla\Firefox\Profiles");
    let Ok(d) = std::fs::read_dir(dir) else { return Vec::new() };
    d.flatten().map(|p| p.path().join(r"chrome\nimbus-seed.css")).filter(|p| p.is_file()).collect()
}
/// the colours the dock is painted with, under the names of that theme. It works them out from the accent by itself, which is
/// only right for the plain look: these are stronger
/// `hdr`: the dock's own colours are livelier there (hdr.rs), Firefox's are not: it gets the result
fn palette(t: &Theme, seed: C, hdr: bool) -> String {
    let css = |c: C| {
        let c = if hdr {
            let [r, g, b] = crate::hdr::light([c.r, c.g, c.b], 1.0).map(|v| to_srgb(v.clamp(0.0, 1.0)));
            C { r, g, b, a: c.a }
        } else {
            c
        };
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("rgb({} {} {} / {:.3})", q(c.r), q(c.g), q(c.b), c.a.clamp(0.0, 1.0))
    };
    // a window of Firefox is never see-through
    let base = t.base.a(1.0);
    let all = [
        ("tone", t.accent),
        ("tone-hi", t.accent.mix(t.fg, 0.25)),
        ("ink", t.accent_fg),
        ("base", base),
        ("float", if t.light { t.float } else { base.mix(white(1.0), 0.025) }.a(1.0)),
        ("raise", base.mix(t.fg, 0.07).a(1.0)),
        ("fg", t.fg),
        ("dim", t.dim),
        ("faint", t.faint),
        ("card", t.card),
        ("card-hi", t.card_hi),
        ("card-on", t.tab_on),
        ("edge", if t.light { t.line } else { t.edge }),
        ("icon", t.btn_ico),
    ];
    let mut s = format!("/* Written by Nimbus: the colours of the dock. */\n:root {{\n  --nb-seed: {};\n  --nb-scheme: {};\n", seed.to_hex(), if t.light { "light" } else { "dark" });
    all.iter().for_each(|(n, c)| s += &format!("  --nb-{n}: {} !important;\n", css(*c)));
    s + "}\n"
}
/// it takes them from this file, in the profiles that have the theme; Firefox reads it when it starts
pub fn firefox(a: &mut App) {
    // at the start the wallpaper hasn't been read yet
    if a.bench || (a.cfg.accent == "wallpaper" && a.look.wall.is_empty()) {
        return;
    }
    let (c, css) = (a.seed.to_hex(), palette(&a.theme, a.seed, a.cfg.hdr && a.screens.iter().any(|s| s.primary && s.hdr.is_some())));
    a.job(
        move || {
            for f in seeds() {
                if std::fs::read_to_string(&f).is_ok_and(|was| was != css) {
                    match std::fs::write(&f, &css) {
                        Ok(()) => log(&format!("firefox colours: {c}")),
                        Err(e) => log(&format!("firefox colours: {e}")),
                    }
                }
            }
        },
        |_, _| {},
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    /// white words on the see-through dock, over the brightest wallpaper there can be and as clear as it goes
    #[test]
    fn words_can_be_read_on_any_wallpaper() {
        let lin = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        for b in &BLURS {
            let p = crate::gfx::Pic { w: 64, h: 36, px: vec![255; 64 * 36 * 4] };
            let q = behind(&p, b);
            let (s, _, least) = b.shade;
            let l = lin(q.px[0] as f32 / 255.0 * (1.0 - least) + s.r * least);
            let k = 1.05 / (l + 0.05);
            assert!(k >= 4.5, "{}: {k}", b.id);
        }
    }
    #[test]
    fn firefox_gets_solid_surfaces() {
        for theme in ["nimbus", "glass", "white"] {
            for clear in [0.0, 0.5, 1.0] {
                let c = crate::config::Config::checked(json!({ "theme": theme, "transparency": clear, "glassTransparency": clear }).as_object().unwrap().clone());
                let s = palette(&Theme::new(&c, rgb(0xc163b9)), rgb(0xc163b9), clear == 0.5);
                for n in ["base", "float", "raise"] {
                    let l = s.lines().find(|l| l.contains(&format!("--nb-{n}:"))).unwrap();
                    assert!(l.contains("/ 1.000)"), "{theme} {clear}: {l}");
                }
            }
        }
    }
}