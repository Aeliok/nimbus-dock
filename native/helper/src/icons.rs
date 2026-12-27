//! Icons as PNG data URLs
use crate::{err, lock, win, Res};
use base64::Engine;
use std::collections::HashMap;
use std::ptr::null_mut;
use std::sync::Mutex;
use windows::core::HSTRING;
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn png(w: u32, h: u32, rgba: &[u8]) -> Option<String> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().ok()?.write_image_data(rgba).ok()?;
    Some(data_url("image/png", &out))
}
pub fn data_url(kind: &str, bytes: &[u8]) -> String {
    format!("data:{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}
/// a bitmap's pixels, top to bottom, four bytes each (blue, green, red, alpha)
unsafe fn pixels(bmp: HBITMAP) -> Option<(i32, i32, Vec<u8>)> {
    let mut b: BITMAP = std::mem::zeroed();
    if GetObjectW(bmp as _, size_of::<BITMAP>() as i32, &mut b as *mut _ as *mut _) == 0 || b.bmWidth <= 0 || b.bmHeight == 0 {
        return None;
    }
    let (w, h) = (b.bmWidth, b.bmHeight.abs());
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
    let mut px = vec![0u8; w as usize * h as usize * 4];
    let dc = GetDC(null_mut());
    let n = GetDIBits(dc, bmp, 0, h as u32, px.as_mut_ptr() as _, &mut bi, DIB_RGB_COLORS);
    ReleaseDC(null_mut(), dc);
    (n == h).then_some((w, h, px))
}

pub fn from_handle(icon: HICON) -> Option<String> {
    unsafe {
        let mut ii: ICONINFO = std::mem::zeroed();
        if GetIconInfo(icon, &mut ii) == 0 {
            return None;
        }
        let r = draw(&ii);
        for b in [ii.hbmColor, ii.hbmMask] {
            if !b.is_null() {
                DeleteObject(b as _);
            }
        }
        r
    }
}
unsafe fn draw(ii: &ICONINFO) -> Option<String> {
    if ii.hbmColor.is_null() {
        // black and white: the mask holds both halves, transparency above and picture below
        let (w, h, m) = pixels(ii.hbmMask)?;
        let n = (w * (h / 2)) as usize;
        let out: Vec<u8> = (0..n).flat_map(|i| {
            let (hole, on) = (m[i * 4] != 0, m[(i + n) * 4] != 0);
            let c = if on && !hole { 255 } else { 0 };
            [c, c, c, if hole && !on { 0 } else { 255 }]
        }).collect();
        return png(w as u32, (h / 2) as u32, &out);
    }
    let (w, h, mut px) = pixels(ii.hbmColor)?;
    if px.chunks_exact(4).all(|p| p[3] == 0) {
        // old icon without transparency of its own: it's in the mask
        let mask = pixels(ii.hbmMask).filter(|m| m.0 == w && m.1 >= h);
        for (i, p) in px.chunks_exact_mut(4).enumerate() {
            p[3] = if mask.as_ref().is_some_and(|m| m.2[i * 4] != 0) { 0 } else { 255 };
        }
    }
    px.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
    png(w as u32, h as u32, &px)
}

/// .exe: extracted from resources at the exact size (sharp); otherwise from the shell (shortcuts, Store apps)
pub fn best(path: &str, size: i32) -> Res<Option<String>> {
    if path.to_ascii_lowercase().ends_with(".exe") && std::path::Path::new(path).is_file() {
        if let Some(s) = extract(path, size) {
            return Ok(Some(s));
        }
    }
    from_shell(path, size)
}
fn extract(path: &str, size: i32) -> Option<String> {
    let (mut icon, mut id) = (null_mut(), 0u32);
    unsafe {
        let n = PrivateExtractIconsW(win::wide(path).as_ptr(), 0, size, size, &mut icon, &mut id, 1, 0);
        if n == 0 || n == u32::MAX || icon.is_null() {
            return None;
        }
        let r = from_handle(icon);
        DestroyIcon(icon);
        r
    }
}
static PROC_ICONS: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);
pub fn for_process(pid: u32) -> Option<String> {
    let exe = win::exe_path(pid);
    let windows = std::env::var("SystemRoot").unwrap_or_default().to_lowercase();
    if exe.is_empty() || !std::path::Path::new(&exe).is_file() || (!windows.is_empty() && exe.to_lowercase().starts_with(&windows)) {
        return None;
    }
    lock(&PROC_ICONS).get_or_insert_with(HashMap::new).entry(exe.clone()).or_insert_with(|| extract(&exe, 48)).clone()
}
fn from_shell(path: &str, size: i32) -> Res<Option<String>> {
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).map_err(err)?;
        let Ok(bmp) = f.GetImage(windows::Win32::Foundation::SIZE { cx: size, cy: size }, SIIGBF(0x1 | 0x4)) else { return Ok(None) };
        let px = pixels(bmp.0 as _);
        DeleteObject(bmp.0 as _);
        Ok(px.and_then(|(w, h, mut px)| {
            for p in px.chunks_exact_mut(4) {
                // the shell multiplies the colors by the transparency; PNG wants them plain
                let a = p[3] as u32;
                if a > 0 && a < 255 {
                    p[..3].iter_mut().for_each(|c| *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8);
                }
                p.swap(0, 2);
            }
            png(w as u32, h as u32, &px)
        }))
    }
}
