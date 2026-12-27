//! Colours: sRGB with alpha, OKLCH, and the colour of a wallpaper

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct C {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

pub const fn rgba(r: u8, g: u8, b: u8, a: f32) -> C {
    C { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a }
}
pub const fn rgb(v: u32) -> C {
    rgba((v >> 16) as u8, (v >> 8) as u8, v as u8, 1.0)
}
pub const fn white(a: f32) -> C {
    C { r: 1.0, g: 1.0, b: 1.0, a }
}
pub const fn black(a: f32) -> C {
    C { r: 0.0, g: 0.0, b: 0.0, a }
}
pub const NONE: C = black(0.0);

fn to_lin(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}
pub fn to_srgb(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.0031308 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}
fn lin_to_lab(r: f32, g: f32, b: f32) -> [f32; 3] {
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}
fn lab_to_lin(l: f32, a: f32, b: f32) -> [f32; 3] {
    let x = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let y = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let z = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * x - 3.307_711_6 * y + 0.230_969_94 * z,
        -1.268_438 * x + 2.609_757_4 * y - 0.341_319_38 * z,
        -0.004_196_086_3 * x - 0.703_418_6 * y + 1.707_614_7 * z,
    ]
}

impl C {
    pub fn a(self, a: f32) -> C {
        C { a, ..self }
    }
    pub fn fade(self, k: f32) -> C {
        C { a: self.a * k, ..self }
    }
    pub fn hex(s: &str) -> Option<C> {
        let s = s.strip_prefix('#')?;
        (s.len() == 6).then(|| u32::from_str_radix(s, 16).ok().map(rgb))?
    }
    pub fn to_hex(self) -> String {
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", q(self.r), q(self.g), q(self.b))
    }
    /// a step from this colour to another, weighing by how opaque each is (like color-mix in sRGB)
    pub fn mix(self, o: C, k: f32) -> C {
        let k = k.clamp(0.0, 1.0);
        let a = self.a * (1.0 - k) + o.a * k;
        if a <= 0.0 {
            return C { a: 0.0, ..o };
        }
        let f = |x: f32, y: f32| (x * self.a * (1.0 - k) + y * o.a * k) / a;
        C { r: f(self.r, o.r), g: f(self.g, o.g), b: f(self.b, o.b), a }
    }
    pub fn lab(self) -> [f32; 3] {
        lin_to_lab(to_lin(self.r), to_lin(self.g), to_lin(self.b))
    }
    pub fn mix_lab(self, o: C, k: f32) -> C {
        let (x, y) = (self.lab(), o.lab());
        let v = lab_to_lin(x[0] + (y[0] - x[0]) * k, x[1] + (y[1] - x[1]) * k, x[2] + (y[2] - x[2]) * k);
        C { r: to_srgb(v[0]), g: to_srgb(v[1]), b: to_srgb(v[2]), a: self.a + (o.a - self.a) * k }
    }
    /// lightness, chroma, hue in degrees
    pub fn lch(self) -> (f32, f32, f32) {
        let [l, a, b] = self.lab();
        (l, a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.0))
    }
}

/// OKLCH to the screen: less chroma until the screen can show it
pub fn oklch(l: f32, mut c: f32, h: f32) -> C {
    let (s, k) = h.to_radians().sin_cos();
    loop {
        let v = lab_to_lin(l, c * k, c * s);
        if c > 0.0 && v.iter().any(|x| !(-0.0005..=1.0005).contains(x)) {
            c = if c < 0.004 { 0.0 } else { c * 0.95 };
            continue;
        }
        return C { r: to_srgb(v[0]), g: to_srgb(v[1]), b: to_srgb(v[2]), a: 1.0 };
    }
}

pub struct WallColour {
    pub accent: C,
    /// how light the themed surfaces are, when the picture is very dark
    pub base: Option<f32>,
}
/// The wallpaper's colour, as the eye weighs it: how much of the picture a hue covers and how strong it is there.
/// Few or faint coloured pixels give a faint colour; next to none, a plain grey. Pixels are BGRA.
pub fn of_wallpaper(d: &[u8]) -> WallColour {
    let n = (d.len() / 4) as f32;
    let mut hue = [[0f32; 4]; 36]; // for each 10° of hue: weight, its direction (a, b), chroma
    let (mut light, mut lit) = (0.0, 0.0);
    for p in d.chunks_exact(4) {
        let f = |v: u8| to_lin(v as f32 / 255.0);
        let [l, a, b] = lin_to_lab(f(p[2]), f(p[1]), f(p[0]));
        let c = a.hypot(b);
        let seen = ((l - 0.12) / 0.2).clamp(0.0, 1.0); // black has no say
        light += l;
        lit += seen;
        let w = (c - 0.015) * seen; // below 0.015 it reads as grey
        if w <= 0.0 {
            continue;
        }
        let q = &mut hue[(b.atan2(a).to_degrees().rem_euclid(360.0) / 10.0) as usize % 36];
        for (x, v) in q.iter_mut().zip([w, w * a / c, w * b / c, w * c]) {
            *x += v;
        }
    }
    let mut best = [0f32; 4]; // the strongest 50° of hue
    for k in 0..36 {
        let mut t = [0f32; 4];
        for j in 0..5 {
            for (x, v) in t.iter_mut().zip(hue[(k + j + 34) % 36]) {
                *x += v;
            }
        }
        if t[0] > best[0] {
            best = t;
        }
    }
    let amount = best[0] / lit.max(n * 0.01);
    let known = ((amount - 0.0011) / 0.0011).clamp(0.0, 1.0);
    let c = if best[0] > 0.0 { (best[3] / best[0] * 1.15).clamp(0.075, 0.16) * known } else { 0.0 };
    let accent = oklch(0.64, c, best[2].atan2(best[1]).to_degrees().rem_euclid(360.0));
    // a very dark wallpaper gets darker surfaces: black when it has no colour either, as OLED themes do
    WallColour { accent, base: (light / n < 0.3).then(|| 0.14 * (c / 0.05).min(1.0)) }
}
