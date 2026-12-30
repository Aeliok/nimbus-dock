//! Pictures: reading them, sharp icons at the exact size they're shown, the icon styles
use crate::color::*;
use crate::gfx::Pic;
use base64::Engine;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;

fn wic() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}
/// premultiplied BGRA, no larger than w × h (0: as it is); `cover`: fills them instead
unsafe fn pixels(f: &IWICImagingFactory, src: &IWICBitmapSource, w: u32, h: u32, cover: bool) -> Result<Pic> {
    let (mut iw, mut ih) = (0, 0);
    src.GetSize(&mut iw, &mut ih)?;
    let conv = f.CreateFormatConverter()?;
    conv.Initialize(src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
    let mut out: IWICBitmapSource = conv.cast()?;
    let (kx, ky) = (w as f32 / iw.max(1) as f32, h as f32 / ih.max(1) as f32);
    let k = if w == 0 && h == 0 { 1.0 } else if w == 0 { ky } else if h == 0 { kx } else if cover { kx.max(ky) } else { kx.min(ky) };
    if k < 1.0 {
        let s = f.CreateBitmapScaler()?;
        (iw, ih) = (((iw as f32 * k).round() as u32).max(1), ((ih as f32 * k).round() as u32).max(1));
        s.Initialize(&out, iw, ih, WICBitmapInterpolationModeFant)?;
        out = s.cast()?;
    }
    let mut px = vec![0u8; (iw * ih * 4) as usize];
    out.CopyPixels(std::ptr::null(), iw * 4, &mut px)?;
    Ok(Pic { w: iw, h: ih, px })
}
pub fn read(bytes: &[u8], w: u32, h: u32) -> Option<Pic> {
    unsafe {
        let f = wic().ok()?;
        let s = f.CreateStream().ok()?;
        s.InitializeFromMemory(bytes).ok()?;
        let d = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?;
        pixels(&f, &d.GetFrame(0).ok()?.cast().ok()?, w, h, false).ok()
    }
}
pub fn read_file(p: &str, w: u32, h: u32) -> Option<Pic> {
    read(&std::fs::read(p).ok()?, w, h)
}
/// a "data:image/…;base64," address
pub fn from_url(u: &str) -> Option<Pic> {
    let b = base64::engine::general_purpose::STANDARD.decode(u.split_once("base64,")?.1).ok()?;
    read(&b, 0, 0)
}
/// Windows' own thumbnail of a file (or its icon), from its cache when it has one
pub fn thumb(p: &str, w: i32, h: i32, icon: bool) -> Option<Pic> {
    unsafe {
        let it: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(crate::sys::wide(p).as_ptr()), None).ok()?;
        let hb = it.GetImage(SIZE { cx: w, cy: h }, if icon { SIIGBF_ICONONLY } else { SIIGBF_THUMBNAILONLY }).ok()?;
        let r = (|| {
            let f = wic()?;
            let b = f.CreateBitmapFromHBITMAP(hb, HPALETTE::default(), WICBitmapUsePremultipliedAlpha)?;
            pixels(&f, &b.cast()?, 0, 0, false)
        })();
        let _ = DeleteObject(hb.into());
        r.ok()
    }
}
pub fn jpeg(p: &Pic, quality: f32) -> Option<Vec<u8>> {
    unsafe {
        let f = wic().ok()?;
        let s = SHCreateMemStream(None)?;
        let e = f.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null()).ok()?;
        e.Initialize(&s, WICBitmapEncoderNoCache).ok()?;
        let (mut fr, mut opt) = (None, None);
        e.CreateNewFrame(&mut fr, &mut opt).ok()?;
        let fr = fr?;
        let _ = quality; // the encoder's own (0.9) is fine for small pictures
        fr.Initialize(opt.as_ref()).ok()?;
        fr.SetSize(p.w, p.h).ok()?;
        let mut fmt = GUID_WICPixelFormat24bppBGR;
        fr.SetPixelFormat(&mut fmt).ok()?;
        let row: Vec<u8> = p.px.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]]).collect();
        fr.WritePixels(p.h, p.w * 3, &row).ok()?;
        fr.Commit().ok()?;
        e.Commit().ok()?;
        read_all(&s)
    }
}
unsafe fn read_all(s: &IStream) -> Option<Vec<u8>> {
    let mut st = STATSTG::default();
    s.Stat(&mut st, STATFLAG_NONAME).ok()?;
    s.Seek(0, STREAM_SEEK_SET, None).ok()?;
    let mut v = vec![0u8; st.cbSize as usize];
    let mut n = 0;
    s.Read(v.as_mut_ptr().cast(), v.len() as u32, Some(&mut n)).ok().ok()?;
    v.truncate(n as usize);
    Some(v)
}
pub fn png(p: &Pic) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, p.w, p.h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    let px: Vec<u8> = p.px.chunks_exact(4).flat_map(|c| {
        let q = |v: u8| if c[3] == 0 { 0 } else { (v as u32 * 255 / c[3] as u32).min(255) as u8 };
        [q(c[2]), q(c[1]), q(c[0]), c[3]]
    }).collect();
    if let Ok(mut w) = e.write_header() {
        let _ = w.write_image_data(&px);
    }
    out
}

// ---------------------------------------------------------------- sharp icons
/// for each output pixel: first input pixel and the weights of those it takes in
fn lanczos(from: u32, to: u32) -> Vec<(usize, Vec<f32>)> {
    let k = from as f32 / to as f32;
    let f = k.max(1.0);
    let r = 3.0 * f;
    let sinc = |v: f32| if v == 0.0 { 1.0 } else { (std::f32::consts::PI * v).sin() / (std::f32::consts::PI * v) };
    (0..to)
        .map(|i| {
            let c = (i as f32 + 0.5) * k - 0.5;
            let (a, b) = ((c - r).ceil().max(0.0) as usize, ((c + r).floor() as usize).min(from as usize - 1));
            let w: Vec<f32> = (a..=b)
                .map(|j| {
                    let v = (j as f32 - c) / f;
                    sinc(v) * sinc(v / 3.0)
                })
                .collect();
            let s: f32 = w.iter().sum();
            (a, w.into_iter().map(|q| q / s).collect())
        })
        .collect()
}
/// shrunk once, with a proper filter, to fit exactly n × n real pixels
pub fn resample(p: &Pic, n: u32) -> Pic {
    let m = p.w.max(p.h).max(1) as f32;
    let (w, h) = (((n * p.w) as f32 / m).round().max(1.0) as u32, ((n * p.h) as f32 / m).round().max(1.0) as u32);
    let s = resize(p, w, h);
    let mut out = Pic { w: n, h: n, px: vec![0; (n * n * 4) as usize] };
    let (dx, dy, line) = (((n - w) / 2) as usize, ((n - h) / 2) as usize, w as usize * 4);
    for (y, r) in s.px.chunks_exact(line).enumerate() {
        let i = ((y + dy) * n as usize + dx) * 4;
        out.px[i..i + line].copy_from_slice(r);
    }
    out
}
/// any size, larger ones too, with the same filter
fn resize(p: &Pic, w: u32, h: u32) -> Pic {
    let (cx, cy) = (lanczos(p.w, w), lanczos(p.h, h));
    let mut t = vec![[0f32; 4]; (w * p.h) as usize];
    for y in 0..p.h as usize {
        for (x, (a, k)) in cx.iter().enumerate() {
            let o = &mut t[y * w as usize + x];
            for (j, q) in k.iter().enumerate() {
                let i = (y * p.w as usize + a + j) * 4;
                for c in 0..4 {
                    o[c] += q * p.px[i + c] as f32;
                }
            }
        }
    }
    let mut out = Pic { w, h, px: vec![0; (w * h * 4) as usize] };
    for (y, (a, k)) in cy.iter().enumerate() {
        for x in 0..w as usize {
            let mut v = [0f32; 4];
            for (j, q) in k.iter().enumerate() {
                let s = t[(a + j) * w as usize + x];
                for c in 0..4 {
                    v[c] += q * s[c];
                }
            }
            let al = v[3].clamp(0.0, 255.0);
            let i = (y * w as usize + x) * 4;
            for c in 0..3 {
                out.px[i + c] = v[c].clamp(0.0, al).round() as u8; // never brighter than its own opacity
            }
            out.px[i + 3] = al.round() as u8;
        }
    }
    out
}
fn crop(p: &Pic, x: u32, y: u32, w: u32, h: u32) -> Pic {
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for r in y..y + h {
        let i = ((r * p.w + x) * 4) as usize;
        px.extend_from_slice(&p.px[i..i + (w * 4) as usize]);
    }
    Pic { w, h, px }
}
/// Programs without a big image come back as a small one lost in an empty square: only the part with something in it is
/// kept. Icons are kept at 128 at most.
pub fn tidy(p: Pic) -> Pic {
    if p.w <= 128 && p.h <= 128 {
        return p;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (p.w, p.h, 0, 0);
    for y in 0..p.h {
        for x in 0..p.w {
            if p.px[((y * p.w + x) * 4 + 3) as usize] > 8 {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            }
        }
    }
    if x1 < x0 {
        return p;
    }
    let side = (x1 - x0).max(y1 - y0) + 1;
    let mut q = p;
    if (side as f32) < q.w as f32 * 0.55 && side <= q.h {
        let at = |a: u32, b: u32, n: u32| ((a + b + 1).saturating_sub(side) / 2).min(n - side);
        q = crop(&q, at(x0, x1, q.w), at(y0, y1, q.h), side, side);
    }
    if q.w > 128 { resample(&q, 128) } else { q }
}
/// soft blur with a fair approximation of a Gaussian: three passes of a moving average
pub fn blur(p: &Pic, sigma: f32, saturate: f32, brighten: f32) -> Pic {
    let (w, h) = (p.w as usize, p.h as usize);
    let mut a: Vec<[f32; 3]> = p.px.chunks_exact(4).map(|c| [c[0] as f32, c[1] as f32, c[2] as f32]).collect();
    let r = ((sigma * sigma * 4.0 + 1.0).sqrt() / 2.0).round().max(1.0) as isize;
    let k = 1.0 / (2 * r + 1) as f32;
    for _ in 0..3 {
        for (n, m, step, line) in [(h, w, 1usize, w), (w, h, w, 1)] {
            let mut row = vec![[0f32; 3]; m];
            for i in 0..n {
                let at = |j: isize| i * line + j.clamp(0, m as isize - 1) as usize * step;
                let mut s = [0f32; 3];
                for j in -r..=r {
                    let v = a[at(j)];
                    (0..3).for_each(|c| s[c] += v[c]);
                }
                for (j, o) in row.iter_mut().enumerate() {
                    *o = s.map(|v| v * k);
                    let (out, inn) = (a[at(j as isize - r)], a[at(j as isize + r + 1)]);
                    (0..3).for_each(|c| s[c] += inn[c] - out[c]);
                }
                for (j, v) in row.iter().enumerate() {
                    a[at(j as isize)] = *v;
                }
            }
        }
    }
    let px = a
        .iter()
        .flat_map(|c| {
            let l = 0.0722 * c[0] + 0.7152 * c[1] + 0.2126 * c[2];
            let q = |v: f32| ((l + (v - l) * saturate) * brighten).clamp(0.0, 255.0) as u8;
            [q(c[0]), q(c[1]), q(c[2]), 255]
        })
        .collect();
    Pic { w: p.w, h: p.h, px }
}
/// A cover as the players give it: often small, and a square one from YouTube comes between two plain bands. The bands go,
/// and a small one is made larger once, here, with a good filter and its edges brought back.
pub fn cover_art(p: Pic) -> Pic {
    let p = unband(p);
    let k = (640.0 / p.w.max(p.h).max(1) as f32).min(3.0);
    if k <= 1.05 || p.w < 8 || p.h < 8 {
        return p;
    }
    let mut big = resize(&p, (p.w as f32 * k).round() as u32, (p.h as f32 * k).round() as u32);
    let soft = blur(&big, 0.75 * k, 1.0, 1.0);
    for (v, s) in big.px.chunks_exact_mut(4).zip(soft.px.chunks_exact(4)) {
        for c in 0..3 {
            let d = (v[c] as f32 - s[c] as f32) * 0.7;
            v[c] = (v[c] as f32 + d.clamp(-22.0, 22.0)).round().clamp(0.0, v[3] as f32) as u8;
        }
    }
    big
}
/// without the plain bands on two opposite sides
fn unband(p: Pic) -> Pic {
    // how many lines from an edge are all of the colour of the first one
    let plain = |across: bool, back: bool| {
        let (n, m) = if across { (p.w, p.h) } else { (p.h, p.w) };
        let at = |i: u32, j: u32| {
            let i = if back { n - 1 - i } else { i };
            let o = (if across { j * p.w + i } else { i * p.w + j } * 4) as usize;
            [p.px[o] as i32, p.px[o + 1] as i32, p.px[o + 2] as i32]
        };
        let c = at(0, m / 2);
        let same = |i: u32| (0..m).filter(|&j| at(i, j).iter().zip(c).any(|(a, b)| (a - b).abs() > 14)).count() <= m as usize / 50;
        (0..n / 2).take_while(|&i| same(i)).count() as u32
    };
    let cut = |n: u32, a: u32, b: u32| if a.min(b) * 25 >= n && a.abs_diff(b) <= 2 + n / 60 && (n - a - b) * 5 >= n * 2 { (a + 1, n - a - b - 2) } else { (0, n) };
    if p.w < 16 || p.h < 16 {
        return p;
    }
    let (x, w) = cut(p.w, plain(true, false), plain(true, true));
    let (y, h) = cut(p.h, plain(false, false), plain(false, true));
    if (w, h) == (p.w, p.h) { p } else { crop(&p, x, y, w, h) }
}
/// the colour of a cover: the strong ones count more
pub fn main_colour(p: &Pic) -> C {
    let (mut s, mut n) = ([0f32; 3], 0f32);
    for c in p.px.chunks_exact(4) {
        let v = [c[2] as f32, c[1] as f32, c[0] as f32];
        let (hi, lo) = (v[0].max(v[1]).max(v[2]), v[0].min(v[1]).min(v[2]));
        let w = ((hi - lo) / 255.0).powi(2) * (hi / 255.0) + 0.02;
        (0..3).for_each(|i| s[i] += v[i] * w);
        n += w;
    }
    let q = |v: f32| (v / n.max(0.001)).round() as u8;
    rgba(q(s[0]), q(s[1]), q(s[2]), 1.0)
}

// ---------------------------------------------------------------- icon styles
// Themed (like Pixel's): two tones of the accent on a round/square plate. Glyph and Outline (like Niagara Launcher):
// a white symbol, or just its outline, with no plate (black on Light glass).
#[derive(Clone, PartialEq, Debug, Hash, Eq)]
pub struct Style {
    pub mode: String,
    /// the two tones of Themed: the sign, and what is under it
    pub ink: String,
    pub plate: String,
    pub light: bool,
    pub square: bool,
}
/// the icon's symbol as opacities, and the box it fills. Two kinds of icons: a plate with a sign on it (Discord, After
/// Effects), where the sign is the symbol; anything else, whose silhouette is the symbol, with its contrasting parts cut out.
struct Symbol {
    a: Vec<f32>,
    n: usize,
    b: [usize; 4],
    sign: bool,
    /// how light each point of it is, the darkest and the lightest, for the pictures of many tones
    tone: Option<(Vec<f32>, f32, f32)>,
}
fn symbol(im: &Pic) -> Option<Symbol> {
    const G: usize = 192;
    // the picture at the top left of a square of its larger side, as it always was
    let m = im.w.max(im.h);
    let mut sq = Pic { w: m, h: m, px: vec![0; (m * m * 4) as usize] };
    for y in 0..im.h as usize {
        let (i, o, l) = (y * im.w as usize * 4, y * m as usize * 4, im.w as usize * 4);
        sq.px[o..o + l].copy_from_slice(&im.px[i..i + l]);
    }
    let p = resample(&sq, G as u32);
    let al: Vec<u8> = p.px.chunks_exact(4).map(|c| c[3]).collect();
    let lum: Vec<f32> = p.px.chunks_exact(4).map(|c| if c[3] == 0 { 0.0 } else { (0.0722 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.2126 * c[2] as f32) / c[3] as f32 }).collect();
    let grow = |b: &mut [usize; 4], j: usize| {
        let (x, y) = (j % G, j / G);
        *b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    };
    // Otsu threshold on the luminance of the opaque pixels
    let mut hist = [0f32; 64];
    let (mut n, mut b) = (0f32, [G, G, 0, 0]);
    for j in 0..G * G {
        if al[j] > 128 {
            hist[((lum[j] * 64.0) as usize).min(63)] += 1.0;
            n += 1.0;
            grow(&mut b, j);
        }
    }
    if n == 0.0 {
        return None;
    }
    let sum: f32 = hist.iter().enumerate().map(|(k, h)| k as f32 * h).sum();
    let (mut best, mut th, mut wb, mut sb) = (0.0, 32.0, 0.0, 0.0);
    for (k, h) in hist.iter().enumerate() {
        wb += h;
        if wb == 0.0 || wb == n {
            continue;
        }
        sb += k as f32 * h;
        let v = wb * (n - wb) * (sb / wb - (sum - sb) / (n - wb)).powi(2);
        if v > best {
            (best, th) = (v, k as f32 + 0.5);
        }
    }
    let (mut dark, mut ds, mut ls) = (0.0, 0.0, 0.0);
    for (k, h) in hist.iter().enumerate() {
        if (k as f32) < th {
            dark += h;
            ds += k as f32 * h;
        } else {
            ls += k as f32 * h;
        }
    }
    let light = n - dark;
    let gap = if light > 0.0 && dark > 0.0 { (ls / light - ds / dark) / 64.0 } else { 0.0 };
    let minor = light.min(dark) / n;
    let (t0, minor_light) = (th / 64.0, dark >= light); // the smaller group is the detail
    let detail = |j: usize| {
        let u = ((lum[j] - t0) / 0.03 + 0.5).clamp(0.0, 1.0);
        if minor_light { u } else { 1.0 - u }
    };
    // a plate: a compact shape with a sign that stays away from its border
    let (bw, bh) = ((b[2] - b[0] + 1) as f32, (b[3] - b[1] + 1) as f32);
    let (mut inner, mut edge, mut tot) = ([G, G, 0, 0], 0.0, 0.0);
    if gap > 0.18 && minor > 0.05 && n / (bw * bh) > 0.7 {
        let (mx, my) = (bw * 0.1, bh * 0.1);
        for j in 0..G * G {
            if al[j] < 128 || detail(j) < 0.5 {
                continue;
            }
            let (x, y) = ((j % G) as f32, (j / G) as f32);
            tot += 1.0;
            grow(&mut inner, j);
            if x < b[0] as f32 + mx || x > b[2] as f32 - mx || y < b[1] as f32 + my || y > b[3] as f32 - my {
                edge += 1.0;
            }
        }
    }
    // a sign is of one tone on a plate of another: the two leave little in between
    let mean = sum / n;
    let spread: f32 = hist.iter().enumerate().map(|(k, h)| h * (k as f32 - mean).powi(2)).sum();
    let clean = if spread > 0.0 { best / n / spread } else { 0.0 };
    let sign = tot > 0.0 && edge / tot < 0.02 && clean > 0.8;
    // anything else keeps its whole shape, in more tones of the same colour
    let part = |q: f32| {
        let mut left = n * q;
        hist.iter().position(|h| { left -= h; left <= 0.0 }).unwrap_or(63) as f32 / 64.0
    };
    let (lo, hi) = (part(0.04), part(0.96));
    let mut a: Vec<f32> = (0..G * G).map(|j| al[j] as f32 * if sign { detail(j) } else { 1.0 }).collect();
    drop_specks(&mut a, G);
    let tone = (!sign && hi - lo > 0.1).then_some((lum, lo, hi));
    Some(Symbol { a, n: G, b: if sign { inner } else { b }, sign, tone })
}
/// crumbs left by gradients and thin highlights: pieces too small to be part of the symbol, and pinholes in it
fn drop_specks(a: &mut [f32], g: usize) {
    let mut seen = vec![false; g * g];
    let min = (g * g) as f32 * 0.003;
    let mut part = Vec::new();
    for s in 0..g * g {
        if seen[s] {
            continue;
        }
        let on = a[s] > 100.0;
        part.clear();
        part.push(s);
        seen[s] = true;
        let mut h = 0;
        while h < part.len() {
            let j = part[h];
            h += 1;
            let x = j % g;
            for q in [(x > 0).then(|| j - 1), (x + 1 < g).then(|| j + 1), j.checked_sub(g), (j + g < g * g).then(|| j + g)].into_iter().flatten() {
                if !seen[q] && (a[q] > 100.0) == on {
                    seen[q] = true;
                    part.push(q);
                }
            }
        }
        if (part.len() as f32) < min {
            part.iter().for_each(|&j| a[j] = if on { 0.0 } else { 255.0 });
        }
    }
}
/// distance of every inside pixel from the shape's border (exact, in two passes)
fn inside_distance(a: &[f32], n: usize) -> Vec<f32> {
    let inf = 1e9f32;
    let mut g = vec![0f32; n * n];
    for x in 0..n {
        let mut k = inf;
        for y in 0..n {
            k = if a[y * n + x] > 128.0 { k + 1.0 } else { 0.0 };
            g[y * n + x] = k.min(y as f32 + 1.0);
        }
        k = inf;
        for y in (0..n).rev() {
            k = if a[y * n + x] > 128.0 { k + 1.0 } else { 0.0 };
            g[y * n + x] = g[y * n + x].min(k).min((n - y) as f32);
        }
    }
    let mut out = vec![0f32; n * n];
    let (mut v, mut z) = (vec![0usize; n], vec![0f32; n + 1]);
    for y in 0..n {
        let f = |q: usize| g[y * n + q].powi(2);
        let sq = |q: usize| (q * q) as f32;
        let mut k = 0usize;
        (v[0], z[0], z[1]) = (0, -inf, inf);
        for q in 1..n {
            let s = loop {
                let s = (f(q) + sq(q) - f(v[k]) - sq(v[k])) / (2.0 * q as f32 - 2.0 * v[k] as f32);
                if s > z[k] || k == 0 {
                    break s;
                }
                k -= 1;
            };
            k += 1;
            (v[k], z[k], z[k + 1]) = (q, s, inf);
        }
        let mut i = 0;
        for q in 0..n {
            while z[i + 1] < q as f32 {
                i += 1;
            }
            out[y * n + q] = ((q as f32 - v[i] as f32).powi(2) + f(v[i])).sqrt();
        }
    }
    out
}
/// a 256 × 256 icon in the chosen style; none when there is nothing to draw
pub fn styled(im: &Pic, st: &Style) -> Option<Pic> {
    const N: usize = 256;
    let themed = st.mode == "themed";
    let s = symbol(im)?;
    let (bw, bh) = ((s.b[2] - s.b[0] + 1) as f32, (s.b[3] - s.b[1] + 1) as f32);
    let k = if !themed { 224.0 } else if s.sign { 158.0 } else { 168.0 } / bw.max(bh);
    // the symbol, larger, in the middle: smooth between its pixels
    let (ox, oy) = ((N as f32 - bw * k) / 2.0, (N as f32 - bh * k) / 2.0);
    // dark parts are fainter; with dark ink, the light ones. One of nearly one tone stays full
    // where a dark picture is a full disc or square (Steam), its ground is as good as the plate: what is drawn on it has to stand out
    let filled = s.a.iter().filter(|v| **v > 128.0).count() as f32 / (bw * bh) > 0.74;
    let least = if filled && !st.light { 0.08 } else { 0.32 };
    let shade = |j: usize| s.tone.as_ref().map_or(1.0, |(l, lo, hi)| {
        let far = if st.light { l[j] - lo } else { hi - l[j] } / (hi - lo).max(0.45);
        let k = (1.0 - far).clamp(0.0, 1.0);
        if !themed {
            return 0.26 + 0.74 * k * (1.6 - 0.6 * k);
        }
        // two tones and little in between: a part is light, or it is dark
        let k = ((k - 0.34) / 0.2).clamp(0.0, 1.0);
        least + (1.0 - least) * k * k * (3.0 - 2.0 * k)
    });
    let get = |x: isize, y: isize| {
        let inside = x >= s.b[0] as isize && x <= s.b[2] as isize && y >= s.b[1] as isize && y <= s.b[3] as isize;
        let j = if inside { y as usize * s.n + x as usize } else { return 0.0 };
        s.a[j] * shade(j)
    };
    let bell = |t: f32| [((1.0 - t).powi(3)) / 6.0, (3.0 * t.powi(3) - 6.0 * t * t + 4.0) / 6.0, (-3.0 * t.powi(3) + 3.0 * t * t + 3.0 * t + 1.0) / 6.0, t.powi(3) / 6.0];
    let mut a = vec![0f32; N * N];
    for y in 0..N {
        for x in 0..N {
            let (fx, fy) = ((x as f32 + 0.5 - ox) / k - 0.5 + s.b[0] as f32, (y as f32 + 0.5 - oy) / k - 0.5 + s.b[1] as f32);
            let (ix, iy) = (fx.floor(), fy.floor());
            if ix < s.b[0] as f32 - 3.0 || ix > s.b[2] as f32 + 3.0 || iy < s.b[1] as f32 - 3.0 || iy > s.b[3] as f32 + 3.0 {
                continue;
            }
            let (wx, wy) = (bell(fx - ix), bell(fy - iy));
            let mut v = 0.0;
            for (j, wy) in wy.iter().enumerate() {
                for (i, wx) in wx.iter().enumerate() {
                    v += wx * wy * get(ix as isize + i as isize - 1, iy as isize + j as isize - 1);
                }
            }
            a[y * N + x] = v;
        }
    }
    if st.mode == "outline" {
        let d = inside_distance(&a, N);
        a.iter_mut().zip(d).for_each(|(a, d)| *a *= (10.0 - d + 0.5).clamp(0.0, 1.0));
    }
    let ink = if themed { C::hex(&st.ink).unwrap_or(white(1.0)) } else if st.light { rgba(20, 20, 24, 1.0) } else { white(1.0) };
    let plate = C::hex(&st.plate).unwrap_or(black(1.0));
    let (c, r) = (N as f32 / 2.0, if st.square { 26.0 } else { N as f32 / 2.0 });
    let mut px = Vec::with_capacity(N * N * 4);
    for y in 0..N {
        for x in 0..N {
            let i = a[y * N + x] / 255.0;
            let (qx, qy) = ((x as f32 + 0.5 - c).abs() - c + r, (y as f32 + 0.5 - c).abs() - c + r);
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
            let pa = if themed { (0.5 - d).clamp(0.0, 1.0) * (1.0 - i) } else { 0.0 };
            for (f, b) in [(ink.b, plate.b), (ink.g, plate.g), (ink.r, plate.r), (1.0, 1.0)] {
                px.push(((f * i + b * pa) * 255.0).round().clamp(0.0, 255.0) as u8);
            }
        }
    }
    Some(Pic { w: N as u32, h: N as u32, px })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn disc(n: u32) -> Pic {
        let c = n as f32 / 2.0;
        let px = (0..n * n).flat_map(|i| {
            let d = ((i % n) as f32 + 0.5 - c).hypot((i / n) as f32 + 0.5 - c);
            if d < c * 0.35 { [255, 255, 255, 255] } else if d < c { [200, 40, 20, 255] } else { [0; 4] }
        }).collect();
        Pic { w: n, h: n, px }
    }
    #[test]
    fn covers_lose_their_bands_and_grow() {
        // a square with a pattern between two bands
        let px = (0..336 * 188u32).flat_map(|i| {
            let (x, y) = (i % 336, i / 336);
            if (74..262).contains(&x) { [(x * 7 % 256) as u8, (y * 5 % 256) as u8, 90, 255] } else { [70, 60, 130, 255] }
        }).collect();
        let c = cover_art(Pic { w: 336, h: 188, px });
        assert!(c.w.abs_diff(c.h) <= 12 && c.w >= 540, "{}x{}", c.w, c.h);
        // a plain one, or one plain on a side only, stays whole
        let px = (0..100 * 100u32).flat_map(|i| if i % 100 < 30 { [9, 9, 9, 255] } else { [(i % 256) as u8, (i / 7 % 256) as u8, 40, 255] }).collect();
        let c = unband(Pic { w: 100, h: 100, px });
        assert_eq!((c.w, c.h), (100, 100));
        let c = unband(Pic { w: 100, h: 100, px: vec![255; 40000] });
        assert_eq!((c.w, c.h), (100, 100));
    }
    #[test]
    fn shrinking_keeps_colour_and_edges() {
        let s = resample(&disc(256), 36);
        assert_eq!((s.w, s.h, s.px.len()), (36, 36, 36 * 36 * 4));
        assert_eq!(s.px[3], 0, "the corner stays empty");
        let m = (18 * 36 + 18) * 4;
        assert!(s.px[m] > 250 && s.px[m + 3] == 255);
        assert!(s.px.chunks_exact(4).all(|c| c[0] <= c[3] && c[1] <= c[3] && c[2] <= c[3]));
    }
    #[test]
    fn every_style_draws_something() {
        for mode in ["themed", "glyph", "outline"] {
            let st = Style { mode: mode.into(), ink: "#8fb4ea".into(), plate: "#1d3350".into(), light: false, square: false };
            let p = styled(&disc(128), &st).unwrap();
            assert!(p.px.chunks_exact(4).filter(|c| c[3] > 128).count() > 2000, "{mode}");
        }
        assert!(styled(&Pic { w: 8, h: 8, px: vec![0; 256] }, &Style { mode: "glyph".into(), ink: "".into(), plate: "".into(), light: false, square: false }).is_none());
    }
    /// a sheet to look at, with the icons of this PC: original, themed on dark and on light, glyph, outline.
    /// cargo test icon_sheet -- --ignored; NIMBUS_SHEET: where to write it
    #[test]
    #[ignore]
    fn icon_sheet() {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let mut all: Vec<String> = ["explorer.exe", r"System32\cmd.exe", r"System32\Taskmgr.exe", r"System32\quickassist.exe", r"System32\mspaint.exe", r"System32\SnippingTool.exe", "regedit.exe", r"System32\msinfo32.exe"].iter().map(|f| format!(r"C:\Windows\{f}")).collect();
        let mut dirs = vec![r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs".to_string(), std::env::var("APPDATA").unwrap() + r"\Microsoft\Windows\Start Menu\Programs"];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path().to_string_lossy().into_owned();
                if e.path().is_dir() { dirs.push(p) } else if p.ends_with(".lnk") && !p.to_lowercase().contains("uninst") { all.push(p) }
            }
        }
        let (size, cols) = (64usize, 4usize);
        let icons: Vec<Pic> = all.iter().filter_map(|f| thumb(f, 256, 256, true)).map(tidy).take(72).collect();
        let (w, h) = (cols * (size * 5 + 30), icons.len().div_ceil(cols) * (size + 6));
        let mut out = Pic { w: w as u32, h: h as u32, px: [28u8, 24, 22, 255].repeat(w * h) };
        for (i, p) in icons.iter().enumerate() {
            let st = |m: &str, light: bool| {
                let (ink, plate) = crate::theme::signs(C::hex("#ba0133").unwrap(), true, light);
                Style { mode: m.into(), ink: ink.to_hex(), plate: plate.to_hex(), light, square: false }
            };
            let v = [None, Some(st("themed", false)), Some(st("themed", true)), Some(st("glyph", false)), Some(st("outline", false))];
            for (k, s) in v.into_iter().enumerate() {
                let Some(q) = (match s { Some(s) => styled(p, &s), None => Some(resample(p, 128)) }) else { continue };
                let q = resample(&q, size as u32);
                let (x0, y0) = ((i % cols) * (size * 5 + 30) + k * (size + 2), (i / cols) * (size + 6));
                for y in 0..size {
                    for x in 0..size {
                        let (o, j) = (((y0 + y) * w + x0 + x) * 4, (y * size + x) * 4);
                        for c in 0..3 { out.px[o + c] = (q.px[j + c] as u32 + out.px[o + c] as u32 * (255 - q.px[j + 3] as u32) / 255).min(255) as u8; }
                    }
                }
            }
        }
        std::fs::write(std::env::var("NIMBUS_SHEET").unwrap(), png(&out)).unwrap();
    }
    #[test]
    fn signs_stand_out_on_their_plates() {
        let lin = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        let lum = |c: C| 0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b);
        for (h, own, light) in (0..24).flat_map(|h| [(h, true, true), (h, true, false), (h, false, true), (h, false, false)]) {
            for l in [0.5, 0.68, 0.86] {
                let (a, b) = crate::theme::signs(crate::color::oklch(l, 0.17, h as f32 * 15.0), own, light);
                let (x, y) = (lum(a).max(lum(b)), lum(a).min(lum(b)));
                assert!((x + 0.05) / (y + 0.05) > 7.0, "{h} {own} {light} {l}: {}", (x + 0.05) / (y + 0.05));
            }
        }
    }
    #[test]
    fn distance_from_the_border() {
        let n = 21;
        let a: Vec<f32> = (0..n * n).map(|i| if (5..16).contains(&(i % n)) && (5..16).contains(&(i / n)) { 255.0 } else { 0.0 }).collect();
        let d = inside_distance(&a, n);
        assert_eq!((d[10 * n + 10], d[10 * n + 5], d[0]), (6.0, 1.0, 0.0));
    }
    #[test]
    fn a_small_icon_lost_in_a_square_is_found() {
        let mut p = Pic { w: 256, h: 256, px: vec![0; 256 * 256 * 4] };
        for y in 0..48 {
            for x in 0..48 {
                p.px[((y * 256 + x) * 4 + 3) as usize] = 255;
            }
        }
        let t = tidy(p);
        assert_eq!((t.w, t.h), (48, 48));
        assert!(t.px.chunks_exact(4).all(|c| c[3] == 255));
    }
}
