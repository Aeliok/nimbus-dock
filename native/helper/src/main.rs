//! NimbusHelper — Nimbus's native integration with Windows. Protocol: JSON lines over stdin/stdout.
//!   command  {id, cmd, args}     reply {id, ok, data | error}
//!   event    {event, data}       (media, windows, tray, fullscreen, covered, startkey, appkey, winkey, clip, desktops…)
//! When Nimbus exits (stdin closed) it always restores the Windows taskbar and notification banners.
#![windows_subsystem = "windows"]

mod apps;
mod audio;
mod com;
mod explorer;
mod fly;
mod icons;
mod live;
mod media;
mod quiet;
mod shell;
mod switch;
mod sys;
mod taskbar;
mod tray;
mod watch;
mod win;

use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;
use windows_sys::Win32::System::Threading::*;

pub type Res<T> = Result<T, String>;
pub fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}
/// a lock that stays usable even if a thread died while holding it
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------- output
// Everything goes out through one thread: if Nimbus is stuck and its pipe is full, the keyboard hook never waits for it.
enum Line {
    Out(String),
    Err(String),
    Flush(Sender<()>),
}
static OUT: OnceLock<Sender<Line>> = OnceLock::new();
fn start_output() {
    let (tx, rx) = channel();
    let _ = OUT.set(tx);
    std::thread::spawn(move || {
        for l in rx {
            match l {
                Line::Out(s) => {
                    let mut o = std::io::stdout().lock();
                    let _ = o.write_all(s.as_bytes()).and_then(|_| o.write_all(b"\n")).and_then(|_| o.flush());
                }
                Line::Err(s) => {
                    let _ = std::io::stderr().lock().write_all(format!("{s}\n").as_bytes());
                }
                Line::Flush(done) => {
                    let _ = done.send(());
                }
            }
        }
    });
}
fn put(l: Line) {
    if let Some(tx) = OUT.get() {
        let _ = tx.send(l);
    }
}
pub fn log(s: impl Into<String>) {
    put(Line::Err(s.into()));
}
pub fn event(name: &str, data: Value) {
    put(Line::Out(json!({ "event": name, "data": data }).to_string()));
}

// ---------------------------------------------------------------- command arguments
pub struct Args<'a>(&'a Value);
fn to_i64(v: &Value) -> i64 {
    v.as_i64().or_else(|| v.as_f64().map(|f| f.round_ties_even() as i64)).or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(0)
}
impl Args<'_> {
    pub fn s(&self, k: &str) -> String {
        match &self.0[k] {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            v => v.to_string(),
        }
    }
    pub fn l(&self, k: &str) -> i64 {
        to_i64(&self.0[k])
    }
    pub fn i(&self, k: &str) -> i32 {
        self.l(k) as i32
    }
    pub fn b(&self, k: &str) -> bool {
        self.0[k].as_bool().unwrap_or(false)
    }
    pub fn f(&self, k: &str) -> f64 {
        self.0[k].as_f64().unwrap_or(0.0)
    }
    pub fn pairs(&self, k: &str) -> Vec<(String, String)> {
        self.0[k].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect()).unwrap_or_default()
    }
    pub fn arr(&self, k: &str) -> Vec<i64> {
        self.0[k].as_array().map(|a| a.iter().map(to_i64).collect()).unwrap_or_default()
    }
}

// lanes (see main): window and keyboard actions that don't touch shared COM objects, and jobs that can take seconds
const FAST: &[&str] = &["clickwatch", "osd", "meter", "winsnap", "dockzone", "minrects", "keys", "winact", "winclose", "focus", "refocus", "hotkeys", "peek", "trayclick", "desktopnew", "safe", "fly", "switch", "switched"];
const SLOW: &[&str] = &["startapps", "findfiles", "assoc", "icon", "notifs", "learn", "answers", "tasks", "runtask", "updates", "btdevices", "btconnect", "btbattery", "emptybin", "wallget", "wallset", "stats"];

fn run(msg: Value) {
    let reply = match dispatch(msg["cmd"].as_str().unwrap_or(""), &Args(&msg["args"])) {
        Ok(data) => json!({ "id": msg["id"], "ok": true, "data": data }),
        Err(e) => json!({ "id": msg["id"], "ok": false, "error": e }),
    };
    put(Line::Out(reply.to_string()));
}

/// started with --beside: a second helper next to the one in use, for trying things out. It looks and answers, and never takes
/// Windows' tray, keys, taskbar or banners from the other one
static BESIDE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
const NOT_BESIDE: &[&str] = &["init", "taskbar", "sleep", "sessionend", "appbar", "appbarRemove", "osd", "minrects", "hotkeys", "safe", "fly", "banners", "learn", "switch", "switched"];

fn dispatch(cmd: &str, a: &Args) -> Res<Value> {
    if BESIDE.load(SeqCst) && NOT_BESIDE.contains(&cmd) {
        return Ok(Value::Null);
    }
    let done = Ok(Value::Bool(true));
    match cmd {
        "init" => {
            shell::SELF.store(a.l("hwnd"), SeqCst);
            win::set_self_exe(&a.s("exe"));
            sys::watchdog_start(a.l("pid") as u32, a.s("exe"));
            done
        }
        "taskbar" => {
            if a.b("show") { taskbar::show() } else { taskbar::hide() }
            Ok(json!(taskbar::report()))
        }
        "sleep" => { sys::sleep(); done }
        "sessionend" => { taskbar::SESSION_ENDING.store(a.b("on"), SeqCst); done }
        "appbar" => Ok(shell::appbar(a.i("left"), a.i("right"), a.i("edge"), a.i("height"), a.b("top"))),
        "appbarRemove" => { shell::appbar_remove(); done }
        "clickwatch" => { watch::CLICKS.store(a.b("on"), SeqCst); done }
        "osd" => { live::OSD.store(a.b("on"), SeqCst); done }
        "meter" => { live::METER.store(a.b("on"), SeqCst); done }
        "winsnap" => { live::snap(a.l("hwnd"), &a.s("where")); done }
        "dockzone" => { *lock(&watch::ZONE) = Some(([a.i("edge"), a.i("left"), a.i("right")], a.b("top"))); done }
        "minrects" => { shell::set_min_rects(&a.arr("hw"), &a.arr("r"), &a.arr("d")); done }
        "keys" => { win::keys(&a.arr("vks").iter().map(|&x| x as u8).collect::<Vec<_>>()); done }
        "winact" => {
            // with Peek on, the window it shows comes to the front first and Peek ends after: the other windows fade back
            // in behind it instead of flashing up before the switch. If ending Peek took the focus away, it's given back.
            let (peeked, hw) = (sys::PEEK.load(SeqCst), a.l("hwnd"));
            win::activate(hw, a.b("toggle"));
            if peeked {
                sys::peek(0, false, 0);
                std::thread::sleep(Duration::from_millis(60));
                if win::foreground() != hw && fly::state(hw).is_none() { win::force_foreground(hw); }
            }
            done
        }
        "winclose" => { for h in a.arr("hwnds") { win::close(h); } done }
        "focus" => { win::force_foreground(a.l("hwnd")); done }
        "refocus" => { win::refocus(); done }
        "hotkeys" => { shell::HOTKEYS_ON.store(a.b("on"), SeqCst); done }
        "switch" => {
            switch::ON.store(a.b("on"), SeqCst);
            if !a.b("on") { switch::done() }
            done
        }
        "switched" => { switch::done(); done }
        // applied by the shell thread within 2 s
        "safe" => { shell::KBHOOK_ON.store(a.b("kb"), SeqCst); explorer::ENABLED.store(a.b("explorer"), SeqCst); done }
        "fly" => { fly::set(a.b("on")); done }
        "peek" => { sys::peek(a.l("hwnd"), a.b("on"), a.l("keep")); done }
        "desktops" => Ok(sys::desktops()),
        "desktopgo" => { sys::desktop_go(a.l("index")); done }
        "desktopnew" => { win::keys(&[0x11, 0x5B, 0x44]); done }
        "btbattery" => Ok(sys::bt_battery()),
        "findfiles" => Ok(com::find_files(&a.s("q"))),
        "assoc" => Ok(sys::assoc(&a.s("exts"))),
        "emptybin" => { sys::empty_bin(); done }
        "stats" => Ok(sys::stats()),
        "brightget" => Ok(com::brightness()),
        "brightset" => { com::set_brightness(a.l("v"))?; done }
        "wallget" => Ok(json!(sys::wallpaper())),
        "wallset" => { sys::set_wallpaper(&a.s("path")); done }
        "icon" => icons::best(&a.s("path"), a.i("size")).map(|v| json!(v)),
        "startapps" => com::start_apps(),
        "trayclick" => { tray::click(&a.s("id"), &a.s("button")); done }
        "media" => media::action(&a.s("action"), a.f("value")).map(Value::Bool),
        "volget" => { let (v, m) = audio::state()?; Ok(json!({ "vol": (v * 100.0).round_ties_even() as i64, "mute": m })) }
        "volset" => { audio::set_volume(a.l("v") as f32 / 100.0)?; done }
        "mute" => { audio::set_mute(a.b("m"))?; done }
        "outputs" => audio::outputs(),
        "setoutput" => { audio::set_default(&a.s("id"))?; done }
        "sessions" => audio::sessions(),
        "sessionvol" => { audio::session_volume(a.l("pid") as u32, a.l("v") as f32 / 100.0)?; done }
        "sessionmute" => { audio::session_mute(a.l("pid") as u32, a.b("m"))?; done }
        "radios" => media::radios(),
        "radioset" => media::radio_set(&a.s("kind"), a.b("on")),
        "themeget" => Ok(json!(sys::dark())),
        "themeset" => { sys::set_dark(a.b("dark"))?; done }
        "dndget" => quiet::dnd().map(Value::Bool),
        "dndset" => { quiet::set_dnd(a.b("on"))?; quiet::dnd().map(Value::Bool) }
        "nightget" => quiet::night().map(Value::Bool),
        "nightset" => { quiet::set_night(a.b("on"))?; quiet::night().map(Value::Bool) }
        "notifs" => Ok(sys::notifs(60)),
        // is Windows showing this one by itself?
        "learn" => { let left = apps::learn(&a.s("app"), &a.s("xml")); sys::banners_left(); Ok(json!({ "left": left, "answers": apps::can_answer(&a.s("app")) })) }
        "answers" => Ok(json!(apps::can_answer(&a.s("app")))),
        "answer" => { apps::answer(a.s("app"), a.s("args"), a.pairs("typed"))?; done }
        "tasks" => Ok(apps::tasks(&a.s("path"), &a.s("exe"), a.l("hwnd"))),
        "runtask" => { apps::run_task(&a.s("path"), &a.s("args"), &a.s("dir"))?; done }
        "micmute" => { audio::mute_mic(a.b("m"))?; event("listening", apps::listening()); done }
        "micget" => Ok(audio::mic_muted().map_or(Value::Null, |m| json!(m))),
        "btdevices" => audio::bt_devices(),
        "btconnect" => { audio::bt_connect(&a.s("name"), a.b("on"))?; done }
        "updates" => Ok(json!(com::updates_waiting())),
        "updateand" => { sys::update_and(a.b("restart"))?; done }
        "banners" => { if a.b("off") { sys::banners_off() } else { sys::banners_restore() } done }
        _ => Err(format!("unknown command: {cmd}")),
    }
}

fn main() {
    unsafe {
        // real pixels on every screen, whatever its scale: Nimbus sends and expects them
        windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // a little ahead of ordinary programs: the dock keeps answering when a game takes every core
        SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS);
    }
    // at sign-in Windows starts this first: it opens Nimbus and keeps the taskbar from ever showing meanwhile
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|a| a == "--signin") {
        taskbar::signin(args.get(2).map_or("", |s| s));
        return;
    }
    start_output();
    com::init_mta(); // threads that don't ask for anything else share this apartment
    let beside = args.get(1).is_some_and(|a| a == "--beside");
    BESIDE.store(beside, SeqCst);
    if !beside {
        shell::start();
        switch::start();
        fly::start();
    }
    watch::start();
    media::start();
    // three lanes, each in order: what the user is waiting for right now (switching windows, keys) never queues behind
    // a slow job (listing Start's apps, reading notifications, Bluetooth batteries)
    let fast = com::StaQueue::new(THREAD_PRIORITY_ABOVE_NORMAL);
    let main = com::StaQueue::new(THREAD_PRIORITY_NORMAL);
    let slow = com::StaQueue::new(THREAD_PRIORITY_BELOW_NORMAL);
    let mut input = std::io::stdin().lock();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match input.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let Ok(msg) = serde_json::from_slice::<Value>(&buf) else { continue };
        let cmd = msg["cmd"].as_str().unwrap_or("").to_string();
        if cmd == "ping" {
            sys::ping(); // answered here, never queued behind other commands
            // only if the windows are still being watched: that is what the dock can't do without
            if watch::ALIVE.swap(false, SeqCst) {
                event("pong", Value::Null);
            }
            continue;
        }
        if cmd == "init" && !beside {
            let a = Args(&msg["args"]);
            sys::nimbus_is(a.l("pid") as u32, a.s("exe")); // at once: it may not live until its turn comes
        }
        let lane = if FAST.contains(&cmd.as_str()) { &fast } else if SLOW.contains(&cmd.as_str()) { &slow } else { &main };
        lane.post(move || run(msg));
    }
    if beside {
        std::process::exit(0);
    }
    // Nimbus closed (even after a crash): everything goes back to how it was
    fly::set(false);
    sys::banners_restore();
    taskbar::show();
    shell::appbar_remove();
    sys::watchdog_relaunch();
    let (tx, rx) = channel();
    put(Line::Flush(tx));
    let _ = rx.recv_timeout(Duration::from_millis(300));
    std::process::exit(0);
}
