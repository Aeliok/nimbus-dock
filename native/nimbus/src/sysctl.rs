//! What Windows is doing and what can be changed in it: sound, radios, theme, brightness, networks, the PC's figures
use crate::app::App;
use crate::sys;
use crate::*;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Instant;

pub const HIST: usize = 40;
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub pid: i64,
    pub name: String,
    pub exe: String,
    pub vol: f32,
    pub mute: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Net {
    pub ssid: String,
    pub signal: f32,
    pub open: bool,
    pub saved: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub cpu: f32,
    pub gpu: f32,
    pub vram: (f64, f64),
    pub mem: (f64, f64),
    /// free and total
    pub disk: (f64, f64),
    pub drive: String,
    pub rx: f64,
    pub tx: f64,
    pub ethernet: bool,
}
pub struct Sys {
    pub vol: f32,
    pub mute: bool,
    /// None: the PC has no such thing
    pub wifi: Option<bool>,
    pub bt: Option<bool>,
    pub dark: Option<bool>,
    pub dnd: Option<bool>,
    pub night: Option<bool>,
    pub bright: Option<f32>,
    pub bright_was: Option<f32>,
    pub ssid: String,
    pub bats: Vec<(String, i64)>,
    pub sessions: Vec<Session>,
    pub outs: Vec<(String, String, bool)>,
    pub nets: Option<Vec<Net>>,
    pub joining: String,
    /// who is listening or watching right now
    pub mic: Vec<String>,
    pub cam: Vec<String>,
    /// None: there is no microphone
    pub mic_mute: Option<bool>,
    /// Bluetooth headphones and speakers: name, connected
    pub bt_all: Option<Vec<(String, bool)>>,
    pub bt_busy: String,
    /// updates of Windows wait for the PC to turn off
    pub updates: bool,
    pub stats: Option<Stats>,
    pub hist: [Vec<f32>; 3],
    cpu_prev: (u64, u64),
    net_prev: Option<(f64, f64, f64)>,
    stats_at: f64,
    busy: Vec<&'static str>,
    /// when each thing was last changed by hand: what Windows said before that is old news
    touched: HashMap<String, Instant>,
}
impl Default for Sys {
    fn default() -> Self {
        Sys {
            vol: 50.0,
            mute: false,
            wifi: None,
            bt: None,
            dark: None,
            dnd: None,
            night: None,
            bright: None,
            bright_was: None,
            ssid: String::new(),
            bats: vec![],
            sessions: vec![],
            outs: vec![],
            nets: None,
            joining: String::new(),
            mic: vec![],
            cam: vec![],
            mic_mute: None,
            bt_all: None,
            bt_busy: String::new(),
            updates: false,
            stats: None,
            hist: [vec![0.0; HIST], vec![0.0; HIST], vec![0.0; HIST]],
            cpu_prev: sys::cpu_times(),
            net_prev: None,
            stats_at: -1e9,
            busy: vec![],
            touched: HashMap::new(),
        }
    }
}
impl Sys {
    fn touch(&mut self, k: &str) {
        self.touched.insert(k.into(), Instant::now());
    }
    fn since(&self, k: &str) -> f64 {
        self.touched.get(k).map_or(1e12, |t| t.elapsed().as_secs_f64() * 1000.0)
    }
    pub fn held(&self, k: &str) -> bool {
        self.since(k) < 300.0
    }
    /// changed by hand after (or just before) a question asked `ago` ms ago
    fn still(&self, k: &str, asked: Instant) -> bool {
        self.since(k) > asked.elapsed().as_secs_f64() * 1000.0 + 300.0
    }
}

// ---------------------------------------------------------------- reading
pub fn poll(a: &mut App) {
    let t = Instant::now();
    a.ask("radios", json!({}), move |a, r| {
        if let (Ok(r), true, true) = (r, a.sys.still("radios", t), a.sys.busy.is_empty()) {
            (a.sys.wifi, a.sys.bt) = (r["wifi"].as_bool(), r["bt"].as_bool());
            a.dirty();
        }
    });
    a.ask("themeget", json!({}), move |a, r| {
        if let (Ok(r), true) = (r, a.sys.still("dark", t)) {
            a.sys.dark = r.as_bool();
            a.dirty();
        }
    });
    a.ask("volget", json!({}), move |a, r| {
        if let (Ok(v), true) = (r, a.sys.still("vol", t)) {
            a.sys.vol = v["vol"].as_f64().unwrap_or(50.0) as f32;
            a.sys.mute = v["mute"] == true;
            a.dirty();
        }
    });
    a.ask("micget", json!({}), move |a, r| {
        if a.sys.still("mic", t) {
            a.sys.mic_mute = r.ok().and_then(|v| v.as_bool());
            a.dirty();
        }
    });
    a.ask("brightget", json!({}), move |a, r| {
        if a.sys.still("bright", t) {
            a.sys.bright = r.ok().and_then(|v| v.as_f64()).map(|v| v as f32);
            a.dirty();
        }
    });
    a.ask("btbattery", json!({}), |a, r| {
        let list = r.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
        a.sys.bats = list.iter().filter_map(|b| Some((b["name"].as_str()?.to_string(), b["pct"].as_i64()?))).collect();
        a.dirty();
    });
    ask_flip(a, "dnd");
    ask_flip(a, "night");
    a.job(ssid, |a, s| {
        a.sys.ssid = s;
        a.dirty();
    });
}
/// a program began or stopped using the microphone or the camera
pub fn listening(a: &mut App, d: &Value) {
    let names = |k: &str| d[k].as_array().map(|v| v.iter().map(|x| x["name"].as_str().unwrap_or("").to_string()).collect::<Vec<_>>()).unwrap_or_default();
    (a.sys.mic, a.sys.cam) = (names("mic"), names("cam"));
    if let Some(m) = d["mute"].as_bool() {
        a.sys.mic_mute = Some(m);
    }
}
pub fn flip_mic(a: &mut App) {
    let Some(m) = a.sys.mic_mute else { return a.open("ms-settings:sound") };
    a.sys.mic_mute = Some(!m);
    a.sys.touch("mic");
    a.tell("micmute", json!({ "m": !m }));
    island::mic(a, !m);
    a.dirty();
}
pub fn bt_devices(a: &mut App) {
    a.ask("btdevices", json!({}), |a, r| {
        let one = |x: &Value| (x["name"].as_str().unwrap_or("").to_string(), x["on"] == true);
        let mut v: Vec<_> = r.ok().and_then(|v| v.as_array().map(|l| l.iter().map(one).collect())).unwrap_or_default();
        v.sort_by_key(|d: &(String, bool)| (!d.1, d.0.to_lowercase()));
        a.sys.bt_all = Some(v);
        a.dirty();
    });
}
pub fn bt_connect(a: &mut App, name: &str, on: bool) {
    if !a.sys.bt_busy.is_empty() {
        return;
    }
    a.sys.bt_busy = name.into();
    a.ask("btconnect", json!({ "name": name, "on": on }), move |a, _| {
        bt_devices(a);
        // the sound gets there a moment after the device has answered
        a.after(2500.0, |a| {
            a.sys.bt_busy.clear();
            bt_devices(a);
            outputs(a);
        });
    });
    a.dirty();
}
pub fn updates(a: &mut App) {
    a.ask("updates", json!({}), |a, r| {
        a.sys.updates = r == Ok(Value::Bool(true));
        a.dirty();
    });
}
pub fn sessions(a: &mut App) {
    a.ask("sessions", json!({}), |a, r| {
        let Ok(r) = r else { return };
        let one = |x: &Value| Session { pid: x["pid"].as_i64().unwrap_or(0), name: x["name"].as_str().unwrap_or("").into(), exe: x["exe"].as_str().unwrap_or("").into(), vol: x["vol"].as_f64().unwrap_or(0.0) as f32, mute: x["mute"] == true };
        let mut v: Vec<Session> = r.as_array().map(|l| l.iter().map(one).collect()).unwrap_or_default();
        v.retain(|s| !s.exe.to_lowercase().contains("nimbus"));
        v.sort_by_key(|s| s.name.to_lowercase());
        for s in &mut v {
            // just moved by hand: that stays
            if a.sys.since(&format!("s{}", s.pid)) < 1500.0 {
                if let Some(o) = a.sys.sessions.iter().find(|o| o.pid == s.pid) {
                    (s.vol, s.mute) = (o.vol, o.mute);
                }
            }
        }
        a.sys.sessions = v;
        a.dirty();
    });
}
pub fn outputs(a: &mut App) {
    a.ask("outputs", json!({}), |a, r| {
        let one = |x: &Value| (x["id"].as_str().unwrap_or("").to_string(), x["name"].as_str().unwrap_or("").to_string(), x["def"] == true);
        a.sys.outs = r.ok().and_then(|v| v.as_array().map(|l| l.iter().map(one).collect())).unwrap_or_default();
        a.dirty();
    });
}
pub fn stats(a: &mut App) {
    let now = a.now();
    if now - a.sys.stats_at < 700.0 {
        return; // too soon after the last one: the measure would be made of noise
    }
    a.sys.stats_at = now;
    let (i, t) = sys::cpu_times();
    let (i0, t0) = std::mem::replace(&mut a.sys.cpu_prev, (i, t));
    let cpu = if t > t0 { (100.0 * (1.0 - (i - i0) as f32 / (t - t0) as f32)).round().clamp(0.0, 100.0) } else { 0.0 };
    a.ask("stats", json!({}), move |a, r| {
        let v = r.unwrap_or(Value::Null);
        let f = |k: &str| v[k].as_f64().unwrap_or(0.0);
        let now = a.now();
        let (mut rx, mut tx) = (0.0, 0.0);
        if v["rx"].is_number() {
            if let Some((t, r0, t0)) = a.sys.net_prev.replace((now, f("rx"), f("tx"))) {
                let dt = ((now - t) / 1000.0).max(0.001);
                (rx, tx) = (((f("rx") - r0) / dt).max(0.0), ((f("tx") - t0) / dt).max(0.0));
            }
        }
        let s = Stats {
            cpu,
            gpu: v["gpu"].as_f64().unwrap_or(-1.0) as f32,
            vram: (f("vramUsed"), f("vramTotal")),
            mem: sys::memory(),
            disk: (f("diskFree"), f("diskTotal")),
            drive: v["drive"].as_str().unwrap_or("C:").into(),
            rx,
            tx,
            ethernet: v["ethernet"] == true,
        };
        for (h, x) in a.sys.hist.iter_mut().zip([s.cpu, s.gpu.max(0.0), s.rx as f32]) {
            h.push(x);
            if h.len() > HIST {
                h.remove(0);
            }
        }
        a.sys.stats = Some(s);
        a.dirty();
    });
}

// ---------------------------------------------------------------- changing
pub fn set_volume(a: &mut App, v: f32) {
    a.sys.vol = v;
    a.sys.touch("vol");
    a.send_latest("vol", "volset", json!({ "v": v as i64 }));
    a.dirty();
}
pub fn set_mute(a: &mut App, m: bool) {
    a.sys.mute = m;
    a.sys.touch("vol");
    a.tell("mute", json!({ "m": m }));
    a.dirty();
}
pub fn set_bright(a: &mut App, v: f32) {
    a.sys.bright = Some(v);
    a.sys.touch("bright");
    a.send_latest("bright", "brightset", json!({ "v": v as i64 }));
    a.dirty();
}
pub fn set_app_volume(a: &mut App, pid: i64, v: f32) {
    if let Some(s) = a.sys.sessions.iter_mut().find(|s| s.pid == pid) {
        s.vol = v;
    }
    let k = format!("s{pid}");
    a.sys.touch(&k);
    a.send_latest(&k, "sessionvol", json!({ "pid": pid, "v": v as i64 }));
}
pub fn app_mute(a: &mut App, pid: i64) {
    let Some(s) = a.sys.sessions.iter_mut().find(|s| s.pid == pid) else { return };
    s.mute = !s.mute;
    let m = s.mute;
    a.sys.touch(&format!("s{pid}"));
    a.tell("sessionmute", json!({ "pid": pid, "m": m }));
}
pub fn set_dark(a: &mut App) {
    let on = a.sys.dark != Some(true);
    a.sys.dark = Some(on);
    a.sys.touch("dark");
    a.send_latest("dark", "themeset", json!({ "dark": on }));
}
/// one order at a time, until what Windows has is what was asked last
pub fn radio(a: &mut App, kind: &'static str) {
    let r = if kind == "bt" { &mut a.sys.bt } else { &mut a.sys.wifi };
    let Some(on) = r else { return };
    *on = !*on;
    a.sys.touch("radios");
    if !a.sys.busy.contains(&kind) {
        a.sys.busy.push(kind);
        send_radio(a, kind);
    }
}
fn send_radio(a: &mut App, kind: &'static str) {
    let get = move |a: &App| if kind == "bt" { a.sys.bt } else { a.sys.wifi };
    let on = get(a).unwrap_or(false);
    a.ask("radioset", json!({ "kind": kind, "on": on }), move |a, r| {
        if get(a) != Some(on) {
            return send_radio(a, kind); // pressed again meanwhile
        }
        a.sys.busy.retain(|k| *k != kind);
        a.sys.touch("radios");
        let v = match r {
            Ok(v) => v[kind].as_bool(),
            Err(_) => Some(!on),
        };
        if kind == "bt" { a.sys.bt = v } else { a.sys.wifi = v }
        if kind == "wifi" {
            a.after(3000.0, poll);
        }
        a.dirty();
    });
}
fn flag<'a>(a: &'a mut App, k: &str) -> &'a mut Option<bool> {
    if k == "dnd" { &mut a.sys.dnd } else { &mut a.sys.night }
}
pub fn ask_flip(a: &mut App, k: &'static str) {
    let t = Instant::now();
    a.ask(if k == "dnd" { "dndget" } else { "nightget" }, json!({}), move |a, r| {
        if a.sys.still(k, t) {
            *flag(a, k) = r.ok().and_then(|v| v.as_bool());
            a.dirty();
        }
    });
}
/// from the bell: said in the island, since no panel is open to show it
pub fn hush(a: &mut App) {
    if a.sys.dnd.is_some() {
        return hush_now(a);
    }
    a.ask("dndget", json!({}), |a, r| {
        a.sys.dnd = r.ok().and_then(|v| v.as_bool());
        hush_now(a)
    });
}
fn hush_now(a: &mut App) {
    flip(a, "dnd");
    if let Some(on) = a.sys.dnd {
        island::hush(a, on);
    }
    a.dirty();
}
/// Do not disturb and Night light: at once here, then as Windows says. Where Windows doesn't offer them, its own page opens
pub fn flip(a: &mut App, k: &'static str) {
    let Some(was) = *flag(a, k) else {
        a.open(if k == "dnd" { "ms-settings:notifications" } else { "ms-settings:nightlight" });
        pop::hide(a);
        return panel::close(a, "Windows settings");
    };
    *flag(a, k) = Some(!was);
    a.sys.touch(k);
    a.ask(if k == "dnd" { "dndset" } else { "nightset" }, json!({ "on": !was }), move |a, r| {
        if *flag(a, k) == Some(!was) {
            *flag(a, k) = Some(r.ok().and_then(|v| v.as_bool()).unwrap_or(was));
            a.sys.touch(k);
            a.dirty();
        }
    });
}

// ---------------------------------------------------------------- Wi-Fi
fn value(l: &str, keys: &[&str]) -> Option<String> {
    let (k, v) = l.split_once(':')?;
    let k = k.trim().to_lowercase();
    keys.iter().any(|x| k.starts_with(x)).then(|| v.trim().to_string())
}
fn ssid() -> String {
    let s = sys::run("netsh", &["wlan", "show", "interfaces"]).unwrap_or_default();
    let v = s.lines().find_map(|l| value(l, &["ssid"])).unwrap_or_default();
    v
}
fn networks(list: &str, saved: &str) -> Vec<Net> {
    let known: Vec<String> = saved.lines().filter_map(|l| l.split_once(" : ").map(|x| x.1.trim().to_string())).collect();
    let mut out: Vec<Net> = Vec::new();
    let mut cur: Option<Net> = None;
    let mut push = |n: Option<Net>| {
        let Some(n) = n.filter(|n| !n.ssid.is_empty()) else { return };
        match out.iter_mut().find(|o| o.ssid == n.ssid) {
            Some(o) => o.signal = o.signal.max(n.signal),
            None => out.push(n),
        }
    };
    for l in list.lines() {
        if l.trim_start().starts_with("SSID ") {
            push(cur.take());
            let ssid = l.split_once(':').map_or("", |x| x.1).trim().to_string();
            cur = Some(Net { saved: known.contains(&ssid), ssid, signal: 0.0, open: false });
        } else if let Some(n) = &mut cur {
            if let Some(v) = value(l, &["authentication", "autenticazione"]) {
                n.open = matches!(v.to_lowercase().as_str(), "open" | "aperta");
            } else if let Some(v) = value(l, &["signal", "segnale"]) {
                n.signal = n.signal.max(v.trim_end_matches('%').trim().parse().unwrap_or(0.0));
            }
        }
    }
    push(cur);
    out.sort_by(|a, b| b.signal.total_cmp(&a.signal));
    out
}
pub fn wifi(a: &mut App) {
    a.job(
        || {
            let l = sys::run("netsh", &["wlan", "show", "networks", "mode=bssid"]).unwrap_or_default();
            (networks(&l, &sys::run("netsh", &["wlan", "show", "profiles"]).unwrap_or_default()), ssid())
        },
        |a, (n, s)| {
            a.sys.nets = Some(n);
            a.sys.ssid = s;
            a.sys.joining.clear();
            a.dirty();
        },
    );
}
pub fn join(a: &mut App, n: &Net) {
    if !n.saved {
        a.open("ms-settings:network-wifi"); // new networks ask Windows for the password
        pop::hide(a);
        return panel::close(a, "Windows settings");
    }
    a.sys.joining = n.ssid.clone();
    if !a.bench {
        let arg = format!("name={}", n.ssid);
        a.job(move || sys::run("netsh", &["wlan", "connect", &arg]), |_, _| {});
    }
    a.after(3500.0, wifi);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn networks_nearby() {
        let l = "Nome interfaccia : Wi-Fi\r\n\r\nSSID 1 : Casa\r\n    Autenticazione          : WPA2-Personal\r\n    BSSID 1                 : aa:bb\r\n         Segnale            : 40%\r\n    BSSID 2 : cc\r\n         Segnale            : 82%\r\n\r\nSSID 2 : Bar\r\n    Authentication : Open\r\n         Signal             : 90%\r\n";
        let n = networks(l, "    Tutti i profili utente    : Casa\r\n");
        assert_eq!(n, vec![Net { ssid: "Bar".into(), signal: 90.0, open: true, saved: false }, Net { ssid: "Casa".into(), signal: 82.0, open: false, saved: true }]);
    }
}
