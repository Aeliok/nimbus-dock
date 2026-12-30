//! What's playing (Windows media controls) and the Wi-Fi / Bluetooth radios
use crate::{err, event, icons, log, Res};
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Media::Control::{GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status};
use windows::Media::MediaPlaybackAutoRepeatMode as Repeat;
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};

/// waits for a Windows operation, 8 seconds at most
macro_rules! wait {
    ($op:expr) => {{
        let op = $op.map_err(err)?;
        let end = Instant::now() + Duration::from_secs(8);
        while op.Status().map_err(err)?.0 == 0 {
            if Instant::now() > end {
                return Err("Windows did not answer in time".into());
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        op.GetResults().map_err(err)
    }};
}

fn manager() -> Res<Manager> {
    wait!(Manager::RequestAsync())
}
fn playing(s: &Session) -> bool {
    s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|p| p == Status::Playing)
}
/// chats and calls: whoever speaks there is not something one listens to
const TALK: &[&str] = &["discord", "vesktop", "telegram", "ayugram", "64gram", "whatsapp", "msteams", "microsoftteams", "teams.exe", "squirrel.teams", "zoom.us", "zoom.exe", "zoomvideo", "skype", "slack", "signal.exe", "signal-desktop", "viber", "messenger", "webex", "ciscocollab", "teamspeak", "ts3client", "mumble", "guilded", "wechat", "weixin", "element.exe", "element-desktop", "line.exe\0"];
fn talks(app: &str) -> bool {
    let app = app.to_lowercase();
    TALK.iter().any(|t| match t.strip_suffix('\0') {
        Some(t) => app == t, // too short a name to be looked for within others
        None => app.contains(t),
    })
}
/// the one that is playing, or the one Windows considers current
fn session(m: &Manager) -> Option<Session> {
    let ok = |s: &Session| !s.SourceAppUserModelId().is_ok_and(|a| talks(&a.to_string()));
    let all: Vec<Session> = m.GetSessions().ok()?.into_iter().filter(ok).collect();
    all.iter().find(|s| playing(s)).cloned().or_else(|| m.GetCurrentSession().ok().filter(ok)).or_else(|| all.first().cloned())
}

pub fn start() {
    std::thread::spawn(|| {
        crate::com::init_mta();
        let mut p = Player::default();
        loop {
            match p.poll() {
                Ok(v) => event("media", v),
                Err(e) => {
                    p.manager = None;
                    log(format!("media: {e}"));
                    event("media", Value::Null);
                    std::thread::sleep(Duration::from_secs(4));
                }
            }
            // just after a change of track the cover may still be on its way
            let soon = p.since.is_some_and(|t| t.elapsed() < Duration::from_secs(4));
            std::thread::sleep(Duration::from_millis(if soon { 350 } else { 1000 }));
        }
    });
}
#[derive(Default)]
struct Player {
    manager: Option<Manager>,
    key: String,
    thumb: Option<String>,
    since: Option<Instant>,
    read: Option<Instant>,
    missing: u32,
    /// the app that plays and its program
    app: (String, String),
}
impl Player {
    fn poll(&mut self) -> Res<Value> {
        if self.manager.is_none() {
            self.manager = Some(manager()?);
        }
        let Some(s) = self.manager.as_ref().and_then(session) else {
            self.key.clear();
            self.thumb = None;
            return Ok(Value::Null);
        };
        self.look(&s)
    }
    fn look(&mut self, s: &Session) -> Res<Value> {
        let p = wait!(s.TryGetMediaPropertiesAsync())?;
        let tl = s.GetTimelineProperties().map_err(err)?;
        let on = playing(s);
        const SECOND: f64 = 1e7; // Windows counts in tenths of a microsecond
        let mut pos = tl.Position().map_err(err)?.Duration as f64 / SECOND;
        let dur = tl.EndTime().map_err(err)?.Duration as f64 / SECOND;
        let updated = tl.LastUpdatedTime().map_err(err)?.UniversalTime;
        const YEAR_2001: i64 = 126_227_808_000_000_000;
        if on && updated > YEAR_2001 {
            pos += (now() - updated) as f64 / SECOND;
        }
        if dur > 0.0 && pos > dur {
            pos = dur;
        }
        let str = |r: windows::core::Result<windows::core::HSTRING>| r.map(|s| s.to_string()).unwrap_or_default();
        let (title, artist, album) = (str(p.Title()), str(p.Artist()), str(p.AlbumTitle()));
        let key = format!("{title}|{artist}|{album}");
        let mut changed = false;
        if key != self.key {
            self.key = key.clone();
            self.since = Some(Instant::now());
            self.read = None;
            self.missing = 0;
            changed = true;
        }
        // players (browsers above all) announce the new title first and its cover later, under the same title: the one read
        // right away is often the previous track's. So it's read again, often at first, then now and then
        let within = |t: Option<Instant>, s: u64| t.is_some_and(|t| t.elapsed() < Duration::from_secs(s));
        if within(self.since, 20) || !within(self.read, 5) {
            self.read = Some(Instant::now());
            match self.cover(p.Thumbnail().ok()) {
                Some(t) => {
                    self.missing = 0;
                    if self.thumb.as_ref() != Some(&t) {
                        self.thumb = Some(t);
                        changed = true;
                    }
                }
                None => {
                    self.missing += 1;
                    if self.missing >= 3 && self.thumb.take().is_some() {
                        changed = true; // this one really has none
                    }
                }
            }
        }
        let app = str(s.SourceAppUserModelId());
        if app != self.app.0 {
            self.app = (app.clone(), crate::apps::program(&app));
        }
        let round = |v: f64| (v * 100.0).round() / 100.0;
        let mut d = json!({
            "key": key, "title": title, "artist": artist, "album": album, "app": app, "program": self.app.1, "playing": on,
            "position": round(pos), "duration": round(dur), "shuffle": shuffle(s), "repeat": repeat(s).map_or("", repeat_name),
        });
        if changed {
            d["thumb"] = json!(self.thumb);
        }
        Ok(d)
    }
    fn cover(&self, r: Option<IRandomAccessStreamReference>) -> Option<String> {
        match read(&r?) {
            Ok(b) if b.is_empty() => None,
            Ok(b) => Some(icons::data_url(kind(&b), &b)),
            Err(e) => {
                if self.missing == 0 {
                    log(format!("cover art not read: {e}"));
                }
                None
            }
        }
    }
}
fn now() -> i64 {
    let mut t = windows_sys::Win32::Foundation::FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    unsafe { windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime(&mut t) };
    (t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64
}
fn read(r: &IRandomAccessStreamReference) -> Res<Vec<u8>> {
    let st = wait!(r.OpenReadAsync())?;
    let size = st.Size().map_err(err)?.min(32 << 20) as u32;
    let rd = DataReader::CreateDataReader(&st).map_err(err)?;
    let n = wait!(rd.LoadAsync(size))?;
    let mut b = vec![0; n as usize];
    rd.ReadBytes(&mut b).map_err(err)?;
    let _ = rd.Close();
    Ok(b)
}
/// the image type, from its first bytes
fn kind(b: &[u8]) -> &'static str {
    match b {
        [0x89, 0x50, ..] => "image/png",
        [0x47, 0x49, ..] => "image/gif",
        [0x42, 0x4D, ..] => "image/bmp",
        _ if b.get(8..10) == Some(b"WE") => "image/webp",
        _ => "image/jpeg",
    }
}
fn shuffle(s: &Session) -> bool {
    s.GetPlaybackInfo().and_then(|i| i.IsShuffleActive()).and_then(|r| r.Value()).unwrap_or(false)
}
fn repeat(s: &Session) -> Option<Repeat> {
    s.GetPlaybackInfo().and_then(|i| i.AutoRepeatMode()).and_then(|r| r.Value()).ok()
}
fn repeat_name(r: Repeat) -> &'static str {
    match r {
        Repeat::List => "List",
        Repeat::Track => "Track",
        _ => "None",
    }
}

pub fn action(what: &str, value: f64) -> Res<bool> {
    let Some(s) = session(&manager()?) else { return Ok(false) };
    match what {
        "toggle" => wait!(s.TryTogglePlayPauseAsync()),
        "next" => wait!(s.TrySkipNextAsync()),
        "prev" => wait!(s.TrySkipPreviousAsync()),
        "seek" => wait!(s.TryChangePlaybackPositionAsync((value * 1e7) as i64)),
        "shuffle" => wait!(s.TryChangeShuffleActiveAsync(!shuffle(&s))),
        // None → List → Track → None
        "repeat" => wait!(s.TryChangeAutoRepeatModeAsync(match repeat(&s) {
            Some(Repeat::List) => Repeat::Track,
            Some(Repeat::Track) => Repeat::None,
            _ => Repeat::List,
        })),
        _ => Ok(false),
    }
}

fn all_radios() -> Res<Vec<Radio>> {
    wait!(Radio::RequestAccessAsync())?;
    Ok(wait!(Radio::GetRadiosAsync())?.into_iter().collect())
}
pub fn radios() -> Res<Value> {
    let (mut wifi, mut bt) = (Value::Null, Value::Null);
    for r in all_radios()? {
        let on = json!(r.State().map_err(err)? == RadioState::On);
        match r.Kind().map_err(err)? {
            RadioKind::WiFi => wifi = on,
            RadioKind::Bluetooth => bt = on,
            _ => {}
        }
    }
    Ok(json!({ "wifi": wifi, "bt": bt }))
}
pub fn radio_set(kind: &str, on: bool) -> Res<Value> {
    let want = if kind == "bt" { RadioKind::Bluetooth } else { RadioKind::WiFi };
    for r in all_radios()? {
        if r.Kind().map_err(err)? == want {
            wait!(r.SetStateAsync(if on { RadioState::On } else { RadioState::Off }))?;
        }
    }
    radios()
}

#[cfg(test)]
mod tests {
    #[test]
    fn chats_are_not_music() {
        for a in ["com.squirrel.Discord.Discord", "Telegram.exe", "TelegramMessengerLLP.TelegramDesktop_t4vj0pshhgkwm!Telegram.TelegramDesktop.Store", "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App", "MSTeams_8wekyb3d8bbwe!MSTeams", "LINE.exe"] {
            assert!(super::talks(a), "{a}");
        }
        for a in ["308046B0AF4A39CB", "firefox.exe", "Spotify.exe", "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "Chrome", "MSEdge", "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App", "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic", "vlc.exe", "ZoomPlayer.exe", "Offline.exe"] {
            assert!(!super::talks(a), "{a}");
        }
    }
}
#[cfg(test)]
mod live {
    // watches the test player: cargo test live_covers -- --ignored --nocapture
    use super::*;
    #[test]
    #[ignore]
    fn live_covers() {
        crate::com::init_mta();
        let (mut p, begin, mut key, mut at) = (Player::default(), Instant::now(), String::new(), Instant::now());
        while begin.elapsed() < Duration::from_secs(26) {
            let mine = manager().ok().and_then(|m| m.GetSessions().ok()).and_then(|l| l.into_iter().find(|s| s.SourceAppUserModelId().is_ok_and(|a| a.to_string().contains("nimbus.test"))));
            if let Some(Ok(d)) = mine.map(|s| p.look(&s)) {
                let k = d["key"].as_str().unwrap_or("").to_string();
                if k != key {
                    key = k;
                    at = Instant::now();
                    println!("{:.1}s {key}", begin.elapsed().as_secs_f32());
                }
                if let Some(t) = d.get("thumb") {
                    let t = t.as_str().unwrap_or("");
                    let sum = t.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
                    println!("   cover {sum:08x} ({} KB) {:.2}s after the title", t.len() / 1366, at.elapsed().as_secs_f32());
                }
            }
            std::thread::sleep(Duration::from_millis(350));
        }
    }
}
