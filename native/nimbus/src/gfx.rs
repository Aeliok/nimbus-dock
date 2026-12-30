//! Drawing: Direct2D on a transparent window surface, text with DirectWrite, sharp icons and pictures
use crate::color::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> R {
    R { x, y, w, h }
}
impl R {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn has(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub fn grow(&self, d: f32) -> R {
        rect(self.x - d, self.y - d, (self.w + 2.0 * d).max(0.0), (self.h + 2.0 * d).max(0.0))
    }
    pub fn and(&self, o: &R) -> R {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        rect(x, y, (self.right().min(o.right()) - x).max(0.0), (self.bottom().min(o.bottom()) - y).max(0.0))
    }
    pub fn mid(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.right(), bottom: self.bottom() }
    }
}

/// a picture in memory: premultiplied BGRA
#[derive(Clone)]
pub struct Pic {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}
pub type Img = Rc<Pic>;

#[derive(Clone, PartialEq, Eq, Hash)]
struct TextKey {
    s: String,
    size: u32,
    weight: u16,
    width: u32,
    lines: u8,
    align: u8,
    lh: u32,
    font: u8,
}
#[derive(Clone, Copy, PartialEq)]
pub struct Font {
    pub size: f32,
    pub weight: u16,
    /// line height, as a multiple of the size
    pub lh: f32,
    /// 0 = one line cut with an ellipsis; n = wraps, at most n lines
    pub lines: u8,
    /// 0 left, 1 centre, 2 right
    pub align: u8,
    /// 0 text, 1 emoji, 2 display
    pub face: u8,
    pub spacing: f32,
}
impl Default for Font {
    fn default() -> Self {
        Font { size: 12.0, weight: 400, lh: 1.35, lines: 0, align: 0, face: 0, spacing: 0.0 }
    }
}
struct Text {
    lay: IDWriteTextLayout,
    w: f32,
    h: f32,
    used: u64,
}

enum Shape {
    Geo { g: ID2D1Geometry, fill: bool, op: f32 },
}

struct Gpu {
    d3d: ID3D11Device,
    dxgi: IDXGIDevice,
    dc: ID2D1DeviceContext,
    dcomp: IDCompositionDevice,
    brush: ID2D1SolidColorBrush,
    pics: HashMap<usize, (std::rc::Weak<Pic>, ID2D1Bitmap1)>,
    shadows: HashMap<(u32, u32, u32, u32), ID2D1Bitmap1>,
    /// into HDR light, for that brightness of white
    lights: HashMap<u32, ID2D1Effect>,
}

pub struct Gfx {
    d2d: ID2D1Factory1,
    dw: IDWriteFactory,
    round: ID2D1StrokeStyle1,
    gpu: RefCell<Option<Gpu>>,
    texts: RefCell<HashMap<TextKey, Text>>,
    icons: RefCell<HashMap<(&'static str, u8), Rc<Vec<Shape>>>>,
    fonts: [HSTRING; 3],
    frame: std::cell::Cell<u64>,
}

/// what a window draws on
pub struct Surface {
    chain: IDXGISwapChain2,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
    bmp: Option<ID2D1Bitmap1>,
    /// HDR: the frame as it is drawn, before it becomes light
    plain: Option<ID2D1Bitmap1>,
    hdr: bool,
    pub w: u32,
    pub h: u32,
    pub wait: HANDLE,
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.wait);
        }
    }
}

fn col(c: C) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a }
}
const FMT: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
/// linear, and free to go beyond white
const LIGHT: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_R16G16B16A16_FLOAT, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
fn props(options: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 { pixelFormat: FMT, dpiX: 96.0, dpiY: 96.0, bitmapOptions: options, ..Default::default() }
}

impl Gfx {
    pub fn new() -> Result<Gfx> {
        unsafe {
            let d2d: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let round = d2d.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES1 {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    ..Default::default()
                },
                None,
            )?;
            // Windows 11's own typeface, or the one of older versions
            let mut fonts: Option<IDWriteFontCollection> = None;
            dw.GetSystemFontCollection(&mut fonts, false)?;
            let has = |n: &str| {
                let (mut i, mut ok) = (0, FALSE);
                fonts.as_ref().is_some_and(|f| f.FindFamilyName(&HSTRING::from(n), &mut i, &mut ok).is_ok() && ok.as_bool())
            };
            let pick = |n: &str| HSTRING::from(if has(n) { n } else { "Segoe UI" });
            Ok(Gfx {
                fonts: [pick("Segoe UI Variable Text"), pick("Segoe UI Emoji"), pick("Segoe UI Variable Display")],
                d2d,
                dw,
                round,
                gpu: RefCell::new(None),
                texts: Default::default(),
                icons: Default::default(),
                frame: Default::default(),
            })
        }
    }
    fn with<T>(&self, f: impl FnOnce(&mut Gpu) -> Result<T>) -> Result<T> {
        let mut g = self.gpu.borrow_mut();
        if g.is_none() {
            *g = Some(unsafe { self.make_gpu()? });
        }
        f(g.as_mut().unwrap())
    }
    unsafe fn make_gpu(&self) -> Result<Gpu> {
        let mut d3d = None;
        for kind in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
            if D3D11CreateDevice(None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None).is_ok() {
                break;
            }
        }
        let d3d = d3d.ok_or(Error::from(E_FAIL))?;
        let dxgi: IDXGIDevice = d3d.cast()?;
        let dc = self.d2d.CreateDevice(&dxgi)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
        dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let dcomp: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
        let brush = dc.CreateSolidColorBrush(&col(white(1.0)), None)?;
        Ok(Gpu { d3d, dxgi, dc, dcomp, brush, pics: HashMap::new(), shadows: HashMap::new(), lights: HashMap::new() })
    }
    /// the graphics card was reset or its driver updated: everything on it is made again
    pub fn lost(&self) {
        *self.gpu.borrow_mut() = None;
    }
    pub fn surface(&self, hwnd: HWND, w: u32, h: u32) -> Result<Surface> {
        self.with(|g| unsafe {
            let fac: IDXGIFactory2 = g.dxgi.GetAdapter()?.GetParent()?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w.max(1),
                Height: h.max(1),
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                Flags: DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32,
                ..Default::default()
            };
            let chain: IDXGISwapChain2 = fac.CreateSwapChainForComposition(&g.d3d, &desc, None)?.cast()?;
            chain.SetMaximumFrameLatency(1)?;
            let target = g.dcomp.CreateTargetForHwnd(hwnd, true)?;
            let visual = g.dcomp.CreateVisual()?;
            visual.SetContent(&chain)?;
            target.SetRoot(&visual)?;
            g.dcomp.Commit()?;
            Ok(Surface { wait: chain.GetFrameLatencyWaitableObject(), chain, _target: target, _visual: visual, bmp: None, plain: None, hdr: false, w: w.max(1), h: h.max(1) })
        })
    }
    pub fn resize(&self, s: &mut Surface, w: u32, h: u32) -> Result<()> {
        self.reshape(s, w, h, s.hdr)
    }
    fn reshape(&self, s: &mut Surface, w: u32, h: u32, hdr: bool) -> Result<()> {
        let (w, h) = (w.max(1), h.max(1));
        if (w, h, hdr) == (s.w, s.h, s.hdr) {
            return Ok(());
        }
        (s.bmp, s.plain) = (None, None);
        self.with(|g| unsafe {
            g.dc.SetTarget(None);
            s.chain.ResizeBuffers(0, w, h, if hdr { LIGHT.format } else { FMT.format }, DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT)?;
            s.chain.cast::<IDXGISwapChain3>()?.SetColorSpace1(if hdr { DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709 } else { DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709 })
        })?;
        (s.w, s.h, s.hdr) = (w, h, hdr);
        Ok(())
    }
    /// one frame: `f` draws in units of `zoom` real pixels; `hdr`: how bright white is on an HDR screen
    pub fn draw(&self, s: &mut Surface, zoom: f32, hdr: Option<f32>, f: impl FnOnce(&Painter)) -> Result<()> {
        if self.reshape(s, s.w, s.h, hdr.is_some()).is_err() {
            return Err(E_FAIL.into()); // everything is made again
        }
        let dc = self.with(|g| unsafe {
            if s.bmp.is_none() {
                let buf: IDXGISurface = s.chain.GetBuffer(0)?;
                let p = D2D1_BITMAP_PROPERTIES1 { pixelFormat: if s.hdr { LIGHT } else { FMT }, ..props(D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW) };
                s.bmp = Some(g.dc.CreateBitmapFromDxgiSurface(&buf, Some(&p))?);
                if s.hdr {
                    s.plain = Some(g.dc.CreateBitmap(D2D_SIZE_U { width: s.w, height: s.h }, None, 0, &props(D2D1_BITMAP_OPTIONS_TARGET))?);
                }
            }
            g.dc.SetTarget(s.plain.as_ref().or(s.bmp.as_ref()).unwrap());
            Ok(g.dc.clone())
        })?;
        self.paint(&dc, zoom, f)?;
        if let (Some(w), Some(plain), Some(to)) = (hdr, &s.plain, &s.bmp) {
            self.lighten(plain, to, w)?;
        }
        unsafe { s.chain.Present(1, DXGI_PRESENT(0)).ok() }
    }
    /// an ordinary frame becomes HDR light (hdr.rs)
    fn lighten(&self, from: &ID2D1Bitmap1, to: &ID2D1Bitmap1, white: f32) -> Result<()> {
        self.with(|g| unsafe {
            let k = white.to_bits();
            if !g.lights.contains_key(&k) {
                let (n, t) = (crate::hdr::N as u32, crate::hdr::table(white));
                let raw = std::slice::from_raw_parts(t.as_ptr().cast::<u8>(), t.len() * 4);
                let lut = g.dc.cast::<ID2D1DeviceContext2>()?.CreateLookupTable3D(D2D1_BUFFER_PRECISION_32BPC_FLOAT, &[n; 3], raw, &[n * 16, n * n * 16])?;
                let e = g.dc.CreateEffect(&CLSID_D2D1LookupTable3D)?;
                let p = lut.as_raw() as usize;
                e.SetValue(D2D1_LOOKUPTABLE3D_PROP_LUT.0 as u32, D2D1_PROPERTY_TYPE_IUNKNOWN, &p.to_ne_bytes())?;
                e.SetValue(D2D1_LOOKUPTABLE3D_PROP_ALPHA_MODE.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &(D2D1_ALPHA_MODE_PREMULTIPLIED.0 as u32).to_ne_bytes())?;
                g.lights.clear();
                g.lights.insert(k, e);
            }
            let e = &g.lights[&k];
            e.SetInput(0, from, true);
            g.dc.SetTarget(to);
            g.dc.BeginDraw();
            g.dc.SetTransform(&Matrix3x2::identity());
            g.dc.DrawImage(&e.GetOutput()?, None, None, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_COMPOSITE_MODE_SOURCE_COPY);
            let r = g.dc.EndDraw(None, None);
            e.SetInput(0, None, true);
            r
        })
    }
    fn paint(&self, dc: &ID2D1DeviceContext, zoom: f32, f: impl FnOnce(&Painter)) -> Result<()> {
        unsafe {
            dc.BeginDraw();
            dc.Clear(Some(&D2D1_COLOR_F::default()));
            let p = Painter { g: self, dc: dc.clone(), z: zoom, m: RefCell::new(vec![Matrix3x2::scale(zoom, zoom)]), op: RefCell::new(vec![1.0]) };
            dc.SetTransform(&p.m.borrow()[0]);
            f(&p);
            dc.EndDraw(None, None)?;
        }
        self.sweep();
        Ok(())
    }
    /// the same drawing, as a picture in memory (used by the checks)
    pub fn snapshot(&self, w: u32, h: u32, zoom: f32, f: impl FnOnce(&Painter)) -> Result<Pic> {
        let (dc, bmp, read) = self.with(|g| unsafe {
            let size = D2D_SIZE_U { width: w, height: h };
            let bmp = g.dc.CreateBitmap(size, None, 0, &props(D2D1_BITMAP_OPTIONS_TARGET))?;
            let read = g.dc.CreateBitmap(size, None, 0, &props(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW))?;
            g.dc.SetTarget(&bmp);
            Ok((g.dc.clone(), bmp, read))
        })?;
        self.paint(&dc, zoom, f)?;
        unsafe {
            read.CopyFromBitmap(None, &bmp, None)?;
            let m = read.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut px = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h {
                px.extend_from_slice(std::slice::from_raw_parts(m.bits.add((y * m.pitch) as usize), (w * 4) as usize));
            }
            read.Unmap()?;
            Ok(Pic { w, h, px })
        }
    }
    /// the panel has been closed for a while: memory goes back to Windows
    pub fn rest(&self) {
        self.texts.borrow_mut().clear();
        if let Some(g) = self.gpu.borrow_mut().as_mut() {
            g.pics.retain(|_, (w, _)| w.strong_count() > 0);
            g.shadows.clear();
            unsafe {
                if let Ok(d) = g.dc.GetDevice() {
                    d.ClearResources(0);
                }
                if let Ok(d) = g.dxgi.cast::<IDXGIDevice3>() {
                    d.Trim();
                }
            }
        }
    }
    /// forget what hasn't been drawn for a while
    fn sweep(&self) {
        let n = self.frame.get() + 1;
        self.frame.set(n);
        if n % 600 == 0 {
            self.texts.borrow_mut().retain(|_, t| t.used + 1200 > n);
            if let Some(g) = self.gpu.borrow_mut().as_mut() {
                g.pics.retain(|_, (w, _)| w.strong_count() > 0);
                if g.shadows.len() > 250 {
                    g.shadows.clear();
                }
            }
        }
    }

    // ------------------------------------------------------------ text
    fn text<T>(&self, s: &str, f: Font, width: f32, use_it: impl FnOnce(&Text) -> T) -> Option<T> {
        let k = TextKey {
            s: s.to_string(),
            size: (f.size * 64.0) as u32,
            weight: f.weight,
            width: if width >= 1e5 { u32::MAX } else { (width * 8.0).round() as u32 },
            lines: f.lines,
            align: f.align,
            lh: ((f.lh * 256.0) as u32) << 8 | (f.spacing * 20.0) as i32 as u8 as u32,
            font: f.face,
        };
        let mut all = self.texts.borrow_mut();
        if !all.contains_key(&k) {
            let t = unsafe { self.make_text(s, f, width) }.ok()?;
            all.insert(k.clone(), t);
        }
        let t = all.get_mut(&k)?;
        t.used = self.frame.get();
        Some(use_it(t))
    }
    unsafe fn make_text(&self, s: &str, f: Font, width: f32) -> Result<Text> {
        let fmt = self.dw.CreateTextFormat(&self.fonts[f.face as usize], None, DWRITE_FONT_WEIGHT(f.weight as i32), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, f.size, w!("en-us"))?;
        let lh = f.size * f.lh;
        // the height CSS gives a line, with the letters in the middle of it
        fmt.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, lh, (lh - f.size * 1.33) / 2.0 + f.size * 1.079)?;
        fmt.SetTextAlignment([DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_TRAILING][f.align.min(2) as usize])?;
        let one = f.lines == 0;
        fmt.SetWordWrapping(if one { DWRITE_WORD_WRAPPING_NO_WRAP } else { DWRITE_WORD_WRAPPING_EMERGENCY_BREAK })?;
        let u: Vec<u16> = s.encode_utf16().collect();
        let all = DWRITE_TEXT_RANGE { startPosition: 0, length: u.len() as u32 };
        let free = width >= 1e5;
        // a hair more than asked: a text given exactly its own width must not be cut by rounding
        let room = width.max(0.0) + 0.25 + f.spacing.abs();
        let lay = self.dw.CreateTextLayout(&u, &fmt, if free { 1e5 } else { room }, if one { lh } else { lh * f.lines as f32 + 0.5 })?;
        let sign = self.dw.CreateEllipsisTrimmingSign(&fmt)?;
        lay.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &sign)?;
        // figures all as wide as each other: the clock and the numbers don't dance
        if s.bytes().any(|b| b.is_ascii_digit()) {
            let ty = self.dw.CreateTypography()?;
            ty.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })?;
            ty.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_KERNING, parameter: 1 })?;
            lay.SetTypography(&ty, all)?;
        }
        if f.spacing != 0.0 {
            if let Ok(l1) = lay.cast::<IDWriteTextLayout1>() {
                l1.SetCharacterSpacing(0.0, f.spacing, 0.0, all)?;
            }
        }
        let mut m = DWRITE_TEXT_METRICS::default();
        lay.GetMetrics(&mut m)?;
        let lines = if one { 1 } else { m.lineCount.clamp(1, f.lines as u32) };
        if free {
            // aligned to something: give it exactly its own width
            lay.SetMaxWidth(m.widthIncludingTrailingWhitespace + 0.01)?;
        }
        Ok(Text { lay, w: m.widthIncludingTrailingWhitespace.min(if free { f32::MAX } else { width }), h: lh * lines as f32, used: 0 })
    }
    pub fn measure(&self, s: &str, f: Font, width: f32) -> (f32, f32) {
        self.text(s, f, width, |t| (t.w, t.h)).unwrap_or((0.0, f.size * f.lh))
    }
    /// horizontal position of a character, and the character under a position (for text being typed)
    pub fn caret_x(&self, s: &str, f: Font, at: usize) -> f32 {
        self.text(s, f, 1e6, |t| unsafe {
            let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
            let _ = t.lay.HitTestTextPosition(at as u32, false, &mut x, &mut y, &mut m);
            x
        })
        .unwrap_or(0.0)
    }
    pub fn caret_at(&self, s: &str, f: Font, x: f32) -> usize {
        self.text(s, f, 1e6, |t| unsafe {
            let (mut after, mut inside, mut m) = (FALSE, FALSE, DWRITE_HIT_TEST_METRICS::default());
            let _ = t.lay.HitTestPoint(x, 2.0, &mut after, &mut inside, &mut m);
            m.textPosition as usize + if after.as_bool() { m.length as usize } else { 0 }
        })
        .unwrap_or(0)
    }

    // ------------------------------------------------------------ icons
    /// `line`: how thick its lines are to be, on the grid of 24
    fn icon(&self, name: &str, line: f32) -> Option<Rc<Vec<Shape>>> {
        let of = |l: &'static [(&'static str, &'static str)]| l.iter().find(|(n, _)| *n == name);
        let ((key, svg), solid) = of(crate::icons_circum::CIRCUM).map(|i| (i, true)).or_else(|| of(crate::icons_data::ICONS).map(|i| (i, false)))?;
        // the filled ones are one unit thick by themselves
        let more = if solid { ((line - 1.0).clamp(0.0, 0.6) * 20.0).round() as u8 } else { 0 };
        if let Some(i) = self.icons.borrow().get(&(*key, more)) {
            return Some(i.clone());
        }
        let one = |mut e: crate::svg::Elem| unsafe {
            e.fill |= solid;
            let Shape::Geo { g, fill, op } = self.shape(&e, solid).ok()?;
            let g = if more > 0 { self.thicker(&g, more as f32 / 20.0).unwrap_or(g) } else { g };
            Some(Shape::Geo { g, fill, op })
        };
        let v = Rc::new(crate::svg::parse(svg).into_iter().filter_map(one).collect::<Vec<_>>());
        self.icons.borrow_mut().insert((*key, more), v.clone());
        Some(v)
    }
    /// the shape and a line around it, as one: drawn see-through, nothing shows twice
    unsafe fn thicker(&self, g: &ID2D1Geometry, by: f32) -> Result<ID2D1Geometry> {
        let (edge, all) = (self.d2d.CreatePathGeometry()?, self.d2d.CreatePathGeometry()?);
        let k = edge.Open()?;
        g.Widen(by, &self.round, None, 0.01, &k)?;
        k.Close()?;
        let k = all.Open()?;
        g.CombineWithGeometry(&edge, D2D1_COMBINE_MODE_UNION, None, 0.01, &k)?;
        k.Close()?;
        all.cast()
    }
    unsafe fn shape(&self, e: &crate::svg::Elem, solid: bool) -> Result<Shape> {
        use crate::svg::{Kind, Seg};
        let g: ID2D1Geometry = match &e.kind {
            Kind::Rect { x, y, w, h, r } => {
                self.d2d.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: rect(*x, *y, *w, *h).d2d(), radiusX: *r, radiusY: *r })?.cast()?
            }
            Kind::Circle { x, y, r } => self.d2d.CreateEllipseGeometry(&D2D1_ELLIPSE { point: Vector2::new(*x, *y), radiusX: *r, radiusY: *r })?.cast()?,
            Kind::Path(segs) => {
                let p = self.d2d.CreatePathGeometry()?;
                let k = p.Open()?;
                if solid {
                    k.SetFillMode(D2D1_FILL_MODE_WINDING);
                }
                let v = |a: &(f32, f32)| Vector2::new(a.0 + e.shift.0, a.1 + e.shift.1);
                let mut open = false;
                for s in segs {
                    match s {
                        Seg::Move(a) => {
                            if open {
                                k.EndFigure(D2D1_FIGURE_END_OPEN);
                            }
                            k.BeginFigure(v(a), D2D1_FIGURE_BEGIN_FILLED);
                            open = true;
                        }
                        Seg::Line(a) => k.AddLine(v(a)),
                        Seg::Cubic(a, b, c) => k.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v(a), point2: v(b), point3: v(c) }),
                        Seg::Arc { rx, ry, rot, large, sweep, to } => k.AddArc(&D2D1_ARC_SEGMENT {
                            point: v(to),
                            size: D2D_SIZE_F { width: *rx, height: *ry },
                            rotationAngle: *rot,
                            sweepDirection: if *sweep { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
                            arcSize: if *large { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                        }),
                        Seg::Close => {
                            k.EndFigure(D2D1_FIGURE_END_CLOSED);
                            open = false;
                        }
                    }
                }
                if open {
                    k.EndFigure(D2D1_FIGURE_END_OPEN);
                }
                k.Close()?;
                p.cast()?
            }
        };
        Ok(Shape::Geo { g, fill: e.fill, op: e.opacity })
    }

    // ------------------------------------------------------------ pictures
    fn bitmap(&self, p: &Img) -> Option<ID2D1Bitmap1> {
        self.with(|g| {
            let k = Rc::as_ptr(p) as usize;
            if let Some((w, b)) = g.pics.get(&k) {
                if w.upgrade().is_some_and(|x| Rc::ptr_eq(&x, p)) {
                    return Ok(b.clone());
                }
            }
            let b = unsafe { g.dc.CreateBitmap(D2D_SIZE_U { width: p.w, height: p.h }, Some(p.px.as_ptr().cast()), p.w * 4, &props(D2D1_BITMAP_OPTIONS_NONE))? };
            g.pics.insert(k, (Rc::downgrade(p), b.clone()));
            Ok(b)
        })
        .ok()
    }
    /// how a blurred rounded shape fades out around its edge: worked out once for each size, corner and softness (in real
    /// pixels). Large shapes share one, whose middle is stretched.
    fn shadow_bmp(&self, w: u32, h: u32, r: u32, sigma10: u32) -> Option<ID2D1Bitmap1> {
        self.with(|g| {
            if let Some(b) = g.shadows.get(&(w, h, r, sigma10)) {
                return Ok(b.clone());
            }
            let s = sigma10 as f32 / 10.0;
            let m = (s * 3.0).ceil() as i32;
            let (nw, nh) = (w as usize + 2 * m as usize, h as usize + 2 * m as usize);
            let (hw, hh, rr) = (nw as f32 / 2.0, nh as f32 / 2.0, r as f32);
            let shape = |x: usize, y: usize| {
                let (qx, qy) = ((x as f32 + 0.5 - hw).abs() - w as f32 / 2.0 + rr, (y as f32 + 0.5 - hh).abs() - h as f32 / 2.0 + rr);
                let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rr;
                (0.5 - d).clamp(0.0, 1.0)
            };
            let k: Vec<f32> = (-m..=m).map(|i| (-(i * i) as f32 / (2.0 * s * s)).exp()).collect();
            let sum: f32 = k.iter().sum();
            // it is the same in its four quarters: one is enough
            let (cw, ch) = (nw.div_ceil(2), nh.div_ceil(2));
            let mut across = vec![0f32; cw * ch];
            for y in 0..ch {
                let line: Vec<f32> = (0..nw).map(|x| shape(x, y)).collect();
                for x in 0..cw {
                    let (from, to) = (x as i32 - m, (x as i32 + m).min(nw as i32 - 1));
                    across[y * cw + x] = (from.max(0)..=to).map(|p| line[p as usize] * k[(p - from) as usize]).sum::<f32>() / sum;
                }
            }
            let mut px = vec![0u8; nw * nh * 4];
            for y in 0..ch {
                let (from, to) = (y as i32 - m, (y as i32 + m).min(nh as i32 - 1));
                for x in 0..cw {
                    let v = (from.max(0)..=to).map(|p| across[(p as usize).min(nh - 1 - p as usize) * cw + x] * k[(p - from) as usize]).sum::<f32>() / sum;
                    let v = (v * 255.0).round() as u8;
                    for (x, y) in [(x, y), (nw - 1 - x, y), (x, nh - 1 - y), (nw - 1 - x, nh - 1 - y)] {
                        px[(y * nw + x) * 4 + 3] = v;
                    }
                }
            }
            let bmp = unsafe { g.dc.CreateBitmap(D2D_SIZE_U { width: nw as u32, height: nh as u32 }, Some(px.as_ptr().cast()), nw as u32 * 4, &props(D2D1_BITMAP_OPTIONS_NONE))? };
            g.shadows.insert((w, h, r, sigma10), bmp.clone());
            Ok(bmp)
        })
        .ok()
    }
}

/// draws one frame, in layout units
pub struct Painter<'a> {
    pub g: &'a Gfx,
    dc: ID2D1DeviceContext,
    pub z: f32,
    m: RefCell<Vec<Matrix3x2>>,
    op: RefCell<Vec<f32>>,
}
impl Painter<'_> {
    fn brush(&self, c: C) -> Option<ID2D1SolidColorBrush> {
        let b = self.g.gpu.borrow().as_ref()?.brush.clone();
        unsafe {
            b.SetColor(&col(c));
            b.SetOpacity(*self.op.borrow().last().unwrap());
        }
        Some(b)
    }
    fn opacity(&self) -> f32 {
        *self.op.borrow().last().unwrap()
    }
    /// edges on whole real pixels
    pub fn snap(&self, r: R) -> R {
        let q = |v: f32| (v * self.z).round() / self.z;
        let (x, y) = (q(r.x), q(r.y));
        rect(x, y, q(r.right()) - x, q(r.bottom()) - y)
    }
    pub fn px(&self) -> f32 {
        1.0 / self.z
    }
    pub fn faded(&self, k: f32, f: impl FnOnce()) {
        let v = self.opacity() * k;
        self.op.borrow_mut().push(v);
        f();
        self.op.borrow_mut().pop();
    }
    fn with_matrix(&self, m: Matrix3x2, f: impl FnOnce()) {
        let v = m * *self.m.borrow().last().unwrap();
        self.m.borrow_mut().push(v);
        unsafe { self.dc.SetTransform(&v) };
        f();
        self.m.borrow_mut().pop();
        unsafe { self.dc.SetTransform(self.m.borrow().last().unwrap()) };
    }
    /// moved by (dx, dy) and scaled around (cx, cy)
    pub fn moved(&self, dx: f32, dy: f32, sx: f32, sy: f32, cx: f32, cy: f32, f: impl FnOnce()) {
        if dx == 0.0 && dy == 0.0 && sx == 1.0 && sy == 1.0 {
            return f();
        }
        self.with_matrix(Matrix3x2 { M11: sx, M12: 0.0, M21: 0.0, M22: sy, M31: cx - cx * sx + dx, M32: cy - cy * sy + dy }, f);
    }
    pub fn turned(&self, deg: f32, cx: f32, cy: f32, f: impl FnOnce()) {
        let (s, c) = deg.to_radians().sin_cos();
        self.with_matrix(Matrix3x2 { M11: c, M12: s, M21: -s, M22: c, M31: cx - cx * c + cy * s, M32: cy - cx * s - cy * c }, f);
    }
    pub fn clip(&self, r: R, f: impl FnOnce()) {
        unsafe {
            self.dc.PushAxisAlignedClip(&self.snap(r).d2d(), D2D1_ANTIALIAS_MODE_ALIASED);
            f();
            self.dc.PopAxisAlignedClip();
        }
    }
    /// clipped to a rounded shape; `radii`: top corners, bottom corners
    pub fn clip_round(&self, r: R, radii: (f32, f32), f: impl FnOnce()) {
        if radii.0 <= 0.0 && radii.1 <= 0.0 {
            return self.clip(r, f);
        }
        unsafe {
            let Some(g) = self.outline(r, radii) else { return f() };
            let id = Matrix3x2::identity();
            let p = D2D1_LAYER_PARAMETERS1 {
                contentBounds: r.d2d(),
                geometricMask: std::mem::ManuallyDrop::new(Some(g)),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: id,
                opacity: 1.0,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            self.dc.PushLayer(&p, None);
            f();
            self.dc.PopLayer();
            drop(std::mem::ManuallyDrop::into_inner(p.geometricMask));
        }
    }
    /// clipped to a shape with these corners
    pub fn clip_shape(&self, pts: &[(f32, f32)], f: impl FnOnce()) {
        let v: Vec<Vector2> = pts.iter().map(|p| Vector2::new(p.0, p.1)).collect();
        let Some((first, rest)) = v.split_first() else { return };
        let g = (|| unsafe {
            let g = self.g.d2d.CreatePathGeometry().ok()?;
            let o = g.Open().ok()?;
            o.BeginFigure(*first, D2D1_FIGURE_BEGIN_FILLED);
            o.AddLines(rest);
            o.EndFigure(D2D1_FIGURE_END_CLOSED);
            o.Close().ok()?;
            g.cast::<ID2D1Geometry>().ok()
        })();
        let Some(g) = g else { return };
        let far = |k: fn(f32, f32) -> f32, i: usize| pts.iter().map(|p| if i == 0 { p.0 } else { p.1 }).reduce(k).unwrap_or(0.0);
        let p = D2D1_LAYER_PARAMETERS1 {
            contentBounds: D2D_RECT_F { left: far(f32::min, 0), top: far(f32::min, 1), right: far(f32::max, 0), bottom: far(f32::max, 1) },
            geometricMask: std::mem::ManuallyDrop::new(Some(g)),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.0,
            opacityBrush: std::mem::ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        unsafe {
            self.dc.PushLayer(&p, None);
            f();
            self.dc.PopLayer();
        }
        drop(std::mem::ManuallyDrop::into_inner(p.geometricMask));
    }
    /// only outside a rounded shape
    pub fn outside(&self, r: R, radii: (f32, f32), f: impl FnOnce()) {
        unsafe {
            let all = r.grow(4000.0);
            let g = (|| {
                let a: ID2D1Geometry = self.g.d2d.CreateRectangleGeometry(&all.d2d()).ok()?.cast().ok()?;
                let v = [Some(a), self.outline(self.snap(r), radii)];
                self.g.d2d.CreateGeometryGroup(D2D1_FILL_MODE_ALTERNATE, &v).ok()?.cast::<ID2D1Geometry>().ok()
            })();
            let p = D2D1_LAYER_PARAMETERS1 {
                contentBounds: all.d2d(),
                geometricMask: std::mem::ManuallyDrop::new(g),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            self.dc.PushLayer(&p, None);
            f();
            self.dc.PopLayer();
            drop(std::mem::ManuallyDrop::into_inner(p.geometricMask));
        }
    }
    /// fades towards the sides of a row that scrolls
    pub fn clip_fade(&self, r: R, left: f32, right: f32, f: impl FnOnce()) {
        if left <= 0.0 && right <= 0.0 {
            return self.clip(r, f);
        }
        unsafe {
            let a = |v: f32| D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: v };
            let st = [
                D2D1_GRADIENT_STOP { position: 0.0, color: a(if left > 0.0 { 0.0 } else { 1.0 }) },
                D2D1_GRADIENT_STOP { position: (left / r.w).max(0.0001), color: a(1.0) },
                D2D1_GRADIENT_STOP { position: (1.0 - right / r.w).min(0.9999), color: a(1.0) },
                D2D1_GRADIENT_STOP { position: 1.0, color: a(if right > 0.0 { 0.0 } else { 1.0 }) },
            ];
            let Some(b) = self.linear(&st, (r.x, r.y), (r.right(), r.y)) else { return f() };
            self.masked(r, b, f);
        }
    }
    /// seen as much as `pts` say (where, how much), softly from one to the next; along x when `across`, else along y
    pub fn mask(&self, r: R, across: bool, pts: &[(f32, f32)], f: impl FnOnce()) {
        let (Some(a), Some(z)) = (pts.first(), pts.last()) else { return f() };
        let long = (z.0 - a.0).max(0.01);
        let stop = |x: f32, v: f32| D2D1_GRADIENT_STOP { position: ((x - a.0) / long).clamp(0.0, 1.0), color: D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: v } };
        let mut st = vec![stop(a.0, a.1)];
        for w in pts.windows(2) {
            // slow at both ends, so that neither can be told
            let steps = if w[0].1 == w[1].1 { 1 } else { 6 };
            st.extend((1..=steps).map(|n| n as f32 / steps as f32).map(|k| stop(w[0].0 + (w[1].0 - w[0].0) * k, w[0].1 + (w[1].1 - w[0].1) * k * k * (3.0 - 2.0 * k))));
        }
        let (from, to) = if across { ((a.0, r.y), (z.0, r.y)) } else { ((r.x, a.0), (r.x, z.0)) };
        match unsafe { self.linear(&st, from, to) } {
            Some(b) => self.masked(r, b, f),
            None => f(),
        }
    }
    fn masked(&self, r: R, b: ID2D1LinearGradientBrush, f: impl FnOnce()) {
        unsafe {
            let p = D2D1_LAYER_PARAMETERS1 {
                contentBounds: r.d2d(),
                geometricMask: std::mem::ManuallyDrop::new(None),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_ALIASED,
                maskTransform: Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: std::mem::ManuallyDrop::new(b.cast().ok()),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            self.dc.PushLayer(&p, None);
            f();
            self.dc.PopLayer();
            drop(std::mem::ManuallyDrop::into_inner(p.opacityBrush));
        }
    }
    unsafe fn linear(&self, st: &[D2D1_GRADIENT_STOP], a: (f32, f32), b: (f32, f32)) -> Option<ID2D1LinearGradientBrush> {
        let rt: &ID2D1RenderTarget = &self.dc;
        let c = rt.CreateGradientStopCollection(st, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
        let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2::new(a.0, a.1), endPoint: Vector2::new(b.0, b.1) };
        let g = rt.CreateLinearGradientBrush(&p, None, &c).ok()?;
        g.SetOpacity(self.opacity());
        Some(g)
    }
    /// a shape with different corners above and below
    unsafe fn outline(&self, r: R, (t, b): (f32, f32)) -> Option<ID2D1Geometry> {
        let lim = r.w.min(r.h) / 2.0;
        let (t, b) = (t.min(lim).max(0.0), b.min(lim).max(0.0));
        if t == b {
            return self.g.d2d.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: t, radiusY: t }).ok()?.cast().ok();
        }
        let p = self.g.d2d.CreatePathGeometry().ok()?;
        let k = p.Open().ok()?;
        let arc = |x: f32, y: f32, r: f32| D2D1_ARC_SEGMENT {
            point: Vector2::new(x, y),
            size: D2D_SIZE_F { width: r, height: r },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        };
        k.BeginFigure(Vector2::new(r.x, r.y + t), D2D1_FIGURE_BEGIN_FILLED);
        k.AddArc(&arc(r.x + t, r.y, t));
        k.AddLine(Vector2::new(r.right() - t, r.y));
        k.AddArc(&arc(r.right(), r.y + t, t));
        k.AddLine(Vector2::new(r.right(), r.bottom() - b));
        if b > 0.0 {
            k.AddArc(&arc(r.right() - b, r.bottom(), b));
        }
        k.AddLine(Vector2::new(r.x + b, r.bottom()));
        if b > 0.0 {
            k.AddArc(&arc(r.x, r.bottom() - b, b));
        }
        k.EndFigure(D2D1_FIGURE_END_CLOSED);
        k.Close().ok()?;
        p.cast().ok()
    }
    pub fn fill(&self, r: R, radius: f32, c: C) {
        if c.a <= 0.0 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let (r, Some(b)) = (self.snap(r), self.brush(c)) else { return };
        unsafe {
            let q = radius.min(r.w / 2.0).min(r.h / 2.0);
            if q <= 0.0 {
                self.dc.FillRectangle(&r.d2d(), &b);
            } else {
                self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: q, radiusY: q }, &b);
            }
        }
    }
    pub fn fill_shape(&self, r: R, radii: (f32, f32), c: C) {
        if radii.0 == radii.1 {
            return self.fill(r, radii.0, c);
        }
        unsafe {
            if let (Some(g), Some(b)) = (self.outline(self.snap(r), radii), self.brush(c)) {
                self.dc.FillGeometry(&g, &b, None);
            }
        }
    }
    /// a contour just inside the edge
    pub fn stroke(&self, r: R, radii: (f32, f32), width: f32, c: C) {
        if c.a <= 0.0 {
            return;
        }
        let r = self.snap(r).grow(-width / 2.0);
        let q = |v: f32| if v > 0.0 { (v - width / 2.0).max(0.0) } else { 0.0 };
        unsafe {
            if let (Some(g), Some(b)) = (self.outline(r, (q(radii.0), q(radii.1))), self.brush(c)) {
                self.dc.DrawGeometry(&g, &b, width, None);
            }
        }
    }
    /// part of a ring, clockwise from the top; `k` from 0 to 1
    pub fn ring(&self, cx: f32, cy: f32, radius: f32, width: f32, k: f32, c: C) {
        let Some(b) = self.brush(c) else { return };
        unsafe {
            if k >= 0.9995 {
                self.dc.DrawEllipse(&D2D1_ELLIPSE { point: Vector2::new(cx, cy), radiusX: radius, radiusY: radius }, &b, width, None);
                return;
            }
            if k <= 0.0005 {
                return;
            }
            let (s, co) = (k * std::f32::consts::TAU).sin_cos();
            let Ok(p) = self.g.d2d.CreatePathGeometry() else { return };
            let Ok(o) = p.Open() else { return };
            o.BeginFigure(Vector2::new(cx, cy - radius), D2D1_FIGURE_BEGIN_HOLLOW);
            o.AddArc(&D2D1_ARC_SEGMENT {
                point: Vector2::new(cx + radius * s, cy - radius * co),
                size: D2D_SIZE_F { width: radius, height: radius },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if k > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
            });
            o.EndFigure(D2D1_FIGURE_END_OPEN);
            if o.Close().is_ok() {
                self.dc.DrawGeometry(&p, &b, width, &self.g.round);
            }
        }
    }
    /// a line through many points; closed down to `floor` and filled when `area` is given
    pub fn curve(&self, pts: &[(f32, f32)], width: f32, c: C, area: Option<(f32, C, C)>) {
        if pts.len() < 2 {
            return;
        }
        unsafe {
            let v: Vec<Vector2> = pts.iter().map(|p| Vector2::new(p.0, p.1)).collect();
            if let Some((floor, top, low)) = area {
                let hi = pts.iter().fold(floor, |m, p| m.min(p.1));
                let st = [D2D1_GRADIENT_STOP { position: 0.0, color: col(top) }, D2D1_GRADIENT_STOP { position: 1.0, color: col(low) }];
                if let (Ok(g), Some(b)) = (self.g.d2d.CreatePathGeometry(), self.linear(&st, (0.0, hi), (0.0, floor))) {
                    if let Ok(o) = g.Open() {
                        o.BeginFigure(Vector2::new(pts[0].0, floor), D2D1_FIGURE_BEGIN_FILLED);
                        o.AddLines(&v);
                        o.AddLine(Vector2::new(pts[pts.len() - 1].0, floor));
                        o.EndFigure(D2D1_FIGURE_END_CLOSED);
                        if o.Close().is_ok() {
                            self.dc.FillGeometry(&g, &b, None);
                        }
                    }
                }
            }
            if let (Ok(g), Some(b)) = (self.g.d2d.CreatePathGeometry(), self.brush(c)) {
                if let Ok(o) = g.Open() {
                    o.BeginFigure(v[0], D2D1_FIGURE_BEGIN_HOLLOW);
                    o.AddLines(&v[1..]);
                    o.EndFigure(D2D1_FIGURE_END_OPEN);
                    if o.Close().is_ok() {
                        self.dc.DrawGeometry(&g, &b, width, &self.g.round);
                    }
                }
            }
        }
    }
    pub fn gradient(&self, r: R, radii: (f32, f32), top: C, low: C, across: bool) {
        unsafe {
            let st = [D2D1_GRADIENT_STOP { position: 0.0, color: col(top) }, D2D1_GRADIENT_STOP { position: 1.0, color: col(low) }];
            let to = if across { (r.right(), r.y) } else { (r.x, r.bottom()) };
            if let (Some(g), Some(b)) = (self.outline(self.snap(r), radii), self.linear(&st, (r.x, r.y), to)) {
                self.dc.FillGeometry(&g, &b, None);
            }
        }
    }
    /// Light around a line through many points, as `lit` does around a box: strongest at `at`, gone `reach` away.
    /// `strokes`: how wide and how strong, one over the other
    pub fn curve_lit(&self, pts: &[(f32, f32)], at: (f32, f32), reach: f32, c: C, strokes: &[(f32, f32)]) {
        if pts.len() < 2 {
            return;
        }
        unsafe {
            let st = [(0.0, 1.0), (0.35, 0.55), (0.7, 0.14), (1.0, 0.0)].map(|(position, k)| D2D1_GRADIENT_STOP { position, color: col(c.a(k)) });
            let rt: &ID2D1RenderTarget = &self.dc;
            let Ok(s) = rt.CreateGradientStopCollection(&st, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
            let p = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: Vector2::new(at.0, at.1), gradientOriginOffset: Vector2::new(0.0, 0.0), radiusX: reach, radiusY: reach };
            let (Ok(b), Ok(g)) = (rt.CreateRadialGradientBrush(&p, None, &s), self.g.d2d.CreatePathGeometry()) else { return };
            let v: Vec<Vector2> = pts.iter().map(|p| Vector2::new(p.0, p.1)).collect();
            let Ok(o) = g.Open() else { return };
            o.BeginFigure(v[0], D2D1_FIGURE_BEGIN_HOLLOW);
            o.AddLines(&v[1..]);
            o.EndFigure(D2D1_FIGURE_END_OPEN);
            if o.Close().is_err() {
                return;
            }
            for (w, k) in strokes {
                b.SetOpacity(k * self.opacity());
                self.dc.DrawGeometry(&g, &b, *w, &self.g.round);
            }
        }
    }
    /// light spreading from a point: `c` there, nothing at the given radii
    pub fn glow(&self, r: R, radii: (f32, f32), at: (f32, f32), size: (f32, f32), c: C) {
        if c.a <= 0.0 {
            return;
        }
        unsafe {
            let st = [D2D1_GRADIENT_STOP { position: 0.0, color: col(c) }, D2D1_GRADIENT_STOP { position: 1.0, color: col(c.a(0.0)) }];
            let rt: &ID2D1RenderTarget = &self.dc;
            let Ok(s) = rt.CreateGradientStopCollection(&st, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
            let p = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: Vector2::new(at.0, at.1), gradientOriginOffset: Vector2::new(0.0, 0.0), radiusX: size.0, radiusY: size.1 };
            let Ok(b) = rt.CreateRadialGradientBrush(&p, None, &s) else { return };
            b.SetOpacity(self.opacity());
            if let Some(g) = self.outline(self.snap(r), radii) {
                self.dc.FillGeometry(&g, &b, None);
            }
        }
    }
    /// The light of the cursor on a rounded box: `edge` along its contour, `halo` just outside it, `inside` over it.
    /// Strongest at `at`, gone `reach` away.
    pub fn lit(&self, r: R, radius: f32, at: (f32, f32), reach: f32, c: C, edge: f32, halo: f32, inside: f32) {
        unsafe {
            let st = [(0.0, 1.0), (0.35, 0.55), (0.7, 0.14), (1.0, 0.0)].map(|(position, k)| D2D1_GRADIENT_STOP { position, color: col(c.a(k)) });
            let rt: &ID2D1RenderTarget = &self.dc;
            let Ok(s) = rt.CreateGradientStopCollection(&st, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
            let p = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: Vector2::new(at.0, at.1), gradientOriginOffset: Vector2::new(0.0, 0.0), radiusX: reach, radiusY: reach };
            let Ok(b) = rt.CreateRadialGradientBrush(&p, None, &s) else { return };
            let r = self.snap(r);
            let shape = |d: f32| {
                let (r, q) = (r.grow(d), if radius > 0.0 { (radius.min(r.w / 2.0).min(r.h / 2.0) + d).max(0.0) } else { 0.0 });
                D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: q, radiusY: q }
            };
            if inside > 0.0 {
                b.SetOpacity(inside * self.opacity());
                self.dc.FillRoundedRectangle(&shape(0.0), &b);
            }
            if halo > 0.0 {
                for (d, k) in [(1.0, 0.5), (2.5, 0.27), (4.0, 0.13), (5.5, 0.05)] {
                    b.SetOpacity(halo * k * self.opacity());
                    self.dc.DrawRoundedRectangle(&shape(d), &b, if d == 1.0 { 2.0 } else { 1.5 }, None);
                }
            }
            if edge > 0.0 {
                b.SetOpacity(edge * self.opacity());
                self.dc.DrawRoundedRectangle(&shape(-0.6), &b, 1.2, None);
            }
        }
    }
    /// soft shadow of a rounded shape, `dy` lower; `blur` as in CSS
    pub fn shadow(&self, r: R, radius: f32, dy: f32, blur: f32, alpha: f32) {
        let z = self.z;
        let o = self.snap(rect(r.x, r.y + dy, r.w, r.h));
        let (w, h) = ((o.w * z).round().max(1.0) as u32, (o.h * z).round().max(1.0) as u32);
        let q = ((radius * z).round().max(0.0) as u32).min(w / 2).min(h / 2);
        let s = (blur / 2.0 * z * 10.0).round().max(5.0) as u32;
        let m = (s as f32 / 10.0 * 3.0).ceil();
        let most = 2 * m as u32 + 2 * q + 1; // from here on, the middle doesn't change any more
        let (bw, bh) = (w.min(most), h.min(most));
        let Some(b) = self.g.shadow_bmp(bw, bh, q, s) else { return };
        let o = o.grow(m / z);
        // cut in two halves, or in three with the middle stretched
        let cuts = |n: u32, big: bool, from: f32, to: f32| {
            let n = n as f32 + 2.0 * m;
            if big { (vec![0.0, (n - 1.0) / 2.0, (n + 1.0) / 2.0, n], vec![from, from + (n - 1.0) / 2.0 / z, to - (n - 1.0) / 2.0 / z, to]) } else { (vec![0.0, n], vec![from, to]) }
        };
        let (tx, xs) = cuts(bw, w > most, o.x, o.right());
        let (ty, ys) = cuts(bh, h > most, o.y, o.bottom());
        unsafe { self.dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED) }; // no seams between the pieces
        for j in 1..ys.len() {
            for i in 1..xs.len() {
                let d = D2D_RECT_F { left: xs[i - 1], top: ys[j - 1], right: xs[i], bottom: ys[j] };
                let f = D2D_RECT_F { left: tx[i - 1], top: ty[j - 1], right: tx[i], bottom: ty[j] };
                unsafe { self.dc.DrawBitmap(&b, Some(&d), alpha * self.opacity(), D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, Some(&f), None) };
            }
        }
        unsafe { self.dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
    }
    pub fn text(&self, s: &str, f: Font, r: R, c: C) {
        if s.is_empty() || c.a <= 0.0 {
            return;
        }
        // baselines on whole pixels: letters don't blur
        let y = (r.y * self.z).round() / self.z;
        let Some(b) = self.brush(c) else { return };
        self.g.text(s, f, r.w, |t| unsafe {
            let opt = if f.face == 1 || f.lines == 0 { D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT } else { D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT | D2D1_DRAW_TEXT_OPTIONS_CLIP };
            self.dc.DrawTextLayout(Vector2::new(r.x, y), &t.lay, &b, opt);
        });
    }
    /// the box of an icon: whole real pixels, and exactly 24 when close to that
    pub fn ico_size(z: f32, s: f32) -> f32 {
        let n = (s * z).round();
        (if (n - 24.0).abs() <= 4.0 { 24.0 } else { n }) / z
    }
    pub fn icon(&self, name: &str, s: f32, cx: f32, cy: f32, c: C) {
        let box_ = Self::ico_size(self.z, s);
        let line = (1.5f32).max(1.08 * self.z).max((0.95 + (s - 18.0).max(0.0) * 0.022) * self.z) * 24.0 / (box_ * self.z);
        let (Some(i), Some(b)) = (self.g.icon(name, line), self.brush(c)) else { return };
        let q = |v: f32| (v * self.z).round() / self.z;
        let k = box_ / 24.0;
        self.with_matrix(Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: q(cx - box_ / 2.0), M32: q(cy - box_ / 2.0) }, || unsafe {
            for Shape::Geo { g, fill, op } in i.iter() {
                b.SetOpacity(self.opacity() * op);
                if *fill {
                    self.dc.FillGeometry(g, &b, None);
                } else {
                    self.dc.DrawGeometry(g, &b, line, &self.g.round);
                }
            }
        });
    }
    /// a rounded window onto a picture that covers `whole`
    pub fn through(&self, p: &Img, whole: R, r: R, radii: (f32, f32)) {
        if let Some(g) = unsafe { self.outline(self.snap(r), radii) } {
            self.seen(p, whole, &g);
        }
    }
    /// the same through a shape with these corners, which is then tinted
    pub fn through_shape(&self, p: Option<(&Img, R)>, pts: &[(f32, f32)], c: C) {
        let v: Vec<Vector2> = pts.iter().map(|p| Vector2::new(p.0, p.1)).collect();
        unsafe {
            let (Some(b), Ok(g)) = (self.brush(c), self.g.d2d.CreatePathGeometry()) else { return };
            let (Some((first, rest)), Ok(o)) = (v.split_first(), g.Open()) else { return };
            o.BeginFigure(*first, D2D1_FIGURE_BEGIN_FILLED);
            o.AddLines(rest);
            o.EndFigure(D2D1_FIGURE_END_CLOSED);
            if o.Close().is_ok() {
                if let Some((p, whole)) = p {
                    self.seen(p, whole, &g);
                }
                self.dc.FillGeometry(&g, &b, None);
            }
        }
    }
    fn seen<G: Param<ID2D1Geometry>>(&self, p: &Img, whole: R, g: G) {
        let Some(b) = self.g.bitmap(p) else { return };
        let k = (whole.w / p.w as f32).max(whole.h / p.h as f32);
        let (cx, cy) = whole.mid();
        let t = Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: cx - p.w as f32 * k / 2.0, M32: cy - p.h as f32 * k / 2.0 };
        let bp = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR };
        unsafe {
            if let Ok(br) = self.dc.CreateBitmapBrush(&b, Some(&bp), None) {
                br.SetTransform(&t);
                br.SetOpacity(self.opacity());
                self.dc.FillGeometry(g, &br, None);
            }
        }
    }
    /// a picture in a box: one to one when it was made for that size
    pub fn image(&self, p: &Img, r: R, cover: bool, radius: f32) {
        let (Some(b), r) = (self.g.bitmap(p), self.snap(r)) else { return };
        let (iw, ih) = (p.w as f32, p.h as f32);
        let src = if cover {
            let k = (r.w / iw).max(r.h / ih);
            let (w, h) = (r.w / k, r.h / k);
            rect((iw - w) / 2.0, (ih - h) / 2.0, w, h)
        } else {
            rect(0.0, 0.0, iw, ih)
        };
        let exact = (r.w * self.z - src.w).abs() < 0.6 && (r.h * self.z - src.h).abs() < 0.6;
        let still = {
            let m = self.m.borrow();
            let m = m.last().unwrap();
            (m.M11 - self.z).abs() < 1e-4 && m.M12 == 0.0
        };
        let mode = if exact && still { D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR } else { D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC };
        let go = || unsafe { self.dc.DrawBitmap(&b, Some(&r.d2d()), self.opacity(), mode, Some(&src.d2d()), None) };
        if radius <= 0.0 {
            return go();
        }
        // a brush made of the picture fills the rounded shape: smooth corners without an extra layer
        unsafe {
            let bp = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: mode };
            let k = r.w / src.w;
            let t = Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: r.h / src.h, M31: r.x - src.x * k, M32: r.y - src.y * r.h / src.h };
            if let Ok(br) = self.dc.CreateBitmapBrush(&b, Some(&bp), None) {
                br.SetTransform(&t);
                br.SetOpacity(self.opacity());
                self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius.min(r.w / 2.0), radiusY: radius.min(r.h / 2.0) }, &br);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn half(v: u16) -> f32 {
        let (s, e, m) = (if v >> 15 == 1 { -1.0 } else { 1.0 }, (v >> 10 & 31) as i32, (v & 1023) as f32);
        s * if e == 0 { m / 1024.0 * 2f32.powi(-14) } else { (1.0 + m / 1024.0) * 2f32.powi(e - 15) }
    }
    /// what the graphics card makes of a few colours, against the numbers of hdr.rs
    #[test]
    fn hdr_light_is_what_it_should_be() {
        let g = Gfx::new().unwrap();
        let cols = [white(1.0), black(1.0), rgb(0x808080), rgb(0xff0000), rgb(0x00ff00), rgb(0x0a84ff), rgb(0xa9c0ff), rgb(0x101418), white(0.5), rgb(0xff453a).a(0.4), NONE];
        let n = cols.len() as u32;
        let (dc, plain, to, read) = g
            .with(|g| unsafe {
                let size = D2D_SIZE_U { width: n, height: 1 };
                let wide = |o| D2D1_BITMAP_PROPERTIES1 { pixelFormat: LIGHT, ..props(o) };
                Ok((g.dc.clone(), g.dc.CreateBitmap(size, None, 0, &props(D2D1_BITMAP_OPTIONS_TARGET))?, g.dc.CreateBitmap(size, None, 0, &wide(D2D1_BITMAP_OPTIONS_TARGET))?, g.dc.CreateBitmap(size, None, 0, &wide(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW))?))
            })
            .unwrap();
        unsafe { dc.SetTarget(&plain) };
        g.paint(&dc, 1.0, |p| cols.iter().enumerate().for_each(|(i, c)| p.fill(rect(i as f32, 0.0, 1.0, 1.0), 0.0, *c))).unwrap();
        g.lighten(&plain, &to, 2.5).unwrap();
        let got: Vec<[f32; 4]> = unsafe {
            read.CopyFromBitmap(None, &to, None).unwrap();
            let m = read.Map(D2D1_MAP_OPTIONS_READ).unwrap();
            std::slice::from_raw_parts(m.bits.cast::<u16>(), n as usize * 4).chunks(4).map(|c| [half(c[0]), half(c[1]), half(c[2]), half(c[3])]).collect()
        };
        for (c, got) in cols.iter().zip(got) {
            let l = crate::hdr::light([c.r, c.g, c.b], 2.5);
            println!("{:.2} {:.2} {:.2} {:.2} -> {got:.3?}, wanted {:.3?}", c.r, c.g, c.b, c.a, l.map(|v| v * c.a));
            assert!((got[3] - c.a).abs() < 0.01);
            for i in 0..3 {
                assert!((got[i] - l[i] * c.a).abs() < 0.03 + 0.02 * l[i].abs(), "{c:?} {got:?} {l:?}");
            }
        }
    }
    /// on the real screen, with HDR on: the light Windows sends out for the same colours, drawn the old way and in HDR
    #[test]
    #[ignore]
    fn hdr_on_the_screen() {
        use windows::Win32::UI::HiDpi::*;
        use windows::Win32::UI::WindowsAndMessaging::*;
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let on = crate::hdr::screens();
            println!("screens in HDR: {on:?}");
            let w = on[0].1;
            let cols = [white(1.0), rgb(0x808080), rgb(0x0b1120), rgb(0x0a84ff), rgb(0xff453a)];
            let g = Gfx::new().unwrap();
            let h = crate::app::make_window(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, w!("light")).unwrap();
            SetWindowPos(h, Some(HWND_TOPMOST), 100, 100, 200, 40, SWP_NOACTIVATE | SWP_SHOWWINDOW).unwrap();
            let mut s = g.surface(h, 200, 40).unwrap();
            for hdr in [None, Some(w)] {
                let dup = g.with(|g| g.dxgi.GetAdapter()?.EnumOutputs(0)?.cast::<IDXGIOutput5>()?.DuplicateOutput1(&g.d3d, 0, &[DXGI_FORMAT_R16G16B16A16_FLOAT])).unwrap();
                let (mut info, mut res) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
                // the first frames can be empty, or from before
                for i in 0..20 {
                    if i > 0 {
                        let _ = dup.ReleaseFrame();
                    }
                    g.draw(&mut s, 1.0, hdr, |p| cols.iter().enumerate().for_each(|(i, c)| p.fill(rect(i as f32 * 40.0, 0.0, 40.0, 40.0), 0.0, *c))).unwrap();
                    std::thread::sleep(std::time::Duration::from_millis(30));
                    let _ = dup.AcquireNextFrame(500, &mut info, &mut res);
                }
                println!("frame shown at {}", info.LastPresentTime);
                g.with(|g| {
                    let tex: ID3D11Texture2D = res.unwrap().cast()?;
                    let mut d = D3D11_TEXTURE2D_DESC::default();
                    tex.GetDesc(&mut d);
                    let d = D3D11_TEXTURE2D_DESC { Width: 200, Height: 1, MipLevels: 1, ArraySize: 1, Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, ..d };
                    let mut to = None;
                    g.d3d.CreateTexture2D(&d, None, Some(&mut to))?;
                    let (to, cx) = (to.unwrap(), g.d3d.GetImmediateContext()?);
                    cx.CopySubresourceRegion(&to, 0, 0, 0, 0, &tex, 0, Some(&D3D11_BOX { left: 100, top: 120, front: 0, right: 300, bottom: 121, back: 1 }));
                    let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                    cx.Map(&to, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
                    let px = std::slice::from_raw_parts(m.pData.cast::<u16>(), 800);
                    for i in 0..cols.len() {
                        let c = &px[(i * 40 + 20) * 4..];
                        println!("{} colour {i}: {:.3} {:.3} {:.3}", if hdr.is_some() { "HDR" } else { "old" }, half(c[0]), half(c[1]), half(c[2]));
                    }
                    cx.Unmap(&to, 0);
                    dup.ReleaseFrame()
                })
                .unwrap();
            }
            let _ = DestroyWindow(h);
        }
    }
}
