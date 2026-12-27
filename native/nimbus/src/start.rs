//! The built-in Start. Same logic as Windows' menu: installed apps (Store apps included), without uninstallers, guides and links
//! to documents or websites; most used first. Search scores every result (exact name, start of the name, start of a word,
//! initials, letters in order) and takes into account how much each app is used. It finds only apps; the "Advanced" switch adds
//! files, the main Windows Settings pages, commands, math, conversions and the web, and goes back off every time Start opens.
use crate::app::App;
use crate::calc::{self, Conv};
use crate::cats::{self, CATS};
use crate::gfx::*;
use crate::kit::*;
use crate::sys::{env, folder, now_ms};
use crate::ui::*;
use crate::*;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

const PAGES: [(&str, &str, &str); 21] = [
    // keywords in English and Italian (Windows on this PC may be in either language)
    ("Bluetooth & devices", "ms-settings:bluetooth", "bluetooth headphones mouse devices cuffie dispositivi"),
    ("Wi-Fi", "ms-settings:network-wifi", "wifi network internet wireless rete"),
    ("Network & internet", "ms-settings:network", "network ethernet internet vpn proxy rete"),
    ("Display", "ms-settings:display", "display screen monitor resolution scale hdr brightness schermo risoluzione luminosita"),
    ("Sound", "ms-settings:sound", "sound audio volume microphone speakers suono microfono casse"),
    ("Notifications", "ms-settings:notifications", "notifications do not disturb focus notifiche"),
    ("Personalization", "ms-settings:personalization", "wallpaper background theme colors personalization sfondo tema colori"),
    ("Installed apps", "ms-settings:appsfeatures", "installed apps uninstall programs app installate disinstalla programmi"),
    ("Startup apps", "ms-settings:startupapps", "startup autostart avvio automatico"),
    ("Windows Update", "ms-settings:windowsupdate", "updates update aggiornamenti"),
    ("Printers & scanners", "ms-settings:printers", "printer scanner stampante"),
    ("Mouse", "ms-settings:mousetouchpad", "mouse pointer touchpad puntatore"),
    ("Keyboard & language", "ms-settings:regionlanguage", "keyboard language layout tastiera lingua"),
    ("Date & time", "ms-settings:dateandtime", "date time time zone data ora fuso orario"),
    ("Power & battery", "ms-settings:powersleep", "power battery sleep energy batteria energia sospensione alimentazione"),
    ("Storage", "ms-settings:storagesense", "storage disk space archiviazione disco spazio"),
    ("Accounts", "ms-settings:yourinfo", "account user password sign in utente accesso"),
    ("Privacy & security", "ms-settings:privacy", "privacy security permissions camera sicurezza permessi fotocamera"),
    ("Gaming", "ms-settings:gaming-gamebar", "gaming games game bar giochi"),
    ("Control Panel", "control", "control panel pannello di controllo"),
    ("Task Manager", "taskmgr", "task manager processes gestione attivita processi"),
];
/// name, words, what it does, asked twice
const COMMANDS: [(&str, &str, &str, bool); 10] = [
    ("Shut down", "shut down shutdown power off spegni arresta", "shutdown", true),
    ("Restart", "restart reboot riavvia", "restart", true),
    ("Lock", "lock blocca", "lock", false),
    ("Sleep", "sleep sospendi", "sleep", false),
    ("Sign out", "sign out log out logout disconnetti esci", "logout", true),
    ("Empty Recycle Bin", "empty recycle bin trash svuota cestino", "emptybin", true),
    ("New desktop", "new virtual desktop nuovo desktop", "desktopnew", false),
    ("Show desktop", "show desktop mostra desktop", "showdesk", false),
    ("Nimbus settings", "nimbus settings preferences impostazioni", "settings", false),
    ("Clipboard", "clipboard paste history appunti incolla", "clipboard", false),
];
#[derive(Clone, Debug, PartialEq)]
pub enum It {
    App(String, String), // id, name
    Cat(&'static str),
    Calc(String, String), // as shown, to copy
    Page(usize),
    Command(usize),
    File(String, String, bool), // name, path, is a folder
    Web(String),
}
struct Prog {
    id: String,
    name: String,
    cat: &'static str,
    tool: bool,
    rank: f64,
}
#[derive(Default)]
pub struct Start {
    apps: Vec<Prog>,
    loaded: f64,
    loading: bool,
    sel: usize,
    adv: bool,
    cat: &'static str,
    /// the system tools are listed too
    tools: bool,
    files: (String, Vec<It>),
    files_t: u64,
    rates: HashMap<String, Option<f64>>,
    confirm: Option<(usize, f64)>,
    copied: bool,
    /// a pinned app being moved: which, from where, by how much, really moving
    lift: Option<(String, (f32, f32), (f32, f32), bool)>,
    dropped: f64,
}
impl Start {
    pub fn name_of(&self, id: &str) -> Option<&str> {
        self.apps.iter().find(|p| p.id.eq_ignore_ascii_case(id)).map(|p| p.name.as_str())
    }
}
/// the category of an app: chosen by hand, or told from its name
pub fn category(a: &App, id: &str) -> Option<&'static str> {
    let p = a.start.apps.iter().find(|p| p.id == id)?;
    Some(a.cfg.category(id).and_then(|m| CATS.into_iter().find(|x| *x == m)).unwrap_or(p.cat))
}
/// lowercase, without accents
pub fn norm(s: &str) -> String {
    let one = |c: char| match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        'ç' => 'c',
        'ñ' => 'n',
        c => c,
    };
    s.to_lowercase().chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).map(one).collect()
}

// ---------------------------------------------------------------- finding
/// do the letters of q appear in order inside s? how many it skips
fn in_order(s: &[char], q: &[char]) -> Option<usize> {
    let (mut i, mut gaps, mut last) = (0, 0, None::<usize>);
    for (j, c) in s.iter().enumerate() {
        if i < q.len() && *c == q[i] {
            gaps += last.map_or(0, |l| j - l - 1);
            last = Some(j);
            i += 1;
        }
    }
    (i == q.len()).then_some(gaps)
}
/// score of a name against what is searched
fn score(name: &str, q: &str, fuzzy: bool) -> Option<f64> {
    let n = norm(name);
    let (nc, qc): (Vec<char>, Vec<char>) = (n.chars().collect(), q.chars().collect());
    let words: Vec<&str> = n.split(|c: char| c.is_whitespace() || "-_.()".contains(c)).filter(|w| !w.is_empty()).collect();
    if n == q {
        return Some(1000.0);
    }
    if n.starts_with(q) {
        return Some(900.0 - nc.len() as f64);
    }
    if words.iter().any(|w| w.starts_with(q)) {
        return Some(700.0 - nc.len() as f64);
    }
    let first: Vec<char> = words.iter().filter_map(|w| w.chars().next()).collect();
    if first.starts_with(&qc) {
        return Some(600.0); // "vsc": Visual Studio Code
    }
    if qc.len() >= 2 && in_order(&first, &qc).is_some() {
        return Some(520.0); // "ae": Adobe After Effects
    }
    if !fuzzy {
        return None; // settings: only the start of the name or of a word
    }
    if let Some(i) = n.find(q).filter(|_| qc.len() >= 3) {
        return Some(400.0 - n[..i].chars().count() as f64);
    }
    if qc.len() < 4 {
        return None;
    }
    in_order(&nc, &qc).filter(|g| *g <= qc.len() * 3).map(|g| 150.0 - g as f64) // "phtsp": Photoshop
}
fn query(a: &App) -> (String, String) {
    let raw = panel::text(a, "start").trim().to_string();
    let q = norm(&raw);
    (raw, q)
}
fn found(a: &App) -> Vec<It> {
    let (raw, q) = query(a);
    let s = &a.start;
    let mut first = Vec::new();
    if s.adv {
        if let Some(v) = calc::calc(&raw).map(calc::show) {
            first.push(It::Calc(format!("= {v}"), v));
        }
        match calc::convert(&q) {
            Some(Conv::Text(t)) => first.push(It::Calc(t.clone(), t)),
            Some(Conv::Money(v, from, to)) => {
                if let Some(Some(r)) = s.rates.get(&format!("{from}{to}")) {
                    let n = calc::show((v * r * 100.0).round() / 100.0);
                    first.push(It::Calc(format!("{n} {to}"), n));
                }
            }
            None => {}
        }
    }
    let mut all: Vec<(f64, It)> = s.apps.iter().filter_map(|p| Some((score(&p.name, &q, true)? + a.cfg.usage(&p.id).min(30.0) * 6.0, It::App(p.id.clone(), p.name.clone())))).collect();
    if s.adv {
        let both = |n: &str, w: &str| {
            let x = score(n, &q, false);
            let y = score(w, &q, false).map(|v| v - 100.0);
            x.into_iter().chain(y).reduce(f64::max).filter(|v| *v >= 0.0).map(|v| v - 150.0)
        };
        all.extend(PAGES.iter().enumerate().filter_map(|(i, p)| Some((both(p.0, p.2)?, It::Page(i)))));
        all.extend(COMMANDS.iter().enumerate().filter_map(|(i, c)| Some((both(c.0, c.1)?, It::Command(i)))));
    }
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    first.extend(all.into_iter().take(24).map(|x| x.1));
    if s.adv {
        if s.files.0 == q {
            first.extend(s.files.1.iter().cloned());
        }
        first.push(It::Web(raw));
    }
    first
}
/// what comes from elsewhere for this search: files from Windows' index, an exchange rate
fn look_up(a: &mut App) {
    let mut t = a.start.files_t;
    a.work.cancel(&mut t);
    a.start.files_t = 0;
    let (raw, q) = query(a);
    if !a.start.adv || q.chars().count() < 2 {
        return;
    }
    match calc::convert(&q) {
        Some(Conv::Money(_, from, to)) => {
            let k = format!("{from}{to}");
            if !a.start.rates.contains_key(&k) {
                a.start.rates.insert(k.clone(), None);
                a.job(move || online::rate(&from, &to), move |a, r| {
                    match r {
                        Some(_) => a.start.rates.insert(k.clone(), r),
                        None => a.start.rates.remove(&k), // asked again next time
                    };
                    a.after(3_600_000.0, move |a| {
                        a.start.rates.remove(&k);
                    });
                    a.dirty();
                });
            }
        }
        Some(_) => {}
        None if calc::calc(&raw).is_some() || a.start.files.0 == q => {}
        None => {
            a.start.files_t = a.after(180.0, move |a| {
                a.start.files_t = 0;
                a.ask("findfiles", json!({ "q": raw }), move |a, r| {
                    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
                    let l = r.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
                    if query(a).1 == q {
                        a.start.files = (q, l.iter().map(|f| It::File(s(&f["name"]), s(&f["path"]), f["folder"] == true)).collect());
                        a.dirty();
                    }
                });
            });
        }
    }
}

// ---------------------------------------------------------------- its life
fn top(a: &App) {
    a.wins.iter().for_each(|w| w.ui.scroll_set("startg", 0.0, true));
}
/// back to its first page
pub fn reset(a: &mut App) {
    panel::set_text(a, "start", "");
    let s = &mut a.start;
    (s.cat, s.tools, s.adv, s.sel, s.confirm, s.copied, s.lift) = ("", false, false, 0, None, false, None);
    top(a);
}
pub fn shown(a: &mut App) {
    reset(a);
    panel::focus(a, Some("start"));
    if a.start.apps.is_empty() || a.now() - a.start.loaded > 5.0 * 60000.0 {
        load(a);
    }
}
pub fn load(a: &mut App) {
    if std::mem::replace(&mut a.start.loading, true) {
        return;
    }
    a.ask("startapps", json!({}), |a, r| {
        let list = r.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
        a.job(
            move || {
                let mut seen = HashSet::new();
                let mut v: Vec<(String, Prog)> = Vec::new();
                for p in &list {
                    let (Some(id), Some(name)) = (p["id"].as_str(), p["name"].as_str()) else { continue };
                    let k = norm(name);
                    if cats::real(id, name) && seen.insert(k.clone()) {
                        v.push((k, Prog { id: id.into(), name: name.into(), cat: cats::of(id, name), tool: cats::tool(id), rank: cats::rank(id) }));
                    }
                }
                v.sort_by(|a, b| a.0.cmp(&b.0));
                v.into_iter().map(|x| x.1).collect::<Vec<_>>()
            },
            |a, v| {
                a.start.loading = false;
                if !v.is_empty() {
                    // nothing: the helper wasn't ready, the next opening asks again
                    a.start.apps = v;
                    a.start.loaded = a.now();
                    a.dirty();
                }
            },
        );
    });
}
/// other apps in place of those of this PC (bench.rs)
pub fn demo(a: &mut App, v: Vec<(String, String)>) {
    a.start.loaded = a.now();
    a.start.apps = v.into_iter().map(|(id, name)| Prog { cat: cats::of(&id, &name), tool: false, rank: cats::rank(&id), id, name }).collect();
}
pub fn typed(a: &mut App) {
    let s = &mut a.start;
    (s.sel, s.confirm, s.copied) = (0, None, false);
    top(a);
    look_up(a);
}
fn advanced(a: &mut App) {
    a.start.adv = !a.start.adv;
    a.start.sel = 0;
    panel::focus(a, Some("start"));
    look_up(a);
}
/// inside a category, or back to all of them ("")
fn open_cat(a: &mut App, c: &'static str) {
    let from = std::mem::replace(&mut a.start.cat, c);
    a.start.sel = 0;
    top(a);
    if c.is_empty() {
        // back to where it was
        if let Some(i) = home(a).0.iter().position(|x| *x == It::Cat(from)) {
            a.start.sel = i;
            a.after(40.0, into_view);
        }
    }
    panel::focus(a, Some("start"));
}
pub fn launch(a: &mut App, id: &str) {
    a.open(&format!("shell:AppsFolder\\{id}"));
}
fn run(a: &mut App, it: It) {
    match it {
        It::Cat(c) => return open_cat(a, c),
        It::Calc(_, v) => {
            clips::put_text(a, &v);
            a.start.copied = true;
            return;
        }
        It::Command(i) => {
            let (_, _, what, sure) = COMMANDS[i];
            let now = a.now();
            if sure {
                // important actions: Enter twice, not in one go
                match a.start.confirm {
                    Some((j, at)) if j == i => {
                        if now - at < power::CONFIRM {
                            return;
                        }
                    }
                    _ => {
                        a.start.confirm = Some((i, now));
                        return;
                    }
                }
            }
            a.start.confirm = None;
            match what {
                "settings" | "clipboard" => return panel::select(a, what),
                "emptybin" | "desktopnew" => a.tell(what, json!({})),
                "showdesk" => a.tell("keys", json!({ "vks": [0x5b, 0x44] })),
                _ => power::run(a, what),
            }
        }
        It::App(id, _) => {
            let mut u = a.cfg.raw["startUsage"].clone();
            u[&id] = json!({ "n": a.cfg.usage(&id) + 1.0, "t": now_ms().floor() });
            dock::save(a, json!({ "startUsage": u }));
            launch(a, &id);
        }
        It::Page(i) => a.open(PAGES[i].1),
        It::File(_, p, _) => a.open(&p),
        It::Web(q) => a.open(&format!("https://www.google.com/search?q={}", online::enc(&q))),
    }
    panel::close(a, "start");
}
fn into_view(a: &mut App) {
    let Some(w) = a.panel.open.map(|i| &a.wins[i]) else { return };
    let k = format!("si:{}", a.start.sel);
    if let Some((g, e)) = w.tree.as_ref().and_then(|t| Some((t.find("startg")?.rect, t.find(&k)?.rect))) {
        let at = w.ui.scroll_state("startg").0;
        if e.y < g.y {
            w.ui.scroll_set("startg", at + e.y - g.y - 36.0, false);
        } else if e.bottom() > g.bottom() {
            w.ui.scroll_set("startg", at + e.bottom() - g.bottom() + 8.0, false);
        }
    }
    a.dirty();
}
/// true if the key was for the list and not for the text
pub fn key(a: &mut App, i: usize, vk: u16, again: bool) -> bool {
    let all = shown_now(a);
    let Some(tree) = a.wins[i].tree.clone() else { return false };
    match vk {
        0x08 if !a.start.cat.is_empty() && panel::text(a, "start").is_empty() => {
            open_cat(a, "");
            true
        }
        0x0D => {
            if let Some(it) = all.get(a.start.sel).filter(|_| !again).cloned() {
                if !query(a).1.is_empty() || matches!(it, It::App(..) | It::Cat(_)) {
                    run(a, it);
                }
            }
            true
        }
        0x25..=0x28 => {
            // by where things are on the page, whatever the layout: the nearest one that way
            let boxes: Vec<(usize, R)> = (0..all.len()).filter_map(|n| Some((n, tree.find(&format!("si:{n}"))?.rect))).collect();
            let Some(pos) = boxes.iter().position(|b| b.0 == a.start.sel).or((!boxes.is_empty()).then_some(0)) else { return true };
            let c = boxes[pos].1;
            let far = |r: &R| (r.mid().0 - c.mid().0).abs();
            let d = if vk >= 0x27 { 1.0 } else { -1.0 };
            let next = if vk % 2 == 1 {
                let same = boxes.iter().filter(|b| (b.1.y - c.y).abs() < 4.0 && (b.1.mid().0 - c.mid().0) * d > 2.0);
                same.min_by(|x, y| far(&x.1).total_cmp(&far(&y.1))).or_else(|| boxes.get(pos.wrapping_add_signed(d as isize))) // at the end of a row: the next one
            } else {
                let there: Vec<_> = boxes.iter().filter(|b| (b.1.y - c.y) * d > 4.0).collect();
                let line = there.iter().map(|b| b.1.y).min_by(|x, y| (x - c.y).abs().total_cmp(&(y - c.y).abs()));
                there.into_iter().filter(|b| line.is_some_and(|l| (b.1.y - l).abs() < 4.0)).min_by(|x, y| far(&x.1).total_cmp(&far(&y.1)))
            };
            if let Some(n) = next.map(|n| n.0) {
                a.start.sel = n;
                into_view(a);
            }
            true
        }
        _ => false,
    }
}
fn shown_now(a: &App) -> Vec<It> {
    if query(a).1.is_empty() { home(a).0 } else { found(a) }
}

// ---------------------------------------------------------------- moving the pinned ones
fn lift(a: &mut App, id: &str, e: &Ev) {
    match e.phase {
        Phase::Down => a.start.lift = Some((id.into(), (e.x, e.y), (0.0, 0.0), false)),
        Phase::Move => {
            if let Some(l) = &mut a.start.lift {
                l.2 = (e.x - l.1 .0, e.y - l.1 .1);
                l.3 |= l.2 .0.hypot(l.2 .1) >= 6.0;
            }
        }
        Phase::Up => {
            let Some((id, _, _, true)) = a.start.lift.take() else { return };
            a.start.dropped = a.now();
            let Some(t) = a.wins[e.win].tree.clone() else { return };
            let mut pins = a.cfg.start_pins.clone();
            let over = home(a).0.iter().enumerate().take(pins.len()).find_map(|(n, it)| match it {
                It::App(o, _) if *o != id && t.find(&format!("si:{n}")).is_some_and(|b| b.rect.has(e.x, e.y)) => pins.iter().position(|p| p == o),
                _ => None,
            });
            if let (Some(to), Some(from)) = (over, pins.iter().position(|p| *p == id)) {
                let p = pins.remove(from);
                pins.insert(to, p);
                dock::save(a, json!({ "startPins": pins }));
            }
        }
    }
}

// ---------------------------------------------------------------- how it looks
enum Part {
    /// back, with the name of the category
    Head(&'static str),
    Title(&'static str),
    All,
    /// from which item to which
    Tiles(usize, usize, bool),
    Cats(Vec<(&'static str, usize, usize, Vec<String>)>), // name, first item, how many apps, those behind the last square
    Letter(char, usize, usize),
    Tools(usize),
}
/// The first page, like Windows' Start: pinned apps, the most used ones, then all of them by category or from A to Z
fn home(a: &App) -> (Vec<It>, Vec<Part>) {
    let (s, c) = (&a.start, &a.cfg);
    let app = |p: &Prog| It::App(p.id.clone(), p.name.clone());
    let cat = |p: &Prog| c.category(&p.id).and_then(|m| CATS.into_iter().find(|x| *x == m)).unwrap_or(p.cat);
    // one that is used, pinned or moved to a category by hand is listed like any other
    let tool = |p: &Prog| p.tool && c.usage(&p.id) == 0.0 && !c.start_pins.contains(&p.id) && c.category(&p.id).is_none();
    let (mut its, mut parts) = (Vec::new(), Vec::new());
    let listed: Vec<&Prog> = s.apps.iter().filter(|p| s.tools || !tool(p)).collect();
    let of = |k: &str| {
        let mut v: Vec<&Prog> = listed.iter().copied().filter(|p| cat(p) == k).collect();
        let r = |p: &Prog| c.usage(&p.id) * 10.0 + p.rank;
        v.sort_by(|x, y| r(y).total_cmp(&r(x))); // what counts the same stays in alphabetical order
        v
    };
    let tiles = |its: &mut Vec<It>, parts: &mut Vec<Part>, v: Vec<&Prog>, pins: bool| {
        parts.push(Part::Tiles(its.len(), its.len() + v.len(), pins));
        its.extend(v.into_iter().map(app));
    };
    if !s.cat.is_empty() {
        let v = of(s.cat);
        if !v.is_empty() {
            parts.push(Part::Head(s.cat));
            tiles(&mut its, &mut parts, v, false);
            return (its, parts);
        }
    }
    let pins: Vec<&Prog> = c.start_pins.iter().filter_map(|id| s.apps.iter().find(|p| p.id == *id)).collect();
    let last = |p: &Prog| c.raw["startUsage"][&p.id]["t"].as_f64().unwrap_or(0.0);
    let mut most: Vec<&Prog> = s.apps.iter().filter(|p| c.usage(&p.id) > 0.0 && !c.start_pins.contains(&p.id)).collect();
    most.sort_by(|x, y| c.usage(&y.id).total_cmp(&c.usage(&x.id)).then(last(y).total_cmp(&last(x))));
    most.truncate(9);
    if !pins.is_empty() {
        parts.push(Part::Title("Pinned"));
        tiles(&mut its, &mut parts, pins, true);
    }
    if !most.is_empty() {
        parts.push(Part::Title("Most used"));
        tiles(&mut its, &mut parts, most, false);
    }
    parts.push(Part::All);
    if c.start_view == "az" {
        let letter = |p: &Prog| norm(&p.name).chars().next().map(|c| c.to_ascii_uppercase()).filter(char::is_ascii_uppercase).unwrap_or('#');
        for l in std::iter::once('#').chain('A'..='Z') {
            let from = its.len();
            its.extend(listed.iter().filter(|p| letter(p) == l).map(|p| app(p)));
            if its.len() > from {
                parts.push(Part::Letter(l, from, its.len()));
            }
        }
    } else {
        let mut all = Vec::new();
        for k in CATS {
            let v = of(k);
            if v.is_empty() {
                continue;
            }
            let from = its.len();
            let few = v.len() <= 4;
            its.extend(v.iter().take(if few { 4 } else { 3 }).map(|p| app(p)));
            let mut rest = Vec::new();
            if !few {
                its.push(It::Cat(k));
                rest = v.iter().skip(3).take(4).map(|p| p.id.clone()).collect();
            }
            all.push((k, from, v.len(), rest));
        }
        parts.push(Part::Cats(all));
    }
    let hidden = s.apps.iter().filter(|p| tool(p)).count();
    if hidden > 0 {
        parts.push(Part::Tools(hidden));
    }
    (its, parts)
}
struct Look<'a> {
    a: &'a App,
    ui: &'a Ui,
    z: f32,
}
impl Look<'_> {
    fn icon(&self, src: &str, size: f32, radius: f32, letter: &str) -> El {
        let t = &self.a.ptheme;
        let n = (size * self.z).round();
        match self.a.icons.get(src, n as u32, true) {
            Some(p) => pic(&p, n / self.z, n / self.z),
            None => stack(vec![text(letter).size(if size < 20.0 { 9.0 } else { 12.5 }).bold().mid()]).center().sq(n / self.z).radius(t.radius(radius)).bg(t.card),
        }
    }
    fn act(&self, e: El, n: usize, it: &It) -> El {
        let (it1, it2) = (it.clone(), it.clone());
        e.key(format!("si:{n}"))
            .click(move |a, _| {
                if a.now() - a.start.dropped > 60.0 {
                    a.start.sel = n;
                    run(a, it1.clone())
                }
            })
            .right(move |a, e| match &it2 {
                It::App(id, name) => pop::start_menu(a, e.win, id, name, None, e.rect),
                It::File(name, p, _) if matches!(sys::ext(p).as_str(), "exe" | "lnk") => pop::start_menu(a, e.win, "", name, Some(p), e.rect),
                _ => {}
            })
    }
    fn face(&self, it: &It, size: f32, radius: f32) -> El {
        let t = &self.a.ptheme;
        let sym = |i: &str| stack(vec![ico(i, size * 0.62).color(t.dim)]).center().sq(size).radius(t.radius(radius)).bg(t.card);
        match it {
            It::App(id, name) => self.icon(&format!("shell:AppsFolder\\{id}"), size, radius, &notes::first(name)),
            It::File(name, p, _) => self.icon(p, size, radius, &notes::first(name)),
            It::Page(_) => sym("settings"),
            It::Command(_) => sym("zap"),
            It::Calc(..) => sym("calc").bg(t.accent_bg),
            _ => sym("search"),
        }
    }
    fn tile(&self, n: usize, it: &It) -> El {
        let (a, t) = (self.a, &self.a.ptheme);
        let name = match it {
            It::App(_, s) | It::Calc(s, _) | It::File(s, ..) => s.clone(),
            It::Page(i) => PAGES[*i].0.into(),
            It::Command(i) => COMMANDS[*i].0.into(),
            It::Web(q) => format!("Search the web for \"{q}\""),
            It::Cat(c) => c.to_string(),
        };
        let tag = match it {
            It::Calc(..) => if a.start.copied { "Copied" } else { "Enter to copy" },
            It::Command(i) if a.start.confirm.is_some_and(|c| c.0 == *i) => "Press Enter again to confirm",
            It::Page(_) => "Settings",
            It::Command(_) => "Command",
            It::File(_, _, d) => if *d { "Folder" } else { "File" },
            _ => "",
        };
        let big = matches!(it, It::Calc(..));
        let mut v = vec![self.face(it, 48.0, 13.0).when(big, |e| e.color(color::white(1.0))), text(name).size(if big { 13.5 } else { 12.0 }).lh(1.25).lines(2).mid().when(big, |e| e.bold())];
        if !tag.is_empty() {
            v.push(text(tag).size(10.0).color(t.faint).lines(2).mid().mar(-4.0, 0.0, 0.0, 0.0));
        }
        let mut e = col(v).gap(6.0).pads(9.0, 5.0, 7.0, 5.0).radius(t.radius(13.0)).hbg(t.card).lit(glow(t));
        e.align = Al::Center;
        self.act(e.when(a.start.sel == n, |e| e.bg(t.card_hi).hbg(t.card_hi)), n, it)
    }
    fn row(&self, n: usize, it: &It) -> El {
        let t = &self.a.ptheme;
        let name = if let It::App(_, s) = it { s.as_str() } else { "" };
        let e = row(vec![self.face(it, 38.0, 11.0), text(name).size(13.5).shrink()]).gap(12.0).h(54.0).pad(0.0, 8.0).radius(t.radius(11.0)).hbg(t.card).lit(glow(t));
        self.act(e.when(self.a.start.sel == n, |e| e.bg(t.card_hi).hbg(t.card_hi)), n, it)
    }
    fn cat(&self, its: &[It], c: &(&'static str, usize, usize, Vec<String>)) -> El {
        let (a, t) = (self.a, &self.a.ptheme);
        let (name, from, count, rest) = (c.0, c.1, c.2, &c.3);
        let small = |e: El, n: usize| {
            let e = e.center().h(60.0).radius(t.radius(13.0)).hbg(t.card_hi).when(a.start.sel == n, |e| e.bg(t.card_hi));
            self.act(e, n, &its[n])
        };
        let last = if rest.is_empty() { from + count } else { from + 3 };
        let mut v: Vec<El> = (from..last).map(|n| small(row(vec![self.face(&its[n], 48.0, 13.0)]), n)).collect();
        if !rest.is_empty() {
            let mut four = rest.iter().map(|id| self.icon(&format!("shell:AppsFolder\\{id}"), 22.0, 6.0, ""));
            let two = |x: Option<El>, y: Option<El>| row(x.into_iter().chain(y).collect()).gap(3.0);
            let (l1, l2) = (two(four.next(), four.next()), two(four.next(), four.next()));
            v.push(small(row(vec![col(vec![l1, l2]).gap(3.0)]), last));
        }
        while v.len() < 4 {
            v.push(el(Dir::Stack).h(60.0));
        }
        let k = format!("cn:{name}");
        let lit = self.ui.to(&format!("{k}/h"), self.ui.hovered(hash(&k) << 3) as u8 as f32, 160.0, Ease::Linear);
        let plate = grid(2, v).gap(4.0).pad(9.0, 14.0).radius(t.radius(20.0)).bg(t.card.mix(t.card_hi, lit)).ring(0.0, t.rim).lit(glow(t)).key(format!("cb:{name}")).click(move |a, _| open_cat(a, name));
        let label = row(vec![text(name).size(13.0), sub(t, count.to_string())]).gap(5.0).pad(2.0, 8.0).radius(t.radius(8.0)).hbg(t.card_hi).key(k).click(move |a, _| open_cat(a, name));
        col(vec![plate, row(vec![label]).center()]).gap(5.0)
    }
    fn part(&self, its: &[It], p: &Part) -> El {
        let (a, t) = (self.a, &self.a.ptheme);
        let head = |v: Vec<El>| row(v).gap(6.0).min_h(32.0).pads(6.0, 8.0, 2.0, 8.0);
        let title = |s: &str| text(s).size(13.0).bold();
        match p {
            Part::Head(c) => head(vec![ibtn(t, "left", 17.0).key("cback").click(|a, _| open_cat(a, "")), title(c)]),
            Part::Title(s) => head(vec![title(s)]),
            Part::All => head(vec![
                title("All apps").grow(1.0),
                seg_ico(t, &[("category", "widgets", "By category"), ("az", "az", "From A to Z")], &a.cfg.start_view, |a, v| {
                    dock::save(a, json!({ "startView": v }));
                    a.start.sel = 0;
                    panel::focus(a, Some("start"));
                })
                .key("sview"),
            ]),
            Part::Tiles(from, to, pins) => grid(9, (*from..*to).map(|n| {
                let e = self.tile(n, &its[n]);
                let It::App(id, _) = &its[n] else { return e };
                if !pins {
                    return e;
                }
                let (id2, up) = (id.clone(), a.start.lift.as_ref().filter(|l| l.3 && l.0 == *id));
                let e = e.drag(move |a, e| lift(a, &id2, e));
                match up {
                    Some(l) => e.shift(l.2 .0, l.2 .1, 1.0).pop(1.001).bg(t.card_hi).shade(8.0, 22.0, 0.4),
                    None => e,
                }
            }).collect()).gap(4.0),
            Part::Letter(l, from, to) => {
                let g = grid(3, (*from..*to).map(|n| self.row(n, &its[n])).collect()).gap(4.0).gap_y(2.0).grow(1.0);
                // the ones chosen on the side stand out
                let k = self.ui.to(&format!("az:{l}/h"), self.ui.hovered(hash(&format!("rail:{l}")) << 3) as u8 as f32, 260.0, Ease::Glide);
                row(vec![stack(vec![text(l.to_string()).size(16.0).bold().color(t.accent).mid()]).w(26.0).h(54.0), g]).align(Al::Start).gap(6.0).pad(2.0, 4.0).radius(t.radius(15.0)).bg(t.card.fade(k)).key(format!("az:{l}"))
            }
            Part::Cats(all) => grid(5, all.iter().map(|c| self.cat(its, c)).collect()).gap(10.0).gap_y(12.0).pads(2.0, 4.0, 8.0, 4.0),
            Part::Tools(n) => row(vec![
                sub(t, if a.start.tools { format!("{n} system tools shown") } else { format!("{n} system tools are left out: the search finds them") }),
                chip(t, if a.start.tools { "Hide" } else { "Show" }, Tone::Plain).key("stools").click(|a, _| {
                    a.start.tools = !a.start.tools;
                    panel::focus(a, Some("start"));
                }),
            ])
            .center()
            .gap(10.0)
            .pad(8.0, 8.0),
        }
    }
}
/// the list glides to the apps with that letter
fn slide(a: &mut App, i: usize, l: char) {
    let w = &a.wins[i];
    if let Some((g, b)) = w.tree.as_ref().and_then(|t| Some((t.find("startg")?.rect, t.find(&format!("az:{l}"))?.rect))) {
        w.ui.scroll_glide("startg", w.ui.scroll_state("startg").0 + b.y - g.y);
        a.dirty();
    }
}
pub fn view(a: &App, i: usize, ui: &Ui, _vw: f32) -> El {
    let (t, s, w) = (&a.ptheme, &a.start, &a.wins[i]);
    let k = Look { a, ui, z: w.z };
    let h = (w.at[3] as f32 / w.z - 262.0).min(404.0);
    let hint = if s.adv { "Apps, files, settings, math (2*48), conversions (10 usd to eur)" } else { "Search apps" };
    let adv = row(vec![text("Advanced").size(11.5), switch(t, "adv", s.adv)]).gap(7.0).color(if s.adv { t.fg } else { t.dim }).hcolor(t.fg).key("adv").click(|a, _| advanced(a));
    let search = txt(t, a.panel.focus == Some("start"), row(vec![ico("search", 17.0).color(t.dim), field(a, "start", hint, 13.0), adv]).gap(10.0)).pad(9.0, 14.0).radius(t.radius(if t.glass { 99.0 } else { 14.0 }));
    let mut rail = Vec::new();
    let body = if !query(a).1.is_empty() {
        let v = found(a);
        if v.is_empty() {
            empty(t, None, "No apps found. Turn on Advanced to search files, settings and the web.").h(180.0)
        } else {
            grid(9, v.iter().enumerate().map(|(n, it)| k.tile(n, it)).collect()).gap(4.0)
        }
    } else if s.apps.is_empty() {
        empty(t, None, "Reading the apps…").h(180.0)
    } else {
        let (its, parts) = home(a);
        rail = parts.iter().filter_map(|p| if let Part::Letter(l, ..) = p { Some(*l) } else { None }).collect();
        col(parts.iter().map(|p| k.part(&its, p)).collect()).gap(4.0)
    };
    let mut hold = stack(vec![body]).pads(0.0, 9.0, 0.0, 0.0); // room for the scroll bar
    hold.align = Al::Stretch;
    // a short list doesn't stretch over the whole height
    let mut hold = col(vec![hold]).h(h).grow(1.0).scroll_y("startg");
    hold.align = Al::Stretch;
    let mut both = vec![hold];
    if !rail.is_empty() {
        let bh = (h / rail.len() as f32).min(24.0);
        // the letter the list is at
        let here = w.tree.as_ref().and_then(|t| {
            let top = t.find("startg")?.rect.y + 30.0;
            rail.iter().copied().filter(|l| t.find(&format!("az:{l}")).is_some_and(|e| e.rect.y < top)).next_back()
        });
        // the wave has some weight: it runs after the cursor, and dies out where it was left
        let on = ui.hovered(hash("rail") << 3);
        let over = ui.to("rail/h", on as u8 as f32, if on { 200.0 } else { 650.0 }, Ease::Glide);
        let was = ui.scroll_state("rail/y").0;
        let wave = ui.trail("rail/y", w.mouse.filter(|_| on).map_or(was, |m| m.1), 0.35);
        let mut r = col(rail
            .into_iter()
            .map(|l| {
                let (dim, lit) = (if here == Some(l) { t.accent } else { t.dim }, t.accent.mix(t.fg, 0.35));
                // a wave under the cursor: the letters near it grow and lean out
                draw(move |p, r, _, _| {
                    let k = if over > 0.0 { over * (-((r.mid().1 - wave) / 27.0).powi(2)).exp() } else { 0.0 };
                    let (f, (x, y)) = (Font { size: 11.0, weight: 600, lh: 1.0, align: 1, ..Font::default() }, r.mid());
                    p.moved(-6.0 * k, 0.0, 1.0 + 0.8 * k, 1.0 + 0.8 * k, x, y, || p.text(&l.to_string(), f, rect(r.x, y - 5.5, r.w, 11.0), dim.mix(lit, k)));
                })
                .h(bh)
                .key(format!("rail:{l}"))
                .hover(move |a, e, on| if on { slide(a, e.win, l) })
                .click(move |a, e| slide(a, e.win, l))
            })
            .collect())
        .w(20.0)
        .h(h)
        .key("rail")
        .hover(|_, _, _| {});
        r.justify = Ju::Between;
        both.push(r);
    }
    let folders = ["Documents", "Downloads", "Pictures", "Music", "Videos"].map(|n| {
        chip(t, n, Tone::Plain).bg(color::NONE).color(t.dim).hcolor(t.fg).hbg(t.card_hi).key(format!("sf:{n}")).click(move |a, _| {
            let p = folder(n);
            a.open(&p);
            panel::close(a, "folder");
        })
    });
    let foot = row(vec![row(vec![ico("user", 17.0)]).center().sq(28.0).radius(14.0).bg(t.card_hi), text(env("USERNAME")).bold().grow(1.0), row(folders.into()).gap(2.0)]).gap(10.0).pad(0.0, 4.0);
    col(vec![search, row(both).align(Al::Start).gap(6.0), foot]).gap(8.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_search_prefers() {
        let s = |n: &str, q: &str| score(n, q, true).unwrap_or(-1.0);
        assert_eq!(s("Steam", "steam"), 1000.0);
        assert!(s("Steam", "ste") > s("Epic Steam", "ste"));
        assert_eq!((s("Visual Studio Code", "vsc"), s("Adobe After Effects", "ae")), (600.0, 520.0));
        assert!(s("Photoshop", "phtsp") > 0.0 && s("Photoshop", "xyz") < 0.0 && s("Paint", "nt") < 0.0);
        assert_eq!(s("Libertà", "liberta"), 1000.0);
        assert!(score("Display", "play", false).is_none());
    }
}
