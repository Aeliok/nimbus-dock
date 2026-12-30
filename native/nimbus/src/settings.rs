//! Settings, a page for each thing; the Windows one has Safe mode, which turns off everything Nimbus changes in Windows
use crate::app::App;
use crate::color::NONE;
use crate::kit::*;
use crate::sys::{log, log_path};
use crate::theme::Theme;
use crate::ui::*;
use crate::*;
use serde_json::{json, Value};
use windows::core::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;

#[derive(Default)]
pub struct Set {
    sec: usize,
    /// the page before, on its way out; whether the next is further down
    old: Option<std::rc::Rc<El>>,
    down: f32,
    gen: u32,
    pub power: power::Power,
    msg: &'static str,
    up: Up,
    pub updating: Option<&'static str>,
    /// the colour being chosen, as lightness, strength and hue: a grey would lose its hue
    pub own: Option<(f32, f32, f32)>,
}
#[derive(Default, Clone, PartialEq)]
enum Up {
    #[default]
    Idle,
    Checking,
    Latest,
    New(String, Option<update::File>),
    Error,
}

/// the fields show what is saved
pub fn shown(a: &mut App) {
    let (c, i) = (a.cfg.city.clone(), a.cfg.ics_urls.join(" "));
    panel::set_text(a, "city", &c);
    panel::set_text(a, "ics", &i);
    let c = a.cfg.accent_color.clone();
    panel::set_text(a, "hex", &c);
    a.set.msg = "";
    look::minis(a);
}
/// one of the pages, from outside
pub fn open(a: &mut App, win: usize, sec: usize) {
    a.set.sec = sec;
    if a.panel.open == Some(win) { panel::select(a, "settings") } else { panel::open(a, win, "settings") }
    pop::hide(a);
}
/// a colour chosen by hand
pub fn own_color(a: &mut App, hex: &str) {
    if a.set.own.is_some_and(|(l, c, h)| color::oklch(l, c, h).to_hex() != hex) {
        a.set.own = None;
    }
    panel::set_text(a, "hex", hex);
    dock::save(a, json!({ "accent": "own", "accentColor": hex, "accentPicked": true }));
}
/// a field was left: what it holds is saved
pub fn commit(a: &mut App, id: &str) {
    match id {
        "city" => {
            let c = panel::text(a, "city").trim().to_string();
            if c != a.cfg.city {
                dock::save(a, json!({ "city": c }));
                weather::load(a, true);
            }
        }
        "hex" => {
            let s = panel::text(a, "hex");
            let s = format!("#{}", s.trim().trim_start_matches('#').to_lowercase());
            if color::C::hex(&s).is_some() && s != a.cfg.accent_color {
                own_color(a, &s);
            }
            let now = a.cfg.accent_color.clone(); // what isn't a colour goes back to the one there was
            panel::set_text(a, "hex", &now);
        }
        "ics" => {
            let ok = |u: &&str| ["https://", "http://", "webcal://"].iter().any(|p| u.to_lowercase().starts_with(p));
            let v: Vec<String> = panel::text(a, "ics").split(|c: char| c.is_whitespace() || c == ',').filter(ok).map(String::from).collect();
            if v != a.cfg.ics_urls {
                dock::save(a, json!({ "icsUrls": v }));
                calendar::load(a);
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------- Windows' own dialogs
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pick {
    Folder,
    Apps,
    Import,
    Export,
}
fn ask(p: Pick) -> Result<Vec<String>> {
    unsafe {
        let d: IFileDialog = if p == Pick::Export { CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)? } else { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)? };
        let base = d.GetOptions()? | FOS_FORCEFILESYSTEM;
        d.SetOptions(match p {
            Pick::Folder => base | FOS_PICKFOLDERS,
            Pick::Apps => base | FOS_ALLOWMULTISELECT | FOS_NODEREFERENCELINKS,
            _ => base,
        })?;
        let spec = |n: PCWSTR, s: PCWSTR| [COMDLG_FILTERSPEC { pszName: n, pszSpec: s }];
        match p {
            Pick::Apps => d.SetFileTypes(&spec(w!("App"), w!("*.exe;*.lnk")))?,
            Pick::Import | Pick::Export => d.SetFileTypes(&spec(w!("JSON"), w!("*.json")))?,
            Pick::Folder => {}
        }
        if p == Pick::Export {
            d.SetFileName(w!("nimbus-settings.json"))?;
            d.SetDefaultExtension(w!("json"))?;
            let docs = sys::wide(&sys::folder("Documents"));
            if let Ok(f) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(docs.as_ptr()), None) {
                let _ = d.SetDefaultFolder(&f);
            }
        }
        d.Show(None)?;
        let name = |i: IShellItem| -> Result<String> {
            let s = i.GetDisplayName(SIGDN_FILESYSPATH)?;
            let r = s.to_string().unwrap_or_default();
            CoTaskMemFree(Some(s.0 as _));
            Ok(r)
        };
        if p != Pick::Apps {
            return Ok(vec![name(d.GetResult()?)?]);
        }
        let l = d.cast::<IFileOpenDialog>()?.GetResults()?;
        (0..l.GetCount()?).map(|i| name(l.GetItemAt(i)?)).collect()
    }
}
/// the panel stays open behind the dialog; nothing chosen: an empty list
pub fn pick(a: &mut App, p: Pick, then: impl FnOnce(&mut App, Vec<String>) + 'static) {
    if a.bench {
        a.did(&format!("dialog {p:?}"));
        return then(a, vec![]);
    }
    a.panel.dialog = true;
    a.job(move || ask(p).unwrap_or_default(), move |a, v| {
        a.panel.dialog = false;
        then(a, v);
        a.dirty();
    });
}
fn export(a: &mut App) {
    pick(a, Pick::Export, |a, v| {
        a.set.msg = "";
        let Some(f) = v.first() else { return };
        match serde_json::to_string_pretty(&a.cfg.raw).map_err(|e| e.to_string()).and_then(|s| std::fs::write(f, s).map_err(|e| e.to_string())) {
            Ok(()) => a.set.msg = "Saved",
            Err(e) => {
                a.set.msg = "Not saved";
                log(&format!("settings not exported: {e}"));
            }
        }
    });
}
pub fn import_from(a: &mut App, f: &str) -> bool {
    let v = std::fs::read_to_string(f).ok().and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok());
    match v {
        Some(v) if v["layout"].is_string() => {
            dock::save(a, v);
            shown(a);
            weather::load(a, true);
            calendar::load(a);
            true
        }
        _ => false, // not Nimbus's settings
    }
}
fn import(a: &mut App) {
    pick(a, Pick::Import, |a, v| {
        let ok = v.first().is_some_and(|f| import_from(a, f));
        a.set.msg = if ok { "Imported" } else { "Nothing imported" };
    });
}

// ---------------------------------------------------------------- updates
fn newer(v: &str, than: &str) -> bool {
    let n = |s: &str| s.trim_start_matches('v').split('.').map(|x| x.parse().unwrap_or(0)).collect::<Vec<u32>>();
    n(v) > n(than)
}
pub fn check(a: &mut App) {
    if a.set.up == Up::Checking {
        return;
    }
    a.set.up = Up::Checking;
    a.job(|| online::json("https://api.github.com/repos/Aeliok/nimbus-dock/releases/latest"), |a, r| {
        a.set.up = match r.as_ref().map(|v| v["tag_name"].as_str()) {
            Ok(Some(v)) if newer(v, env!("CARGO_PKG_VERSION")) => Up::New(v.trim_start_matches('v').into(), r.as_ref().ok().and_then(update::file)),
            Ok(Some(_)) => Up::Latest,
            _ => Up::Error,
        };
        a.dirty();
    });
}

// ---------------------------------------------------------------- how it looks
/// one setting: its name, what it does in a few words, and its control on the right
pub fn line(t: &Theme, l: &str, s: &str, body: El) -> El {
    let mut v = vec![text(l).size(13.0).lh(1.3)];
    if !s.is_empty() {
        v.push(text(s).size(11.0).color(t.dim).lines(2).lh(1.3));
    }
    row(vec![col(v).gap(1.0).grow(1.0).shrink(), body]).gap(14.0).pad(5.0, 10.0).min_h(42.0).radius(t.radius(14.0))
}
/// settings that belong together: one card, a hairline between them
pub fn list(t: &Theme, v: Vec<El>) -> El {
    let mut all = vec![];
    for (i, e) in v.into_iter().enumerate() {
        if i > 0 {
            all.push(el(Dir::Stack).h(1.0).bg(t.line).mar(0.0, 10.0, 0.0, 10.0));
        }
        all.push(e);
    }
    card(t, col(all).gap(2.0)).pad(4.0, 4.0)
}
pub fn on_off(t: &Theme, key: &str, on: bool, l: &str, s: &str, f: impl Fn(&mut App) + 'static) -> El {
    line(t, l, s, switch(t, key, on)).state(on).hbg(t.card).key(format!("sw:{key}")).click(move |a, _| f(a))
}
pub fn flag(a: &App, key: &'static str, l: &str, s: &str) -> El {
    on_off(&a.ptheme, key, a.cfg.raw[key] != false, l, s, move |a| {
        let on = a.cfg.raw[key] != false;
        dock::save(a, json!({ key: !on }))
    })
}
/// one among a few words
pub fn choose(a: &App, key: &'static str, l: &str, s: &str, opts: &[(&str, &str)]) -> El {
    let t = &a.ptheme;
    line(t, l, s, seg(t, opts, a.cfg.raw[key].as_str().unwrap_or(""), true, move |a, v| dock::save(a, json!({ key: v }))).key(format!("seg:{key}")))
}
fn button(a: &App, key: &str, l: &str, f: impl Fn(&mut App) + 'static) -> El {
    chip(&a.ptheme, l, Tone::Plain).pad(6.0, 13.0).key(key).click(move |a, _| f(a))
}
fn group(v: Vec<El>) -> El {
    row(v).gap(6.0)
}
pub fn head(l: &str) -> El {
    text(l).size(12.5).bold().mar(6.0, 0.0, 0.0, 10.0)
}

/// Each page is about one thing: its name, its symbol, what it answers
const PAGES: [(&str, &str, &str); 9] = [
    ("Layout", "dock", "Where the dock is, and how big"),
    ("Theme", "brush", "What the bar and the panels are made of"),
    ("Color", "sun", "Which color, and what takes it"),
    ("Icons", "widgets", "How apps and buttons are drawn"),
    ("Behavior", "zap", "When it shows, and what it does"),
    ("On the bar", "activity", "What it tells you at a glance"),
    ("Windows", "win", "What Nimbus does in place of Windows"),
    ("Online", "cloudsun", "Weather, calendar and music"),
    ("System", "settings", "Startup, updates and help"),
];
/// the pages opened from elsewhere
pub const LAYOUT: usize = 0;
pub const COLOR: usize = 2;
/// the first of the pages that are not about how it looks
const DOES: usize = 4;

fn behavior(a: &App) -> Vec<El> {
    let (t, c) = (&a.ptheme, &a.cfg);
    let mut v = vec![];
    if c.full() {
        let at = seg(t, &[("left", "On the left"), ("middle", "In the middle")], if c.start_center { "middle" } else { "left" }, true, |a, v| dock::save(a, json!({ "startCenter": v == "middle" })));
        v.push(line(t, "Start opens", "", at.key("seg:startCenter")));
    }
    if c.layout == "floating" && c.visibility == "always" && c.uses(c.hide_taskbar) {
        v.push(flag(a, "reserveSpace", "Keep windows off the dock", "Maximized windows stop above it"));
    }
    v.push(flag(a, "island", "Dynamic Island", "Volume, timer, events and devices appear in the dock"));
    v.push(flag(a, "multiMonitor", "On every monitor", "Off: only on the main one"));
    v.push(line(t, "Apps and folders", "You can also drag them onto the dock", group(vec![
        button(a, "addapp", "Add app", |a| pick(a, Pick::Apps, |a, v| bar::add_apps(a, &v))),
        button(a, "addstack", "Add folder", |a| pick(a, Pick::Folder, |a, v| drop::add_stacks(a, &v))),
    ])));
    vec![samples::when(a), list(t, v)]
}
fn glance(a: &App) -> Vec<El> {
    let (t, notch) = (&a.ptheme, a.cfg.notch());
    let mut v = vec![];
    if notch {
        v.push(list(t, vec![line(t, "Not on the notch", "It stays as small as it is", button(a, "towide", "Use the wide bar", |a| dock::save(a, json!({ "layout": "bottom" }))))]));
    }
    let mut all = vec![
        flag(a, "barWeather", "Weather", "The sky and the degrees"),
        flag(a, "barCpu", "Processor", "How busy it is"),
        flag(a, "barRam", "Memory", "How much is in use"),
        flag(a, "barVol", "Volume", "The number beside its symbol"),
    ];
    if a.cfg.full() {
        all.push(flag(a, "barTitle", "Window title", "The one in front, beside your apps"));
    }
    v.push(list(t, all).off(notch));
    v
}
fn windows(a: &App) -> Vec<El> {
    let (t, safe) = (&a.ptheme, a.cfg.safe_mode);
    let mut v = vec![];
    if safe {
        v.push(list(t, vec![line(t, "Safe mode is on", "Windows is doing all of this by itself", button(a, "unsafe", "Turn it off", |a| dock::save(a, json!({ "safeMode": false }))))]));
    }
    v.push(list(t, vec![
        flag(a, "hideTaskbar", "Taskbar", "Hidden while Nimbus runs"),
        flag(a, "osd", "Volume pop-up", "Shown in the Dynamic Island"),
        flag(a, "nimbusBanners", "Notifications", "Shown in the style of the dock"),
    ]).off(safe));
    v.push(head("Keyboard and mouse"));
    v.push(list(t, vec![
        flag(a, "kbHook", "Windows key", "Opens Start in Nimbus"),
        flag(a, "altTab", "Alt + Tab", "The windows shown in the style of the dock"),
        flag(a, "winKeys", "Win + S, A, N, V", "Search, controls, notifications, clipboard"),
        flag(a, "explorerHook", "Also in games and admin apps", "With a small hook inside Explorer"),
        flag(a, "clickRescue", "Missed clicks", "Catches the ones Windows loses"),
    ]).off(safe));
    v
}
fn online(a: &App) -> Vec<El> {
    let (t, c) = (&a.ptheme, &a.cfg);
    let f = |id: &'static str, hint: &str, s: f32| txt(t, a.panel.focus == Some(id), row(vec![field(a, id, hint, s)])).w(330.0).key(format!("{id}box"));
    vec![list(t, vec![
        line(t, "Weather city", if c.city.is_empty() { "Empty: found automatically" } else { "" }, f("city", "E.g. Milan", 13.0)),
        line(t, "Calendars", "Secret iCal addresses, separated by a space", f("ics", "https://calendar.google.com/calendar/ical/…/basic.ics", 12.0)),
        flag(a, "bigCovers", "High quality covers", "From Apple Music, which receives the title and artist of what you play"),
    ])]
}
fn system(a: &App) -> Vec<El> {
    let (t, v) = (&a.ptheme, env!("CARGO_PKG_VERSION"));
    let up = match &a.set.up {
        Up::Idle => format!("Version {v}"),
        Up::Checking => "Checking…".into(),
        Up::Latest => format!("Version {v} · up to date"),
        Up::New(..) if a.set.updating.is_some() => a.set.updating.unwrap_or("").into(),
        Up::New(n, _) => format!("Version {v} · {n} is available"),
        Up::Error => format!("Version {v} · check failed"),
    };
    let act = match &a.set.up {
        Up::New(_, Some(f)) if a.set.updating.is_none_or(|s| s.starts_with("Not")) => {
            let f = f.clone();
            button(a, "uact", "Update now", move |a| update::go(a, f.clone()))
        }
        Up::New(..) if a.set.updating.is_some() => row(vec![]),
        Up::New(..) => button(a, "uact", "Open its page", |a| a.open("https://github.com/Aeliok/nimbus-dock/releases/latest")),
        _ => button(a, "uact", "Check", check).off(a.set.up == Up::Checking),
    };
    let saved = if a.set.msg.is_empty() { "Everything you chose, in one file" } else { a.set.msg };
    let hdr = if a.screens.iter().any(|s| s.hdr.is_some()) { "Wider and brighter (HDR is on now)" } else { "Wider and brighter, when HDR is on in Windows" };
    let says = match (a.work.helper_running(), a.cfg.safe_mode) {
        (false, _) => "The part that talks to Windows is not running",
        (_, true) => "Running in safe mode",
        _ => "Running, all is well",
    };
    vec![
        list(t, vec![
            flag(a, "autostart", "Start with Windows", "Ready in place of the taskbar, from sign-in"),
            flag(a, "hdr", "HDR colors", hdr),
            line(t, "Updates", &up, act),
            line(t, "Settings backup", saved, group(vec![button(a, "cexp", "Export", export), button(a, "cimp", "Import", import)])),
        ]),
        head("If something goes wrong"),
        list(t, vec![
            flag(a, "safeMode", "Safe mode", "Gives the taskbar, keys, volume and notifications back to Windows"),
            line(t, "Nimbus", says, group(vec![
                button(a, "hlog", "Open log", |a| a.open(&log_path())),
                button(a, "restart", "Restart", |a| a.restart()),
                button(a, "quit", "Quit", |a| a.quit = true),
            ])),
        ]),
    ]
}
pub fn view(a: &App, i: usize, ui: &Ui) -> El {
    let t = &a.ptheme;
    let mut side = vec![];
    let marked = panel::mark(a, i, ui, "sec", "secs", &format!("sec{}", a.set.sec), true);
    for (i, (l, icon, _)) in PAGES.iter().enumerate() {
        if i == 0 || i == DOES {
            side.push(text(if i == 0 { "Look" } else { "Dock" }).size(11.0).color(t.faint).mar(if i == 0 { 2.0 } else { 10.0 }, 0.0, 3.0, 11.0));
        }
        let on = i == a.set.sec;
        let e = row(vec![ico(icon, 17.0).when(on, |e| e.color(t.accent)), text(*l).size(13.0).when(on, |e| e.bold())]).gap(11.0).h(35.0).pad(0.0, 11.0).radius(t.radius(12.0)).press(0.98).key(format!("sec{i}"));
        let e = if on { e.bg(if marked.is_some() { NONE } else { t.card_hi }).color(t.fg) } else { e.color(t.dim).hcolor(t.fg).hbg(t.card) }.lit(glow(t));
        side.push(e.click(move |a, _| {
            panel::focus(a, None);
            if a.set.sec != i {
                a.set.old = a.panel.open.and_then(|w| a.wins[w].tree.clone());
                a.set.down = if i > a.set.sec { 1.0 } else { -1.0 };
                a.set.gen += 1;
                let gen = a.set.gen;
                a.after(320.0, move |a| {
                    if a.set.gen == gen {
                        a.set.old = None;
                    }
                });
            }
            a.set.sec = i;
            a.wins.iter().for_each(|w| w.ui.scroll_set("setl", 0.0, true));
        }));
    }
    let (name, _, says) = PAGES[a.set.sec];
    let mut v = vec![row(vec![text(name).size(17.0).bold(), text(says).size(12.0).color(t.dim)]).gap(10.0).h(26.0).mar(0.0, 0.0, 0.0, 4.0)];
    v.extend(match a.set.sec {
        0 => samples::layout(a),
        1 => samples::theme(a),
        2 => samples::color(a),
        3 => samples::icons(a),
        4 => behavior(a),
        5 => glance(a),
        6 => windows(a),
        7 => online(a),
        _ => system(a),
    });
    // room for the scroll bar, when there is one
    let long = a.wins[a.panel.open.unwrap_or(a.main_win())].ui.scroll_state("setl").1 > 2.0;
    // one page goes up or down, and the next follows it piece by piece
    if a.set.gen > 0 {
        let way = (0.0, 46.0 * a.set.down, 0.97, 440.0);
        v = v.into_iter().enumerate().map(|(j, e)| if e.enter.is_none() { e.enter(a.set.gen, j.min(7) as f32 * 32.0 + panel::WAITS).way(way) } else { e }).collect();
    }
    let page = stack(vec![col(v).gap(8.0).pads(0.0, if long { 12.0 } else { 0.0 }, 0.0, 0.0)]).grow(1.0).scroll_y("setl");
    let t = ui.since(hash(&("setleaves", a.set.gen)), 0.0, 200.0);
    let ghost = a.set.old.clone().filter(|_| t < 1.0).map(|o| panel::ghost(o, "setl", (0.0, -60.0 * a.set.down), 0.98, t));
    let page = stack([page].into_iter().chain(ghost).collect()).grow(1.0).clip();
    let under = marked.map(|r| el(Dir::Stack).w(r.w).h(r.h).bg(a.ptheme.card_hi).radius(a.ptheme.radius(12.0)).at(Some(r.y), None, None, Some(r.x)).inert(true));
    let side = stack(under.into_iter().chain([col(side).gap(3.0)]).collect()).w(156.0).key("secs");
    row(vec![side, page]).align(Al::Stretch).gap(16.0).h(412.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions() {
        assert!(newer("v0.10.0", "0.9.1") && !newer("v0.7.5", "0.9.0") && !newer("0.9.0", "0.9.0"));
    }
}
