//! From one wallpaper to the next. A photo of the desktop as it is now lies over it, below every window; the real wallpaper
//! changes underneath, unseen, and then comes through: first along the outlines of what is in it, and from those it fills in. The photo is
//! made of the light the screen really gets, HDR included: neither its coming nor its going can be told.
use crate::sys::log;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::WinRT::Direct3D11::*;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::*;

const LONG: f32 = 900.0;
/// how long one point takes to change, of the whole time
const SOFT: f32 = 0.5;
/// the outlines are looked for in a copy this many times smaller
const LESS: u32 = 4;

/// above the desktop and its icons, below every other window
pub const BELOW_ALL: isize = 1; // HWND_BOTTOM

/// the photo is up; `go`: the wallpaper has been changed. `over` hears when the desktop is bare again
pub struct Fade {
    pub go: Sender<()>,
    pub over: Receiver<()>,
}

pub fn desktop() -> Option<HWND> {
    unsafe { FindWindowW(w!("Progman"), None).ok() }
}
/// the user turned animations off in Windows
pub fn wanted() -> bool {
    let mut on = BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&mut on as *mut BOOL).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    on.as_bool()
}
/// Comes back once the photo of `of` is on the screen; `level`: where among the windows.
/// None: it can't be done, the wallpaper just changes.
pub fn start(of: isize, level: isize) -> Option<Fade> {
    let ((ready, is_ready), (go, went), (end, over)) = (channel(), channel(), channel());
    std::thread::spawn(move || unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        if let Err(e) = run(HWND(of as _), HWND(level as _), &ready, &went) {
            log(&format!("wallpaper: no transition: {e}"));
        }
        drop(ready);
        let _ = end.send(());
        if com {
            CoUninitialize();
        }
    });
    is_ready.recv_timeout(Duration::from_millis(900)).ok()?;
    Some(Fade { go, over })
}

/// closed whatever happens
struct Pane(HWND);
impl Drop for Pane {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}
/// what a window looks like, each time it changes
struct Eye {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
}
impl Eye {
    unsafe fn new(d3d: &ID3D11Device, of: HWND) -> Result<(Eye, (u32, u32))> {
        let dev: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&d3d.cast::<IDXGIDevice>()?)?.cast()?;
        let item: GraphicsCaptureItem = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForWindow(of)?;
        let size = item.Size()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&dev, DirectXPixelFormat::R16G16B16A16Float, 1, size)?;
        let session = pool.CreateCaptureSession(&item)?;
        let _ = session.SetIsCursorCaptureEnabled(false);
        let _ = session.SetIsBorderRequired(false);
        session.StartCapture()?;
        Ok((Eye { pool, session }, (size.Width as u32, size.Height as u32)))
    }
    fn next(&self) -> Option<Direct3D11CaptureFrame> {
        self.pool.TryGetNextFrame().ok()
    }
}
impl Drop for Eye {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}
fn wait<T>(ms: u64, mut f: impl FnMut() -> Option<T>) -> Option<T> {
    let t = Instant::now();
    loop {
        if let Some(v) = f() {
            return Some(v);
        }
        if t.elapsed().as_millis() as u64 > ms {
            return None;
        }
        std::thread::sleep(Duration::from_millis(3));
    }
}
/// slow to leave, and a long soft landing
fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let s = t * t * (3.0 - 2.0 * t);
    s + (1.0 - (1.0 - t).powi(3) - s) * 0.45
}
/// how much of the photo is left where the new one comes at `at` (0 first, 1 last)
fn left(at: f32, p: f32) -> f32 {
    let k = ((at - (p * (1.0 + SOFT) - SOFT)) / SOFT).clamp(0.0, 1.0);
    k * k * k * (k * (k * 6.0 - 15.0) + 10.0)
}
/// When each point of the new picture comes, 0 to 1: the outlines first, the strongest before the others, then outwards from
/// them. What is the same in both (the icons on the desktop) has no say.
fn order(new: &[f32], old: &[f32], w: usize, h: usize) -> Vec<f32> {
    // near to how bright it looks, HDR too
    let seen = |p: &[f32]| -> Vec<f32> {
        p.chunks(4).map(|c| (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).max(0.0)).map(|l| (l / (1.0 + l)).powf(0.45)).collect()
    };
    let (raw, was) = (seen(new), seen(old));
    let lum = blur(&raw, w, h, 1);
    let mut edge = vec![0f32; w * h];
    for y in 1..h.saturating_sub(1) {
        for x in 1..w - 1 {
            let at = |dx: isize, dy: isize| lum[((y as isize + dy) * w as isize + x as isize + dx) as usize];
            let gx = at(1, -1) + 2.0 * at(1, 0) + at(1, 1) - at(-1, -1) - 2.0 * at(-1, 0) - at(-1, 1);
            let gy = at(-1, 1) + 2.0 * at(0, 1) + at(1, 1) - at(-1, -1) - 2.0 * at(0, -1) - at(1, -1);
            let i = y * w + x;
            edge[i] = gx.hypot(gy) * ((raw[i] - was[i]).abs() * 40.0).min(1.0);
        }
    }
    // what counts as a full outline depends on the picture: a dark one has faint ones
    let full = {
        let mut e = edge.clone();
        let k = e.len() * 97 / 100;
        *e.select_nth_unstable_by(k, f32::total_cmp).1
    }
    .max(0.03);
    let reach = w as f32 * 0.12;
    let mut t: Vec<f32> = edge.iter().map(|e| e / full).map(|e| if e > 0.12 { (1.0 - e.min(1.0)) * reach } else { 1e6 }).collect();
    // spreading outwards, in two passes
    let near = |t: &mut [f32], i: usize, js: [(isize, f32); 4]| {
        for (j, d) in js {
            t[i] = t[i].min(t[(i as isize + j) as usize] + d);
        }
    };
    let (s, q) = (w as isize, std::f32::consts::SQRT_2);
    for y in 1..h.saturating_sub(1) {
        (1..w - 1).for_each(|x| near(&mut t, y * w + x, [(-1, 1.0), (-s, 1.0), (-s - 1, q), (-s + 1, q)]));
    }
    for y in (1..h.saturating_sub(1)).rev() {
        (1..w - 1).rev().for_each(|x| near(&mut t, y * w + x, [(1, 1.0), (s, 1.0), (s + 1, q), (s - 1, q)]));
    }
    // the rim was left out so far
    (0..w).for_each(|x| (t[x], t[(h - 1) * w + x]) = (t[w + x], t[(h - 2) * w + x]));
    (0..h).for_each(|y| (t[y * w], t[y * w + w - 1]) = (t[y * w + 1], t[y * w + w - 2]));
    let t = blur(&t, w, h, 3);
    let far = t.iter().copied().fold(1.0, f32::max);
    // the same share of the picture at every moment, whatever is in it, but with time for the outlines to be seen
    const N: usize = 2048;
    let bin = |v: f32| ((v / far * N as f32) as usize).min(N - 1);
    let mut many = vec![0usize; N];
    t.iter().for_each(|v| many[bin(*v)] += 1);
    let mut sum = 0;
    let rank: Vec<f32> = many
        .iter()
        .map(|n| {
            sum += n;
            ((sum as f32 - *n as f32 / 2.0) / t.len() as f32).powf(0.6)
        })
        .collect();
    t.iter().map(|v| rank[bin(*v)]).collect()
}
/// each point becomes the mean of those around it, twice
fn blur(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut v = v.to_vec();
    for _ in 0..2 {
        for (n, m, step, next) in [(h, w, 1, w), (w, h, w, 1)] {
            let from = v.clone();
            for a in 0..n {
                for b in 0..m {
                    let (lo, hi) = (b.saturating_sub(r), (b + r).min(m - 1));
                    v[a * next + b * step] = (lo..=hi).map(|k| from[a * next + k * step]).sum::<f32>() / (hi - lo + 1) as f32;
                }
            }
        }
    }
    v
}
/// 0 to 1 as a half float
fn half(v: f32) -> u16 {
    if v < 6.2e-5 { 0 } else { ((v.to_bits() >> 13) - (112 << 10)) as u16 }
}
unsafe fn run(of: HWND, level: HWND, ready: &Sender<()>, went: &Receiver<()>) -> Result<()> {
    let mut d3d = None;
    D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None)?;
    let d3d = d3d.ok_or(Error::from(E_FAIL))?;
    let dxgi: IDXGIDevice = d3d.cast()?;
    let (eye, (w, h)) = Eye::new(&d3d, of)?;
    let first = wait(400, || eye.next()).ok_or(Error::from(E_FAIL))?;

    let cx = d3d.GetImmediateContext()?;
    // kept: the pictures the eye gives are lent
    let keep = |f: Direct3D11CaptureFrame| -> Result<ID3D11Texture2D> {
        let tex: ID3D11Texture2D = f.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?;
        let mut d = D3D11_TEXTURE2D_DESC::default();
        tex.GetDesc(&mut d);
        let d = D3D11_TEXTURE2D_DESC { Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, CPUAccessFlags: 0, MiscFlags: 0, ..d };
        let mut to = None;
        d3d.CreateTexture2D(&d, None, Some(&mut to))?;
        let to = to.ok_or(Error::from(E_FAIL))?;
        cx.CopyResource(&to, &tex);
        Ok(to)
    };
    let kept = keep(first)?;
    // the pane it is shown on
    let mut r = RECT::default();
    GetWindowRect(of, &mut r)?;
    let top = if level == HWND_TOPMOST { WS_EX_TOPMOST } else { WINDOW_EX_STYLE(0) };
    let pane = Pane(crate::app::make_window(top | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT, w!("NimbusFade"))?);
    let fac: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: w,
        Height: h,
        Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
        ..Default::default()
    };
    let chain = fac.CreateSwapChainForComposition(&d3d, &desc, None)?;
    chain.cast::<IDXGISwapChain3>()?.SetColorSpace1(DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709)?;
    let dcomp: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
    let target = dcomp.CreateTargetForHwnd(pane.0, true)?;
    let visual = dcomp.CreateVisual()?;
    visual.SetContent(&chain)?;
    target.SetRoot(&visual)?;
    dcomp.Commit()?;

    let d2d: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
    let dc = d2d.CreateDevice(&dxgi)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
    let kind = |format, alpha, options| D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format, alphaMode: alpha }, dpiX: 96.0, dpiY: 96.0, bitmapOptions: options, ..Default::default() };
    const F16: DXGI_FORMAT = DXGI_FORMAT_R16G16B16A16_FLOAT;
    let picture = |t: &ID3D11Texture2D| dc.CreateBitmapFromDxgiSurface(&t.cast::<IDXGISurface>()?, Some(&kind(F16, D2D1_ALPHA_MODE_IGNORE, D2D1_BITMAP_OPTIONS_NONE)));
    let photo = picture(&kept)?;
    let screen = dc.CreateBitmapFromDxgiSurface(&chain.GetBuffer::<IDXGISurface>(0)?, Some(&kind(F16, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW)))?;
    // `through`: what is left of the photo, None for all of it
    let frame = |through: Option<&ID2D1Image>| -> Result<()> {
        dc.SetTarget(&screen);
        dc.BeginDraw();
        dc.DrawImage(through.unwrap_or(&photo.cast()?), None, None, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_COMPOSITE_MODE_SOURCE_COPY);
        dc.EndDraw(None, None)?;
        chain.Present(1, DXGI_PRESENT(0)).ok()
    };
    // a small copy, read back
    let (sw, sh) = ((w / LESS).max(4), (h / LESS).max(4));
    let small = |b: &ID2D1Bitmap1| -> Result<Vec<f32>> {
        let size = D2D_SIZE_U { width: sw, height: sh };
        const F32: DXGI_FORMAT = DXGI_FORMAT_R32G32B32A32_FLOAT;
        let to = dc.CreateBitmap(size, None, 0, &kind(F32, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BITMAP_OPTIONS_TARGET))?;
        let read = dc.CreateBitmap(size, None, 0, &kind(F32, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW))?;
        dc.SetTarget(&to);
        dc.BeginDraw();
        dc.DrawBitmap(b, Some(&D2D_RECT_F { left: 0.0, top: 0.0, right: sw as f32, bottom: sh as f32 }), 1.0, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None);
        dc.EndDraw(None, None)?;
        read.CopyFromBitmap(None, &to, None)?;
        let m = read.Map(D2D1_MAP_OPTIONS_READ)?;
        let out = (0..sh).flat_map(|y| std::slice::from_raw_parts(m.bits.add((y * m.pitch) as usize).cast::<f32>(), sw as usize * 4).iter().copied()).collect();
        read.Unmap()?;
        Ok(out)
    };    frame(None)?;
    SetWindowPos(pane.0, Some(level), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_SHOWWINDOW)?;
    frame(None)?;
    frame(None)?;
    let before = small(&photo)?;
    while eye.next().is_some() {}
    let _ = ready.send(());

    // Windows takes its time to read the new picture and put it up: seen when the desktop changes, and then is still
    let t = Instant::now();
    let (mut set, mut changed, mut last, mut n, mut fresh) = (None, None, Instant::now(), 0, None);
    loop {
        pump();
        if set.is_none() {
            match went.try_recv() {
                Ok(()) => set = Some(Instant::now()),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                _ => {}
            }
        }
        if let Some(f) = eye.next() {
            fresh = Some(keep(f)?);
            (last, n) = (Instant::now(), n + 1);
            changed.get_or_insert(last);
        }
        let ms = |t: Instant| t.elapsed().as_millis();
        if let Some(s) = set {
            if changed.is_some_and(|c| ms(last) > 60 || ms(c) > 1300) || (changed.is_none() && ms(s) > 1500) {
                break;
            }
        }
        if ms(t) > 9000 {
            break;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    drop(eye);
    let after = match &fresh {
        Some(t) => small(&picture(t)?)?,
        None => before.clone(),
    };
    let t0 = Instant::now();
    let px: Vec<[u16; 4]> = order(&after, &before, sw as usize, sh as usize).into_iter().map(|v| [0, 0, 0, half(v)]).collect();
    let took = t0.elapsed().as_millis();
    // when each point goes -> how much is left of it now -> as large as the screen -> the photo, through it
    let map = dc.CreateBitmap(D2D_SIZE_U { width: sw, height: sh }, Some(px.as_ptr().cast()), sw * 8, &kind(F16, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BITMAP_OPTIONS_NONE))?;
    let (now, wide, mask) = (dc.CreateEffect(&CLSID_D2D1TableTransfer)?, dc.CreateEffect(&CLSID_D2D12DAffineTransform)?, dc.CreateEffect(&CLSID_D2D1AlphaMask)?);
    let set_to = |e: &ID2D1Effect, prop: i32, kind, v: &[u8]| e.SetValue(prop as u32, kind, v);
    now.SetInput(0, &map, true);
    wide.SetInput(0, &now.GetOutput()?, true);
    set_to(&wide, D2D1_2DAFFINETRANSFORM_PROP_INTERPOLATION_MODE.0, D2D1_PROPERTY_TYPE_ENUM, &(D2D1_2DAFFINETRANSFORM_INTERPOLATION_MODE_LINEAR.0 as u32).to_ne_bytes())?;
    set_to(&wide, D2D1_2DAFFINETRANSFORM_PROP_BORDER_MODE.0, D2D1_PROPERTY_TYPE_ENUM, &(D2D1_BORDER_MODE_HARD.0 as u32).to_ne_bytes())?;
    let m: Vec<u8> = [w as f32 / sw as f32, 0.0, 0.0, h as f32 / sh as f32, 0.0, 0.0].iter().flat_map(|v| v.to_ne_bytes()).collect();
    set_to(&wide, D2D1_2DAFFINETRANSFORM_PROP_TRANSFORM_MATRIX.0, D2D1_PROPERTY_TYPE_MATRIX_3X2, &m)?;
    mask.SetInput(0, &photo, true);
    mask.SetInput(1, &wide.GetOutput()?, true);
    let through = mask.GetOutput()?;
    let t = Instant::now();
    let mut frames = 0;
    loop {
        let p = t.elapsed().as_secs_f32() * 1000.0 / LONG;
        if p >= 1.0 {
            break;
        }
        let p = ease(p);
        let table: Vec<u8> = (0..=255).flat_map(|i| left(i as f32 / 255.0, p).to_ne_bytes()).collect();
        set_to(&now, D2D1_TABLETRANSFER_PROP_ALPHA_TABLE.0, D2D1_PROPERTY_TYPE_BLOB, &table)?;
        frame(Some(&through))?;
        frames += 1;
        pump();
    }
    log(&format!("wallpaper: transition of {frames} frames, {} ms after the change ({n} seen, outlines in {took} ms)", set.map_or(0, |s: Instant| t.duration_since(s).as_millis())));
    Ok(())
}
unsafe fn pump() {
    let mut m = MSG::default();
    while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
        DispatchMessageW(&m);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_photo_opens_all_the_way() {
        assert!((0..=10).all(|i| left(i as f32 / 10.0, 0.0) == 1.0 && left(i as f32 / 10.0, 1.0) == 0.0));
        assert!((0..100).all(|i| ease(i as f32 / 100.0) < ease((i + 1) as f32 / 100.0)) && ease(1.0) == 1.0);
        assert!((1..50).all(|i| left(0.5, i as f32 / 50.0) >= left(0.5, (i + 1) as f32 / 50.0)));
    }
    #[test]
    fn outlines_come_first() {
        // a square in the middle, and an icon in a corner that is there before and after
        let (w, h) = (240, 135);
        let pic = |square: f32| -> Vec<f32> {
            (0..w * h).flat_map(|i| {
                let (x, y) = (i % w, i / w);
                let v = if (5..12).contains(&x) && (5..12).contains(&y) { 1.0 } else if (90..150).contains(&x) && (40..95).contains(&y) { square } else { 0.1 };
                [v, v, v, 1.0]
            }).collect()
        };
        let t = order(&pic(0.8), &pic(0.3), w, h);
        let at = |x: usize, y: usize| t[y * w + x];
        assert!(at(90, 60) < 0.3 && at(120, 67) > at(100, 67) && at(100, 67) > at(90, 67), "{} {} {}", at(90, 67), at(100, 67), at(120, 67));
        assert!(at(5, 8) > 0.6 && t.iter().all(|v| (0.0..=1.0).contains(v)), "{}", at(5, 8));
        // nothing changes: everything together
        let t = order(&pic(0.3), &pic(0.3), w, h);
        assert!(t.iter().all(|v| *v == t[0]));
        assert!([(0.0, 0), (0.5, 0x3800), (1.0, 0x3c00)].iter().all(|(v, b)| half(*v) == *b));
    }
    /// on the real desktop: the wallpaper there is now is put up again, so nothing changes on this PC. Prints how long each part takes
    #[test]
    #[ignore]
    fn on_the_desktop() {
        unsafe {
            use windows::Win32::UI::HiDpi::*;
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            crate::sys::log_to(&std::env::temp_dir());
            let mut b = [0u16; 512];
            SystemParametersInfoW(SPI_GETDESKWALLPAPER, 512, Some(b.as_mut_ptr().cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).unwrap();
            println!("{} animations {}", PCWSTR(b.as_ptr()).to_string().unwrap(), wanted());
            let desk = desktop().unwrap();
            let t = Instant::now();
            let f = start(desk.0 as isize, HWND_BOTTOM.0 as isize);
            println!("photo up: {} after {:?}", f.is_some(), t.elapsed());
            let f = f.unwrap();
            let pane = FindWindowW(None, w!("NimbusFade")).unwrap();
            let mut below = Vec::new();
            let mut h = GetWindow(pane, GW_HWNDNEXT);
            while let Ok(x) = h {
                let mut c = [0u16; 64];
                let l = GetClassNameW(x, &mut c);
                if IsWindowVisible(x).as_bool() {
                    below.push(String::from_utf16_lossy(&c[..l as usize]));
                }
                h = GetWindow(x, GW_HWNDNEXT);
            }
            println!("below it: {below:?}");
            let t = Instant::now();
            SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(b.as_mut_ptr().cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(3)).unwrap();
            println!("set in {:?}", t.elapsed());
            f.go.send(()).unwrap();
            f.over.recv().unwrap();
            println!("over after {:?}", t.elapsed());
        }
    }
    /// a small desktop of its own, in a corner of the screen: the light that reaches the screen with and without the photo over
    /// it, and what the transition looks like. NIMBUS_SHOTS: two pictures and a folder, with | in between
    #[test]
    #[ignore]
    fn light_and_look() {
        use crate::gfx::*;
        use std::rc::Rc;
        use windows::Win32::UI::HiDpi::*;
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let v = std::env::var("NIMBUS_SHOTS").unwrap();
            let v: Vec<&str> = v.split('|').collect();
            let pics: Vec<Img> = v[..2].iter().map(|p| Rc::new(crate::images::read_file(p, 1600, 0).unwrap())).collect();
            let white = crate::hdr::screens().first().map(|s| s.1);
            println!("HDR {white:?}");
            let g = Gfx::new().unwrap();
            let h = crate::app::make_window(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_NOACTIVATE, w!("fake")).unwrap();
            SetWindowPos(h, Some(HWND_TOPMOST), 100, 100, 1600, 900, SWP_NOACTIVATE | SWP_SHOWWINDOW).unwrap();
            let mut s = g.surface(h, 1600, 900).unwrap();
            let mut show = |i: usize| (0..3).for_each(|_| g.draw(&mut s, 1.0, white, 1, |p| p.image(&pics[i], rect(0.0, 0.0, 1600.0, 900.0), true, 0.0)).unwrap());

            let mut d3d = None;
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None).unwrap();
            let d3d = d3d.unwrap();
            let dup = d3d.cast::<IDXGIDevice>().unwrap().GetAdapter().unwrap().EnumOutputs(0).unwrap().cast::<IDXGIOutput5>().unwrap().DuplicateOutput1(&d3d, 0, &[DXGI_FORMAT_R16G16B16A16_FLOAT]).unwrap();
            let light = |v: u16| {
                let (s, e, m) = (if v >> 15 == 1 { -1.0 } else { 1.0 }, (v >> 10 & 31) as i32, (v & 1023) as f32);
                s * if e == 0 { m / 1024.0 * 2f32.powi(-14) } else { (1.0 + m / 1024.0) * 2f32.powi(e - 15) }
            };
            let look = || -> Option<Vec<f32>> {
                let (mut info, mut res) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
                dup.AcquireNextFrame(60, &mut info, &mut res).ok()?;
                let tex: ID3D11Texture2D = res?.cast().ok()?;
                let mut d = D3D11_TEXTURE2D_DESC::default();
                tex.GetDesc(&mut d);
                let d = D3D11_TEXTURE2D_DESC { Width: 1600, Height: 900, MipLevels: 1, ArraySize: 1, Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, ..d };
                let mut to = None;
                d3d.CreateTexture2D(&d, None, Some(&mut to)).ok()?;
                let (to, cx) = (to?, d3d.GetImmediateContext().ok()?);
                cx.CopySubresourceRegion(&to, 0, 0, 0, 0, &tex, 0, Some(&D3D11_BOX { left: 100, top: 100, front: 0, right: 1700, bottom: 1000, back: 1 }));
                let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                cx.Map(&to, 0, D3D11_MAP_READ, 0, Some(&mut m)).ok()?;
                let mut out = Vec::with_capacity(400 * 225 * 3);
                for y in 0..225 {
                    let row = std::slice::from_raw_parts((m.pData as *const u8).add(y * 4 * m.RowPitch as usize).cast::<u16>(), 6400);
                    (0..400).for_each(|x| out.extend((0..3).map(|c| light(row[x * 16 + c]))));
                }
                cx.Unmap(&to, 0);
                let _ = dup.ReleaseFrame();
                Some(out)
            };
            let settled = |look: &dyn Fn() -> Option<Vec<f32>>| {
                let mut v = None;
                for _ in 0..12 {
                    v = look().or(v);
                }
                v.unwrap()
            };
            let png = |v: &[f32], name: String| {
                let k = white.unwrap_or(1.0);
                let q = |v: f32| ((v / k).clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
                let px = v.chunks(3).flat_map(|c| [q(c[2]), q(c[1]), q(c[0]), 255]).collect();
                std::fs::write(format!("{}\\{name}.png", v2(&std::env::var("NIMBUS_SHOTS").unwrap())), crate::images::png(&Pic { w: 400, h: 225, px })).unwrap();
            };
            show(0);
            std::thread::sleep(Duration::from_millis(200));
            let bare = settled(&look);
            let f = start(h.0 as isize, HWND_TOPMOST.0 as isize).unwrap();
            std::thread::sleep(Duration::from_millis(100));
            let under = settled(&look);
            let worst = bare.iter().zip(&under).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            println!("brightest {:.2}, largest difference with the photo over it {worst:.4}", bare.iter().cloned().fold(0.0, f32::max));
            show(1);
            f.go.send(()).unwrap();
            let t = Instant::now();
            let mut n = 0;
            while f.over.try_recv().is_err() {
                if let Some(v) = look() {
                    if t.elapsed().as_millis() > 100 + n * 75 {
                        png(&v, format!("fade{n}"));
                        n += 1;
                    }
                }
            }
            println!("over after {:?}", t.elapsed());
            std::thread::sleep(Duration::from_millis(100));
            png(&settled(&look), format!("fade{n}"));
            assert!(worst < 0.03, "{worst}");
            let _ = DestroyWindow(h);
        }
    }
    fn v2(s: &str) -> String {
        s.rsplit('|').next().unwrap().into()
    }
}
