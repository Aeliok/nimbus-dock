//! Everything that happens away from the interface: the helper, jobs in the background, timers. Their results come back to
//! the interface's thread as things to run on the dock's state.
use crate::app::App;
use crate::sys::log;
use serde_json::{json, Value};
use std::any::Any;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub enum Msg {
    Event(String, Value),
    Reply(u64, Result<Value, String>),
    Done(u64, Box<dyn Any + Send>),
    /// the helper of that number is gone
    Gone(u32, String),
    /// a line for the tests
    Line(String),
    Quit,
}
pub const WM_WAKE: u32 = WM_APP + 7;

/// how other threads reach the interface
#[derive(Clone)]
pub struct Post {
    tx: Sender<Msg>,
    hwnd: isize,
}
impl Post {
    pub fn send(&self, m: Msg) {
        if self.tx.send(m).is_ok() {
            unsafe {
                let _ = PostMessageW(Some(HWND(self.hwnd as _)), WM_WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

type Job = Box<dyn FnOnce() + Send>;
type OnReply = Box<dyn FnOnce(&mut App, Result<Value, String>)>;
type OnDone = Box<dyn FnOnce(&mut App, Box<dyn Any + Send>)>;
type OnTime = Box<dyn FnMut(&mut App)>;

struct Timer {
    id: u64,
    due: f64,
    every: Option<f64>,
    go: Option<OnTime>,
}
struct Running {
    child: Child,
    input: ChildStdin,
}

pub struct Work {
    pub post: Post,
    pub rx: Receiver<Msg>,
    seq: u64,
    replies: HashMap<u64, (OnReply, f64)>,
    jobs: HashMap<u64, OnDone>,
    pool: Sender<Job>,
    helper: Option<Running>,
    helper_no: u32,
    helper_wait: f64,
    pub helper_exe: std::path::PathBuf,
    pub helper_args: Vec<String>,
    timers: Vec<Timer>,
    clock: std::time::Instant,
}
impl Work {
    pub fn new(hwnd: HWND) -> Work {
        let (tx, rx) = channel();
        let (pool, jobs) = channel::<Job>();
        let jobs = Arc::new(Mutex::new(jobs));
        for _ in 0..4 {
            let jobs = jobs.clone();
            std::thread::spawn(move || {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                }
                loop {
                    let j = jobs.lock().unwrap().recv();
                    match j {
                        Ok(j) => j(),
                        Err(_) => return,
                    }
                }
            });
        }
        Work {
            post: Post { tx, hwnd: hwnd.0 as isize },
            rx,
            seq: 0,
            replies: HashMap::new(),
            jobs: HashMap::new(),
            pool,
            helper: None,
            helper_no: 0,
            helper_wait: 1500.0,
            helper_exe: Default::default(),
            helper_args: Vec::new(),
            timers: Vec::new(),
            clock: std::time::Instant::now(),
        }
    }
    pub fn window(&self) -> HWND {
        HWND(self.post.hwnd as _)
    }
    pub fn now(&self) -> f64 {
        self.clock.elapsed().as_secs_f64() * 1000.0
    }

    // ------------------------------------------------------------ the helper
    pub fn start_helper(&mut self) {
        self.helper_no += 1;
        let no = self.helper_no;
        log("starting helper");
        // in a group of its own and out of ours: otherwise Windows ends it together with a crashed Nimbus, before it can
        // put the taskbar and the banners back
        const FLAGS: u32 = 0x0800_0000 | 0x0000_0200; // no window, new group
        let mut c = Command::new(&self.helper_exe);
        c.args(&self.helper_args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(FLAGS);
        let mut child = match c.spawn() {
            Ok(c) => c,
            Err(e) => return self.post.send(Msg::Gone(no, format!("not started: {e}"))),
        };
        let (input, out, err) = (child.stdin.take().unwrap(), child.stdout.take().unwrap(), child.stderr.take().unwrap());
        self.helper = Some(Running { child, input });
        let post = self.post.clone();
        std::thread::spawn(move || {
            for l in BufReader::new(out).split(b'\n') {
                let Ok(l) = l else { break };
                let Ok(mut m) = serde_json::from_slice::<Value>(&l) else { continue };
                if let Some(e) = m["event"].as_str() {
                    let e = e.to_string();
                    post.send(Msg::Event(e, m["data"].take()));
                } else if let Some(id) = m["id"].as_u64() {
                    post.send(Msg::Reply(id, if m["ok"] == true { Ok(m["data"].take()) } else { Err(m["error"].as_str().unwrap_or("?").into()) }));
                }
            }
            post.send(Msg::Gone(no, "exited".into()));
        });
        std::thread::spawn(move || {
            for l in BufReader::new(err).lines().map_while(Result::ok) {
                log(&format!("helper: {}", l.trim()));
            }
        });
    }
    pub fn helper_running(&self) -> bool {
        self.helper.is_some()
    }
    /// its end is noticed like any other, and a new one is started
    pub fn kill_helper(&mut self) {
        if let Some(h) = &mut self.helper {
            let _ = h.child.kill();
        }
    }
    /// what was waiting for an answer; `None` when an old helper's end is old news
    pub fn helper_gone(&mut self, no: u32, why: &str) -> Option<(Vec<OnReply>, f64)> {
        if no != self.helper_no {
            return None;
        }
        log(&format!("helper {why}"));
        if let Some(mut h) = self.helper.take() {
            let _ = h.child.wait();
        }
        let wait = self.helper_wait; // longer after every failure in a row
        self.helper_wait = (wait * 2.0).min(60000.0);
        Some((self.replies.drain().map(|r| r.1 .0).collect(), wait))
    }
    fn write(&mut self, v: Value) -> bool {
        let Some(h) = &mut self.helper else { return false };
        let mut s = v.to_string();
        s.push('\n');
        h.input.write_all(s.as_bytes()).and_then(|_| h.input.flush()).is_ok()
    }
    pub fn tell(&mut self, cmd: &str, args: Value) {
        self.write(json!({ "id": 0, "cmd": cmd, "args": args }));
    }
    pub fn ask(&mut self, cmd: &str, args: Value, then: OnReply) {
        self.seq += 1;
        let id = self.seq;
        let ok = self.write(json!({ "id": id, "cmd": cmd, "args": args }));
        let late = self.now() + 15000.0;
        self.replies.insert(id, (then, late));
        if !ok {
            self.post.send(Msg::Reply(id, Err("helper not running".into())));
        }
    }
    pub fn reply(&mut self, id: u64) -> Option<OnReply> {
        self.helper_wait = 1500.0;
        self.replies.remove(&id).map(|r| r.0)
    }
    /// its input closed, the helper puts everything back as it was and leaves
    pub fn stop_helper(&mut self) {
        self.helper_no += 1;
        self.tell("appbarRemove", json!({}));
        if let Some(h) = self.helper.take() {
            drop(h.input);
        }
    }

    // ------------------------------------------------------------ jobs
    pub fn job<T: Send + 'static>(&mut self, f: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&mut App, T) + 'static) {
        self.seq += 1;
        let id = self.seq;
        self.jobs.insert(
            id,
            Box::new(move |a, v| {
                if let Ok(v) = v.downcast::<T>() {
                    then(a, *v);
                }
            }),
        );
        let post = self.post.clone();
        let _ = self.pool.send(Box::new(move || post.send(Msg::Done(id, Box::new(f())))));
    }
    pub fn done(&mut self, id: u64) -> Option<OnDone> {
        self.jobs.remove(&id)
    }

    // ------------------------------------------------------------ timers
    pub fn after(&mut self, ms: f64, f: impl FnOnce(&mut App) + 'static) -> u64 {
        let mut f = Some(f);
        self.timer(ms, None, Box::new(move |a| {
            if let Some(f) = f.take() {
                f(a)
            }
        }))
    }
    pub fn every(&mut self, ms: f64, f: impl FnMut(&mut App) + 'static) -> u64 {
        self.timer(ms, Some(ms), Box::new(f))
    }
    fn timer(&mut self, ms: f64, every: Option<f64>, go: OnTime) -> u64 {
        self.seq += 1;
        let due = self.now() + ms;
        self.timers.push(Timer { id: self.seq, due, every, go: Some(go) });
        self.seq
    }
    pub fn cancel(&mut self, id: &mut u64) {
        if *id != 0 {
            self.timers.retain(|t| t.id != *id);
            *id = 0;
        }
    }
    /// ms until the next one
    pub fn next_timer(&self) -> f64 {
        let n = self.now();
        self.timers.iter().map(|t| t.due - n).fold(60000.0, f64::min).max(0.0)
    }
    fn due(&mut self) -> Option<(u64, OnTime)> {
        let n = self.now();
        let i = self.timers.iter().enumerate().filter(|(_, t)| t.due <= n && t.go.is_some()).min_by(|a, b| a.1.due.total_cmp(&b.1.due))?.0;
        let t = &mut self.timers[i];
        match t.every {
            Some(e) => {
                t.due = n + e;
                Some((t.id, t.go.take()?))
            }
            None => Some((0, self.timers.remove(i).go?)),
        }
    }
    fn give_back(&mut self, id: u64, go: OnTime) {
        if let Some(t) = self.timers.iter_mut().find(|t| t.id == id) {
            t.go = Some(go);
        }
    }
    /// questions the helper never answered
    fn late(&mut self) -> Vec<OnReply> {
        let n = self.now();
        let ids: Vec<u64> = self.replies.iter().filter(|r| r.1 .1 < n).map(|r| *r.0).collect();
        ids.iter().filter_map(|i| self.replies.remove(i)).map(|r| r.0).collect()
    }
}

impl App {
    pub fn ask(&mut self, cmd: &str, args: Value, then: impl FnOnce(&mut App, Result<Value, String>) + 'static) {
        if self.held_back(cmd, &args) {
            self.after(0.0, |a| then(a, Ok(Value::Null)));
            return;
        }
        self.work.ask(cmd, args, Box::new(then));
    }
    pub fn tell(&mut self, cmd: &str, args: Value) {
        if !self.held_back(cmd, &args) {
            self.work.tell(cmd, args);
        }
    }
    /// the checks may only read: whatever would change something on the PC is written down instead
    fn held_back(&mut self, cmd: &str, args: &Value) -> bool {
        const READS: [&str; 34] = [
            "micget", "btdevices", "updates",
            "switch", "init", "taskbar", "appbar", "appbarRemove", "osd", "dockzone", "minrects", "hotkeys", "safe", "fly", "banners", "ping", "clickwatch", "meter", "desktops", "btbattery", "findfiles", "assoc", "stats",
            "brightget", "wallget", "icon", "startapps", "volget", "outputs", "sessions", "radios", "themeget", "dndget", "nightget",
        ];
        let act = self.bench && cmd != "notifs" && cmd != "tasks" && !READS.contains(&cmd);
        if act {
            self.did(&format!("{cmd} {args}"));
        }
        act
    }
    pub fn did(&mut self, what: &str) {
        self.did.push(what.into());
    }
    /// a file, a folder, an address, a page of Windows Settings, an app
    pub fn open(&mut self, what: &str) {
        if self.bench {
            return self.did(&format!("open {what}"));
        }
        let w = what.to_string();
        self.job(move || crate::sys::open(&w), |_, _| {});
    }
    pub fn reveal(&mut self, path: &str) {
        if self.bench {
            return self.did(&format!("reveal {path}"));
        }
        let p = path.to_string();
        self.job(move || crate::sys::show_in_folder(&p), |_, _| {});
    }
    /// a program with some arguments
    pub fn launch(&mut self, exe: &str, args: &[&str]) {
        if self.bench {
            return self.did(&format!("launch {exe} {}", args.join(" ")));
        }
        let (e, v) = (exe.to_string(), args.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        self.job(move || crate::sys::launch(&e, &v), |_, _| {});
    }
    pub fn open_admin(&mut self, what: &str) {
        if self.bench {
            return self.did(&format!("admin {what}"));
        }
        let w = what.to_string();
        self.job(move || crate::sys::open_admin(&w), |_, _| {});
    }
    pub fn open_with(&mut self, app: &str, files: Vec<String>) {
        if self.bench {
            return self.did(&format!("with {app}: {}", files.join("|")));
        }
        let w = app.to_string();
        self.job(move || crate::sys::open_with(&w, &files), |_, _| {});
    }
    /// a command of Windows, without its window
    pub fn exec(&mut self, exe: &str, args: &[&str]) {
        if self.bench {
            return self.did(&format!("exec {exe} {}", args.join(" ")));
        }
        let (e, v) = (exe.to_string(), args.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        self.job(move || crate::sys::run(&e, &v.iter().map(String::as_str).collect::<Vec<_>>()).is_some(), move |_, ok| {
            if !ok {
                log("a command of Windows failed");
            }
        });
    }
    /// closes and starts again
    pub fn restart(&mut self) {
        if self.bench {
            return self.did("restart");
        }
        let me = std::env::current_exe().unwrap_or_default();
        crate::sys::launch(&me.to_string_lossy(), &["--wait".into()]);
        self.quit = true;
    }
    pub fn job<T: Send + 'static>(&mut self, f: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&mut App, T) + 'static) {
        self.work.job(f, then);
    }
    pub fn after(&mut self, ms: f64, f: impl FnOnce(&mut App) + 'static) -> u64 {
        self.work.after(ms, f)
    }
    pub fn run_timers(&mut self) {
        for _ in 0..64 {
            let Some((id, mut go)) = self.work.due() else { break };
            go(self);
            if id != 0 {
                self.work.give_back(id, go);
            }
        }
        for r in self.work.late() {
            r(self, Err("no answer".into()));
        }
    }
    /// Sends a value that changes quickly (a slider being dragged): the first at once, then only the newest one as soon as
    /// the previous has arrived. It keeps up with the hand without ever piling up.
    pub fn send_latest(&mut self, key: &str, cmd: &str, args: Value) {
        if let Some(next) = self.sending.get_mut(key) {
            *next = Some((cmd.to_string(), args));
            return;
        }
        self.sending.insert(key.into(), None);
        let key = key.to_string();
        self.ask(cmd, args, move |a, _| {
            if let Some(Some((cmd, args))) = a.sending.remove(&key) {
                a.send_latest(&key, &cmd, args);
            }
        });
    }
}
