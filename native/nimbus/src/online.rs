//! What Nimbus asks the web: exchange rates, calendars, lyrics, weather. Always from a background thread
use crate::media::parse_lyrics;
use crate::sys::{log, wide};
use serde_json::Value;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;
use windows::core::*;
use windows::Win32::Networking::WinHttp::*;

type Res<T> = std::result::Result<T, String>;

struct H(*mut c_void);
impl Drop for H {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}
fn h(p: *mut c_void) -> Res<H> {
    if p.is_null() { Err(Error::from_win32().message()) } else { Ok(H(p)) }
}
/// a page, as text; at most 20 MB, and never a minute of waiting
pub fn get(url: &str) -> Res<String> {
    Ok(String::from_utf8_lossy(&bytes(url)?).into_owned())
}
pub fn bytes(url: &str) -> Res<Vec<u8>> {
    let e = |e: Error| e.message();
    let (secure, rest) = match url.split_once("://") {
        Some((s, r)) if s.eq_ignore_ascii_case("https") => (true, r),
        Some((s, r)) if s.eq_ignore_ascii_case("http") => (false, r),
        _ => return Err("not a web address".into()),
    };
    let cut = rest.find(['/', '?']).unwrap_or(rest.len());
    let (host, path) = rest.split_at(cut);
    let (host, port) = match host.rsplit_once(':').and_then(|(h, p)| Some((h, p.parse::<u16>().ok()?))) {
        Some(x) => x,
        None => (host, if secure { 443 } else { 80 }),
    };
    let path = if path.starts_with('/') { path.to_string() } else { format!("/{path}") };
    let (host, path) = (wide(host), wide(path.split('#').next().unwrap_or("/")));
    unsafe {
        let s = h(WinHttpOpen(w!("NimbusDock"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        WinHttpSetTimeouts(s.0, 6000, 6000, 8000, 12000).map_err(e)?;
        let c = h(WinHttpConnect(s.0, PCWSTR(host.as_ptr()), port, 0))?;
        let r = h(WinHttpOpenRequest(c.0, w!("GET"), PCWSTR(path.as_ptr()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) }))?;
        WinHttpSendRequest(r.0, None, None, 0, 0, 0).map_err(e)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(e)?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some((&mut code as *mut u32).cast()), &mut n, std::ptr::null_mut()).map_err(e)?;
        if code != 200 {
            return Err(format!("the address answered {code}"));
        }
        let (mut out, mut buf) = (Vec::new(), vec![0u8; 65536]);
        loop {
            let mut n = 0;
            WinHttpReadData(r.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n).map_err(e)?;
            if n == 0 {
                return Ok(out);
            }
            out.extend_from_slice(&buf[..n as usize]);
            if out.len() > 20 << 20 {
                return Err("too large".into());
            }
        }
    }
}
pub fn json(url: &str) -> Res<Value> {
    serde_json::from_str(&get(url)?).map_err(|e| e.to_string())
}
/// as part of an address
pub fn enc(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

/// synced lyrics from lrclib.net, else the plain words
pub fn lyrics(title: &str, artist: &str, album: &str, dur: f64) -> Vec<(f64, String)> {
    let base = format!("track_name={}&artist_name={}", enc(title), enc(artist));
    let mut q = base.clone();
    if !album.is_empty() {
        q += &format!("&album_name={}", enc(album));
    }
    if dur > 0.0 {
        q += &format!("&duration={dur:.0}");
    }
    let j = json(&format!("https://lrclib.net/api/get?{q}")).ok().or_else(|| {
        let l = json(&format!("https://lrclib.net/api/search?{base}")).ok()?;
        let l = l.as_array()?;
        l.iter().find(|x| x["syncedLyrics"].is_string()).or(l.first()).cloned()
    });
    j.map(|j| parse_lyrics(j["syncedLyrics"].as_str(), j["plainLyrics"].as_str())).unwrap_or_default()
}
/// rates of the European Central Bank, new every day
pub fn rate(from: &str, to: &str) -> Option<f64> {
    json(&format!("https://api.frankfurter.app/latest?from={}&to={}", enc(from), enc(to))).ok()?["rates"][to].as_f64()
}
/// calendars by their secret address; when one doesn't answer, the last copy instead of an empty calendar
pub fn calendars(urls: &[String]) -> Vec<String> {
    static LAST: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    let mut all = Vec::new();
    for u in urls {
        let a = match u.get(..7) {
            Some(p) if p.eq_ignore_ascii_case("webcal:") => format!("https:{}", &u[7..]),
            _ => u.clone(),
        };
        let got = get(&a);
        let mut l = LAST.lock().unwrap_or_else(|e| e.into_inner());
        let l = l.get_or_insert_with(HashMap::new);
        match got {
            Ok(t) => {
                l.insert(u.clone(), t);
            }
            Err(e) => log(&format!("calendar: {e}")), // never the address: it's a secret
        }
        all.extend(l.get(u).cloned());
    }
    all
}
/// name of the place and Open-Meteo's answer; the place is the chosen city, or found from the connection
pub fn weather(city: &str) -> Res<(String, Value)> {
    let p = if city.is_empty() {
        json("https://ipwho.is/")?
    } else {
        let g = json(&format!("https://geocoding-api.open-meteo.com/v1/search?count=1&language=en&name={}", enc(city)))?;
        g["results"].get(0).cloned().ok_or("city not found")?
    };
    let (Some(lat), Some(lon)) = (p["latitude"].as_f64(), p["longitude"].as_f64()) else { return Err("location not found: set a city in Settings".into()) };
    let name = p[if city.is_empty() { "city" } else { "name" }].as_str().unwrap_or("").to_string();
    const Q: &str = "current=temperature_2m,apparent_temperature,weather_code,relative_humidity_2m,wind_speed_10m,is_day&hourly=temperature_2m,weather_code,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset&timezone=auto&forecast_days=6";
    let d = json(&format!("https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&{Q}"))?;
    if !d["current"].is_object() {
        return Err(d["reason"].as_str().unwrap_or("no answer from the service").into());
    }
    Ok((name, d))
}
