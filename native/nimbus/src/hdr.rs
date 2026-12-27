//! HDR: Windows shows ordinary windows on an HDR screen with plain sRGB colours, narrower than what the same screen gives them
//! with HDR off, so they look washed out. Nimbus draws as always, then one table turns the frame into HDR light: strong
//! colours get wider and brighter, while white, greys and words keep the brightness of every other program.
use windows::core::PCWSTR;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;

/// steps of the table along each colour
pub const N: usize = 65;

/// for each screen with HDR on: its name, and how bright white is there (1: 80 nits)
pub fn screens() -> Vec<(String, f32)> {
    let mut out = Vec::new();
    unsafe {
        let (mut np, mut nm) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) != ERROR_SUCCESS {
            return out;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None) != ERROR_SUCCESS {
            return out;
        }
        for p in &paths[..np as usize] {
            let head = |t, size: usize| DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: t, size: size as u32, adapterId: p.targetInfo.adapterId, id: p.targetInfo.id };
            let mut c = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO { header: head(DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO, size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>()), ..Default::default() };
            // bit 1: on; bit 2: only the colours are managed, without HDR
            if DisplayConfigGetDeviceInfo(&mut c.header) != 0 || c.Anonymous.value & 0b110 != 0b010 {
                continue;
            }
            let mut w = DISPLAYCONFIG_SDR_WHITE_LEVEL { header: head(DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, size_of::<DISPLAYCONFIG_SDR_WHITE_LEVEL>()), ..Default::default() };
            let white = if DisplayConfigGetDeviceInfo(&mut w.header) == 0 && w.SDRWhiteLevel > 0 { w.SDRWhiteLevel as f32 / 1000.0 } else { 2.5 };
            let mut s = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            s.header = DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32, adapterId: p.sourceInfo.adapterId, id: p.sourceInfo.id };
            if DisplayConfigGetDeviceInfo(&mut s.header) == 0 {
                out.push((PCWSTR(s.viewGdiDeviceName.as_ptr()).to_string().unwrap_or_default(), white));
            }
        }
    }
    out
}
/// the name `screens` calls a monitor by
pub fn name(m: HMONITOR) -> String {
    let mut i = MONITORINFOEXW::default();
    i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    unsafe {
        let _ = GetMonitorInfoW(m, (&mut i as *mut MONITORINFOEXW).cast());
        PCWSTR(i.szDevice.as_ptr()).to_string().unwrap_or_default()
    }
}

/// what an ordinary colour becomes, in linear light where 1 is 80 nits; `white`: the brightness of white
pub fn light(c: [f32; 3], white: f32) -> [f32; 3] {
    let [r, g, b] = c.map(|v| if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
    // read as Display P3, the colours of a wide screen left to itself; greys don't move
    let wide = [1.224_94 * r - 0.224_94 * g, -0.042_06 * r + 1.042_06 * g, -0.019_64 * r - 0.078_64 * g + 1.098_28 * b];
    let strength = c.iter().fold(0.0f32, |a, v| a.max(*v)) - c.iter().fold(1.0f32, |a, v| a.min(*v));
    let k = white * (1.0 + 0.5 * strength * strength * (3.0 - 2.0 * strength));
    wide.map(|v| v * k)
}
/// the whole table, blue changing fastest
pub fn table(white: f32) -> Vec<f32> {
    let at = |i: usize| i as f32 / (N - 1) as f32;
    let mut v = Vec::with_capacity(N * N * N * 4);
    for r in 0..N {
        for g in 0..N {
            for b in 0..N {
                v.extend(light([at(r), at(g), at(b)], white));
                v.push(1.0);
            }
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn greys_stay_and_colours_grow() {
        for v in [0.0, 0.2, 0.5, 1.0] {
            let [r, g, b] = light([v; 3], 2.5);
            assert!((r - g).abs() < 2e-3 && (g - b).abs() < 2e-3, "{r} {g} {b}");
        }
        assert!((light([1.0; 3], 2.5)[0] - 2.5).abs() < 0.01);
        let red = light([1.0, 0.0, 0.0], 2.5);
        assert!(red[0] > 4.0 && red[1] < 0.0);
        // no step back along a ramp
        let y = |v: f32| light([v * 0.5, v * 0.7, v], 2.5)[2];
        assert!((0..100).all(|i| y(i as f32 / 100.0) < y((i + 1) as f32 / 100.0)));
    }
}