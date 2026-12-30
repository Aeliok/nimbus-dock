//! The small islands: each button of the bar grows one of its own, there where it is, with what one needs most of that section.
//! The arrows open the whole section in the same place.
use crate::app::App;
use crate::color::*;
use crate::kit::*;
use crate::sys::{cap, memory, stem, uptime};
use crate::theme::Theme;
use crate::ui::*;
use crate::*;
use serde_json::json;
use std::collections::HashMap;

const W: f32 = 324.0;
/// how many programs are listed
const TOP: usize = 5;
/// a program: all its processes together
#[derive(Clone, Default, Debug)]
pub struct Use {
    name: String,
    exe: String,
    cpu: f32,
    mem: f64,
}
/// for each process, when it was born and the time it has used
type Spent = HashMap<u32, (i64, u64)>;
#[derive(Default)]
pub struct Cards {
    asked: HashMap<&'static str, f64>,
    line: Vec<f32>,
    spent: Spent,
    at: f64,
    busy: bool,
    by_cpu: Option<Vec<Use>>,
    by_mem: Option<Vec<Use>>,
}
/// the buttons that have an island: a press there is theirs
pub fn button(k: &str) -> bool {
    matches!(k, "net" | "quick" | "bat" | "notif" | "clock" | "powerBtn" | "live:timer" | "live:watch" | "live:event") || k.starts_with("val:")
}

// ---------------------------------------------------------------- what they show
pub fn opened(a: &mut App, what: &str) {
    let now = a.now();
    let c = &mut a.pop.cards;
    c.asked.clear();
    if c.at == 0.0 || now - c.at > 10000.0 {
        (c.by_cpu, c.by_mem) = (None, None);
        c.line = vec![0.0; sysctl::HIST];
    }
    (c.spent, c.at) = (Default::default(), 0.0);
    match what {
        "net" => {
            a.sys.nets = None;
            sysctl::wifi(a)
        }
        "vol" => sysctl::outputs(a),
        "notifs" => {
            notes::seen(a);
            sysctl::ask_flip(a, "dnd")
        }
        "power" => sysctl::updates(a),
        _ => {}
    }
    tick(a);
}
pub fn tick(a: &mut App) {
    if a.pop.card().is_empty() {
        return;
    }
    let (now, what) = (a.now(), a.pop.card().to_string());
    let due = |a: &mut App, k: &'static str, ms: f64| {
        let ok = a.pop.cards.asked.get(k).is_none_or(|t| now - t >= ms - 50.0);
        if ok {
            a.pop.cards.asked.insert(k, now);
        }
        ok
    };
    match what.as_str() {
        "cpu" | "ram" => {
            if due(a, "line", 1000.0) {
                let v = a.d.load.cpu.unwrap_or(0.0);
                a.pop.cards.line.remove(0);
                a.pop.cards.line.push(v);
                a.dirty();
            }
            if due(a, "use", 2000.0) {
                measure(a);
                if a.pop.cards.at == 0.0 {
                    a.after(500.0, measure); // the processor needs two readings
                }
            }
        }
        "net" | "vol" | "bat" => {
            if what == "net" && due(a, "stats", 1000.0) {
                sysctl::stats(a);
            }
            if what == "vol" && due(a, "mixer", 2000.0) {
                sysctl::sessions(a);
            }
            if due(a, "controls", 4000.0) {
                sysctl::poll(a);
            }
        }
        "weather" => {
            if due(a, "weather", 60000.0) {
                weather::load(a, false);
            }
        }
        "clock" => a.dirty(),
        _ => {}
    }
}
fn measure(a: &mut App) {
    if a.pop.cards.busy || !matches!(a.pop.card(), "cpu" | "ram") {
        return;
    }
    let now = a.now();
    let c = &mut a.pop.cards;
    c.busy = true;
    let was = std::mem::take(&mut c.spent);
    a.job(
        move || {
            let t = std::time::Instant::now();
            let all = processes();
            let spent: Spent = all.iter().map(|p| (p.pid, (p.born, p.spent))).collect();
            (t.elapsed().as_secs_f64() * 1000.0, all, spent, was)
        },
        move |a, (took, all, spent, was)| {
            let c = &mut a.pop.cards;
            let at = now + took;
            let (first, ms) = (was.is_empty() || c.at == 0.0, at - c.at);
            (c.busy, c.at, c.spent) = (false, at, spent);
            let l = together(&all, &was, ms);
            let top = |key: fn(&Use) -> f64| {
                let mut v = l.clone();
                v.sort_by(|a, b| key(&b.0).total_cmp(&key(&a.0)));
                v.truncate(TOP);
                v.into_iter().map(|(u, pid)| Use { exe: path_of(pid), ..u }).collect::<Vec<_>>()
            };
            c.by_mem = Some(top(|u| u.mem));
            if !first {
                c.by_cpu = Some(top(|u| u.cpu as f64));
            }
            a.dirty();
        },
    );
}
struct Process {
    pid: u32,
    name: String,
    born: i64,
    /// in units of 100 ns
    spent: u64,
    mem: u64,
}
#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn NtQuerySystemInformation(class: i32, buf: *mut u8, len: u32, need: *mut u32) -> i32;
}
/// all of them in one question, without opening any
fn processes() -> Vec<Process> {
    let mut buf: Vec<u64> = vec![0; 1 << 17];
    let size = loop {
        let mut need = 0;
        let r = unsafe { NtQuerySystemInformation(5, buf.as_mut_ptr().cast(), (buf.len() * 8) as u32, &mut need) };
        match r as u32 {
            0 => break need as usize,
            0xC000_0004 if buf.len() < 1 << 24 => buf = vec![0; buf.len() * 2],
            _ => return vec![],
        }
    };
    let (base, mut at, mut v) = (buf.as_ptr() as *const u8, 0usize, Vec::new());
    while at + 88 <= size {
        // SYSTEM_PROCESS_INFORMATION on 64 bits
        unsafe {
            let p = base.add(at);
            let long = |o: usize| (p.add(o) as *const u64).read_unaligned();
            let (next, len, name) = ((p as *const u32).read_unaligned(), (p.add(56) as *const u16).read_unaligned() as usize / 2, long(64) as *const u16);
            let pid = long(80) as u32;
            if pid != 0 {
                let name = if name.is_null() { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(name, len)) };
                v.push(Process { pid, name, born: long(32) as i64, spent: long(40) + long(48), mem: long(8) });
            }
            if next == 0 {
                break;
            }
            at += next as usize;
        }
    }
    v
}
/// the processes with the same name as one program, and which of them is the largest
fn together(all: &[Process], was: &Spent, ms: f64) -> Vec<(Use, u32)> {
    let whole = ms.max(1.0) * 10000.0 * std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
    let mut by: HashMap<String, (Use, u32, u64)> = HashMap::new();
    for p in all {
        let e = by.entry(p.name.to_lowercase()).or_insert_with(|| (Use { name: cap(&stem(&p.name)), ..Default::default() }, 0, 0));
        // the number of a process that has ended may belong to another now
        let before = was.get(&p.pid).filter(|w| w.0 == p.born).map_or(p.spent, |w| w.1);
        e.0.cpu += (p.spent.saturating_sub(before) as f64 / whole * 100.0) as f32;
        e.0.mem += p.mem as f64;
        if p.mem >= e.2 {
            (e.1, e.2) = (p.pid, p.mem);
        }
    }
    by.into_values().map(|v| (v.0, v.1)).collect()
}
fn path_of(pid: u32) -> String {
    use windows::Win32::{Foundation::CloseHandle, System::Threading::*};
    let mut b = [0u16; 1024];
    let mut n = b.len() as u32;
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows::core::PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(h);
        if ok { String::from_utf16_lossy(&b[..n as usize]) } else { String::new() }
    }
}

// ---------------------------------------------------------------- how they look
fn head(t: &Theme, icon: &str, title: impl Into<String>, right: Vec<El>) -> El {
    let mut v = vec![ico(icon, 17.0).color(t.accent), text(title).size(13.5).bold().grow(1.0)];
    v.extend(right);
    row(v).gap(9.0).min_h(28.0).pad(0.0, 4.0)
}
fn link(t: &Theme, icon: &str, name: &'static str, to: &'static str) -> El {
    chip_ico(t, icon, name, "clink").click(move |a, _| home::win_page(a, to))
}
/// what else there is, and the whole section
fn foot(t: &Theme, other: Option<El>, tab: &'static str, view: &'static str) -> El {
    let more = chip_ico(t, "expand", "Show more", "cmore");
    let mut v: Vec<El> = other.into_iter().collect();
    v.push(el(Dir::Stack).h(1.0).grow(1.0));
    v.push(more.click(move |a, _| pop::expand(a, tab, view)));
    row(v).gap(6.0).pad(0.0, 2.0)
}
fn tasks(t: &Theme) -> El {
    link(t, "activity", "Task Manager", "taskmgr.exe")
}
fn size(b: f64) -> String {
    if b >= 1e9 { monitor::gb(b) } else { format!("{:.0} MB", b / 1048576.0) }
}
/// the programs that use the most: a press brings one forward, the × closes its windows as its own button would
fn uses(a: &App, z: f32, l: &Option<Vec<Use>>, says: impl Fn(&Use) -> String) -> El {
    let t = &a.ptheme;
    let high = TOP as f32 * 34.0;
    let Some(l) = l else { return empty(t, None, "Reading\u{2026}").h(high) };
    let one = |u: &Use| {
        let wins: Vec<i64> = a.d.windows.iter().filter(|w| !u.exe.is_empty() && w.exe.eq_ignore_ascii_case(&u.exe)).map(|w| w.hwnd).collect();
        let icon = if u.exe.is_empty() { row(vec![ico("cpu", 16.0)]).center().sq(20.0).color(t.dim) } else { icon_box(a, &u.exe, 20.0, z, 5.0, &notes::first(&u.name)) };
        // as the dock and the mixer call it, if they know it
        let same = |e: &str| !u.exe.is_empty() && e.eq_ignore_ascii_case(&u.exe);
        let known = a.d.bars.iter().flat_map(|b| &b.items).find(|i| i.wins.iter().any(|w| same(&w.exe))).map(|i| &i.name).or(a.sys.sessions.iter().find(|s| same(&s.exe)).map(|s| &s.name));
        let mut v = vec![icon, text(known.unwrap_or(&u.name)).size(12.0).grow(1.0), text(says(u)).size(12.0).bold().color(t.dim)];
        if wins.is_empty() {
            v.push(el(Dir::Stack).sq(20.0));
            return row(v).gap(10.0).h(34.0).pad(0.0, 6.0);
        }
        let (all, h) = (wins.clone(), wins[0]);
        v.push(row(vec![ico("x", 14.0)]).center().sq(20.0).radius(t.radius(7.0)).color(t.dim).hbg(rgb(0xff453a)).hcolor(white(1.0)).press(0.9).key(format!("usex:{}", u.name)).named(format!("Close {}", u.name)).click(move |a, _| a.tell("winclose", json!({ "hwnds": all }))));
        row(v).gap(10.0).h(34.0).pad(0.0, 6.0).radius(t.radius(9.0)).hbg(t.card_hi).key(format!("use:{}", u.name)).click(move |a, _| {
            a.tell("winact", json!({ "hwnd": h, "toggle": false }));
            pop::hide(a)
        })
    };
    col(l.iter().map(one).collect()).h(high)
}
fn processor(a: &App, z: f32) -> El {
    let (t, c) = (&a.ptheme, &a.pop.cards);
    let says = a.d.load.cpu.map_or("\u{2013}".into(), home::pct);
    let now = row(vec![big(says).w(84.0), spark(c.line.clone(), 100.0, t.sys[0]).h(44.0).grow(1.0)]).gap(10.0).pad(0.0, 4.0);
    col(vec![head(t, "cpu", "Processor", vec![sub(t, format!("On for {}", monitor::up(uptime())))]), now, uses(a, z, &c.by_cpu, |u| format!("{:.1}%", u.cpu)), foot(t, Some(tasks(t)), "monitor", "")])
}
fn ram(a: &App, z: f32) -> El {
    let (t, c, (used, all)) = (&a.ptheme, &a.pop.cards, memory());
    let k = (used / all.max(1.0)) as f32;
    let now = col(vec![row(vec![big(monitor::gb(used)).grow(1.0), sub(t, format!("{:.0}% of {}", k * 100.0, monitor::gb(all)))]), meter(t, "cram", k, 8.0, t.sys[2])]).gap(7.0).pad(0.0, 4.0);
    col(vec![head(t, "ram", "Memory", vec![]), now, uses(a, z, &c.by_mem, |u| size(u.mem)), foot(t, Some(tasks(t)), "monitor", "")])
}
fn volume(a: &App, z: f32) -> El {
    let (t, s) = (&a.ptheme, &a.sys);
    let v = s.vol;
    let turn = |a: &mut App, v: f32| {
        if a.sys.mute {
            sysctl::set_mute(a, false);
        }
        sysctl::set_volume(a, v)
    };
    let mute = ibtn(t, if s.mute { "mute" } else { "vol" }, 18.0).bg(t.card_hi).color(if s.mute { t.red } else { t.fg }).key("cmute").named("Mute").state(s.mute).click(|a, _| {
        let m = !a.sys.mute;
        sysctl::set_mute(a, m)
    });
    let main = row(vec![mute, slider(t, "cvol", v / 100.0, false, None, move |a, v, ph| if ph != Phase::Up { turn(a, (v * 100.0).round()) }).named("Volume").opacity(if s.mute { 0.45 } else { 1.0 }), text(if s.mute { "Off".into() } else { format!("{v:.0}%") }).size(12.5).bold().end().w(38.0)])
        .gap(10.0)
        .pad(0.0, 4.0)
        .wheel(move |a, e| turn(a, (a.sys.vol + if e.delta > 0.0 { 2.0 } else { -2.0 }).clamp(0.0, 100.0)));
    let mut all = vec![head(t, "vol", "Sound", vec![]), main];
    let part = |l: &str, e: El| col(vec![lbl(t, l).mar(0.0, 0.0, 0.0, 4.0), e]).gap(6.0);
    if !s.outs.is_empty() {
        // the one in use comes first: the others may be out of sight
        let mut outs = controls::outputs_list(a);
        let n = outs.len();
        if let Some(i) = s.outs.iter().position(|o| o.2) {
            outs[..=i].rotate_right(1);
        }
        all.push(part("Play through", stack(vec![col(outs).gap(5.0).pads(0.0, if n > 3 { 9.0 } else { 0.0 }, 0.0, 0.0)]).max_h(132.0).scroll_y("couts")));
    }
    if !s.sessions.is_empty() {
        all.push(part("Apps", stack(vec![col(s.sessions.iter().map(|x| controls::app_line(a, x, z)).collect()).gap(6.0).pads(0.0, if s.sessions.len() > 3 { 9.0 } else { 0.0 }, 0.0, 0.0)]).max_h(130.0).scroll_y("cmix")));
    }
    all.extend(controls::microphone(a).map(|e| e.mar(0.0, 0.0, 0.0, 0.0)));
    if let (Some(b), None) = (s.bright, a.d.battery) {
        all.push(level(t, "cbright", "sun", b, sysctl::set_bright).pad(0.0, 4.0));
    }
    all.push(foot(t, Some(link(t, "settings", "Windows mixer", "ms-settings:apps-volume")), "controls", "audio"));
    col(all)
}
fn network(a: &App) -> El {
    let (t, s) = (&a.ptheme, &a.sys);
    let on = |v: Option<bool>| v == Some(true);
    let (rx, tx, cable) = s.stats.as_ref().map_or((0.0, 0.0, false), |x| (x.rx, x.tx, x.ethernet));
    let top = s.hist[2].iter().fold(1024.0, |m: f32, v| m.max(*v));
    let rate = |l: &str, v: f64| col(vec![sub(t, l), text(monitor::rate(v)).size(15.0).bold()]).w(84.0);
    let now = row(vec![rate("Download", rx), rate("Upload", tx), spark(s.hist[2].clone(), top, t.sys[4]).h(40.0).grow(1.0)]).gap(6.0).pad(0.0, 4.0);
    let wifi = if on(s.wifi) && !s.ssid.is_empty() { s.ssid.clone() } else { controls::onoff(s.wifi, "Not available") };
    let tiles = grid(2, vec![
        controls::tile(t, "wifi", "wifi", "Wi-Fi", wifi, on(s.wifi), None).click(|a, _| sysctl::radio(a, "wifi")),
        controls::tile(t, "bt", "bt", "Bluetooth", controls::onoff(s.bt, "Not available"), on(s.bt), None).click(|a, _| sysctl::radio(a, "bt")),
    ])
    .gap(8.0);
    let state = if cable { "Ethernet, connected" } else if !s.ssid.is_empty() { "Wi-Fi, connected" } else { "" };
    let mut all = vec![head(t, if cable { "eth" } else { "wifi" }, "Network", vec![sub(t, state)]), now, tiles];
    if on(s.wifi) {
        all.push(match &s.nets {
            None => empty(t, None, "Looking for networks\u{2026}").h(60.0),
            Some(n) if n.is_empty() => empty(t, None, "No networks found").h(60.0),
            Some(n) => stack(vec![col(n.iter().take(8).map(|n| controls::network(a, n)).collect()).gap(5.0)]).max_h(172.0).scroll_y("cnets"),
        });
    }
    all.push(foot(t, Some(link(t, "settings", "Windows settings", "ms-settings:network")), "controls", ""));
    col(all)
}
fn battery(a: &App) -> El {
    let (t, s) = (&a.ptheme, &a.sys);
    let (p, charging) = a.d.battery.unwrap_or_default();
    let mut all = vec![
        head(t, "battery", "Battery", vec![sub(t, if charging { "Plugged in" } else { "On battery" })]),
        row(vec![big(format!("{p}%")).w(70.0), meter(t, "cbat", p as f32 / 100.0, 8.0, if charging { t.green } else if p <= 20 { t.red } else { t.accent }).grow(1.0)]).gap(10.0).pad(0.0, 4.0),
    ];
    all.extend(s.bats.iter().take(3).map(|(n, p)| row(vec![ico("headphones", 16.0).color(t.dim), text(n).size(12.0).grow(1.0), text(format!("{p}%")).size(12.0).bold()]).gap(9.0).pad(0.0, 4.0)));
    if let Some(b) = s.bright {
        all.push(level(t, "cbright", "sun", b, sysctl::set_bright).pad(0.0, 4.0));
    }
    all.push(foot(t, Some(link(t, "settings", "Battery settings", "ms-settings:batterysaver")), "controls", ""));
    col(all)
}
fn bell(a: &App, z: f32) -> El {
    let (t, n) = (&a.ptheme, &a.notes.all);
    let quiet = a.sys.dnd == Some(true);
    let mut right = vec![chip(t, "Do not disturb", if quiet { Tone::Blue } else { Tone::Plain }).key("cdnd").state(quiet).click(|a, _| sysctl::flip(a, "dnd"))];
    if !n.is_empty() {
        right.push(chip(t, "Clear", Tone::Plain).key("cclear").click(|a, _| notes::clear(a)));
    }
    let list = if n.is_empty() { empty(t, Some("bell"), "You're all caught up").h(110.0) } else { stack(vec![col(n.iter().take(12).map(|n| notes::line(a, z, n)).collect()).gap(6.0)]).max_h(320.0).scroll_y("cnotes") };
    col(vec![head(t, if quiet { "belloff" } else { "bell" }, "Notifications", right), list, foot(t, Some(link(t, "settings", "Notification settings", "ms-settings:notifications")), "notifs", "")])
}
fn off(a: &App) -> El {
    let t = &a.ptheme;
    let (say, chips) = power::by_itself(a);
    let later = row(vec![col(vec![text("Shut down later").size(12.0).bold(), sub(t, say)]).grow(1.0), row(chips).gap(5.0)]).gap(8.0).pad(0.0, 4.0);
    col(vec![head(t, "power", "Power", vec![sub(t, if a.sys.updates { "Updates are ready" } else { "" })]), power::acts(a, 50.0).pad(4.0, 0.0), later, foot(t, None, "power", "")])
}
pub fn face(a: &App, i: usize, what: &str) -> El {
    let (t, z) = (&a.ptheme, a.wins[i].z);
    let e = match what {
        "cpu" => processor(a, z),
        "ram" => ram(a, z),
        "vol" => volume(a, z),
        "net" => network(a),
        "bat" => battery(a),
        "notifs" => bell(a, z),
        "power" => off(a),
        "weather" => col(vec![head(t, "pin", weather::place(a), vec![]), weather::glance(a), foot(t, None, "weather", "")]),
        _ => col(vec![calendar::glance(a), foot(t, None, "calendar", "")]),
    };
    e.gap(12.0).w(if matches!(what, "power" | "notifs") { 360.0 } else { W } + 28.0).pad(13.0, 14.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_processes_of_this_pc() {
        let all = processes();
        let me = all.iter().find(|p| p.pid == std::process::id()).expect("this one is among them");
        assert!(me.mem > 100_000 && me.name.to_lowercase().ends_with(".exe"), "{} {}", me.name, me.mem);
        assert!(path_of(me.pid).to_lowercase().ends_with(&me.name.to_lowercase()));
    }
    #[test]
    fn a_program_is_all_its_processes() {
        let p = |pid, name: &str, born, spent, mem| Process { pid, name: name.into(), born, spent, mem };
        let n = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
        // over one second (10 million units): the first used half of it, the second a quarter, the third is another with an old number
        let all = [p(1, "Fox.exe", 7, 15_000_000, 100), p(2, "fox.exe", 8, 2_500_000, 300), p(3, "fox.exe", 9, 9_000_000, 50)];
        let was = Spent::from([(1, (7, 10_000_000)), (2, (8, 0)), (3, (1, 0))]);
        let l = together(&all, &was, 1000.0);
        assert_eq!((l.len(), l[0].0.mem, l[0].1, l[0].0.name.as_str()), (1, 450.0, 2, "Fox"));
        assert!((l[0].0.cpu * n - 75.0).abs() < 0.01);
    }
}