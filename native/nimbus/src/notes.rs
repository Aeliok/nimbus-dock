//! Windows' notifications: the list, the badges, the ones that have just come
use crate::app::App;
use crate::color::*;
use crate::kit::*;
use crate::ui::*;
use crate::*;
use serde_json::{json, Value};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    pub id: i64,
    pub time: f64,
    pub app_id: String,
    pub title: String,
    pub body: String,
    /// what a press on it tells the app, and how
    pub launch: String,
    pub to: To,
    pub buttons: Vec<Button>,
    pub inputs: Vec<Input>,
    /// a call, an alarm, a reminder: it waits for an answer
    pub stays: bool,
    pub long: bool,
}
/// who hears of a press
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum To {
    #[default]
    App,
    /// an address, opened by whoever opens such ones
    Page,
    /// "later" and "close", which Nimbus does by itself
    Windows,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Button {
    pub label: String,
    pub args: String,
    pub to: To,
    /// the line or the list it goes with
    pub input: String,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Input {
    pub id: String,
    pub hint: String,
    /// a list to choose from, else a line to write in
    pub choices: Vec<(String, String)>,
    pub first: usize,
}
#[derive(Default)]
pub struct Notes {
    pub all: Vec<Note>,
    pub badge: bool,
    last: Option<i64>,
    sig: String,
}
pub fn start(a: &mut App) {
    a.work.every(2000.0, poll);
}
/// a name for an app that has none in Start
pub fn pretty(id: &str) -> String {
    let s = id.to_lowercase();
    for (k, n) in [("spotify", "Spotify"), ("chrome", "Chrome"), ("msedge", "Edge"), ("firefox", "Firefox"), ("resona", "Resona")] {
        if s.contains(k) {
            return n.into();
        }
    }
    if s.starts_with("308046b0af4a39cb") {
        return "Firefox".into();
    }
    let p = id.split('!').next().unwrap_or(id);
    let p = match p.rsplit_once('_') {
        Some((l, r)) if r.len() == 13 && r.chars().all(|c| c.is_ascii_alphanumeric()) => l,
        _ => p,
    };
    let p = sys::base(p);
    let p = if p.to_lowercase().ends_with(".exe") { &p[..p.len() - 4] } else { p };
    p.split('.').rfind(|x| !x.is_empty()).unwrap_or(id).to_string()
}
pub fn label(a: &App, id: &str) -> String {
    a.start.name_of(id).map_or_else(|| pretty(id), String::from)
}
fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut r = s;
    while let Some(i) = r.find('&') {
        out.push_str(&r[..i]);
        r = &r[i..];
        let Some(e) = r.find(';').filter(|e| *e < 12) else {
            out.push('&');
            r = &r[1..];
            continue;
        };
        let k = &r[1..e];
        let c = match k {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => k.strip_prefix('#').and_then(|n| n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())).and_then(char::from_u32),
        };
        match c {
            Some(c) => out.push(c),
            None => out.push_str(&r[..=e]),
        }
        r = &r[e + 1..];
    }
    out + r
}
/// the texts of a notification as Windows keeps it
fn texts(xml: &str) -> Vec<String> {
    let mut v = Vec::new();
    let Some(from) = xml.find("<binding") else { return v };
    let to = xml.rfind("</binding>").unwrap_or(xml.len()).max(from);
    let mut r = &xml[from..to];
    while let Some(i) = r.find("<text") {
        r = &r[i + 5..];
        let Some(e) = r.find('>') else { break };
        let empty = r[..e].ends_with('/');
        let tag = r.starts_with([' ', '>', '/', '\t', '\n', '\r']);
        r = &r[e + 1..];
        if empty || !tag {
            continue;
        }
        let Some(e) = r.find("</text>") else { break };
        let s = match r[..e].trim().strip_prefix("<![CDATA[") {
            Some(c) => c.trim_end_matches("]]>").trim().to_string(),
            None => unescape(&r[..e]).trim().to_string(),
        };
        if !s.is_empty() {
            v.push(s);
        }
        r = &r[e..];
    }
    v
}
/// where a tag ends: a ">" may also be inside the quotes
fn end(r: &str) -> Option<usize> {
    let mut q = None;
    for (i, c) in r.char_indices() {
        match q {
            None if c == '>' => return Some(i),
            None if matches!(c, '"' | '\'') => q = Some(c),
            Some(x) if x == c => q = None,
            _ => {}
        }
    }
    None
}
/// the tags of that name, each with what comes after it, up to the next one
fn tags<'a>(xml: &'a str, name: &str) -> Vec<(&'a str, &'a str)> {
    let open = format!("<{name}");
    let mut v = Vec::new();
    let mut r = xml;
    while let Some(i) = r.find(&open) {
        r = &r[i + open.len()..];
        if !r.starts_with([' ', '>', '/', '\t', '\n', '\r']) {
            continue;
        }
        let Some(e) = end(r) else { break };
        let rest = &r[e + 1..];
        v.push((&r[..e], &rest[..rest.find(&open).unwrap_or(rest.len())]));
        r = rest;
    }
    v
}
fn attr(tag: &str, name: &str) -> String {
    let mut r = tag;
    while let Some(i) = r.find(name) {
        let start = i == 0 || r[..i].ends_with(char::is_whitespace);
        r = &r[i + name.len()..];
        let Some(v) = r.trim_start().strip_prefix('=').map(str::trim_start).filter(|_| start) else { continue };
        let Some(q) = v.chars().next().filter(|c| matches!(c, '"' | '\'')) else { continue };
        return unescape(v[1..].split(q).next().unwrap_or(""));
    }
    String::new()
}
fn to(kind: &str) -> To {
    match kind {
        "protocol" => To::Page,
        "system" => To::Windows,
        _ => To::App,
    }
}
/// its buttons, and what one can write or choose
fn acts(xml: &str) -> (Vec<Button>, Vec<Input>) {
    let Some(a) = xml.find("<actions").map(|i| &xml[i..]) else { return Default::default() };
    let input = |(t, body): (&str, &str)| {
        let body = body.split("</input").next().unwrap_or("");
        let choices: Vec<_> = if attr(t, "type") == "selection" && !t.ends_with('/') { tags(body, "selection").iter().map(|(c, _)| (attr(c, "id"), attr(c, "content"))).collect() } else { vec![] };
        let first = choices.iter().position(|c| c.0 == attr(t, "defaultInput")).unwrap_or(0);
        Input { id: attr(t, "id"), hint: attr(t, "placeHolderContent"), choices, first }
    };
    let button = |(t, _): (&str, &str)| {
        let (label, args) = (attr(t, "content"), attr(t, "arguments"));
        let label = match (label.as_str(), args.as_str()) {
            (l, _) if !l.is_empty() && !l.starts_with("ms-resource:") => l,
            (_, "snooze") => "Snooze",
            (_, "dismiss") => "Dismiss",
            _ => "Open",
        }
        .to_string();
        (attr(t, "placement") != "contextMenu").then_some(Button { label, args, to: to(&attr(t, "activationType")), input: attr(t, "hint-inputId") })
    };
    (tags(a, "action").into_iter().filter_map(button).collect(), tags(a, "input").into_iter().map(input).collect())
}
fn parse(n: &Value) -> Note {
    let xml = n["xml"].as_str().unwrap_or("");
    let top = tags(xml, "toast").first().map_or("", |t| t.0);
    let (buttons, inputs) = acts(xml);
    let mut t = texts(xml).into_iter();
    Note { id: n["id"].as_i64().unwrap_or(0), time: n["time"].as_f64().unwrap_or(0.0), app_id: n["app"].as_str().unwrap_or("").into(), title: t.next().unwrap_or_default(), launch: attr(top, "launch"), to: to(&attr(top, "activationType")), buttons, inputs, stays: matches!(attr(top, "scenario").as_str(), "alarm" | "reminder" | "incomingCall"), long: attr(top, "duration") == "long", body: t.collect::<Vec<_>>().join(" · ") }
}
fn newest(a: &App) -> i64 {
    a.notes.all.iter().map(|n| n.id).max().unwrap_or(0)
}
pub fn poll(a: &mut App) {
    a.ask("notifs", json!({}), |a, r| {
        if let Some(l) = r.ok().and_then(|v| v.as_array().cloned()) {
            read(a, &l);
        }
    });
}
pub fn read(a: &mut App, l: &[Value]) {
    let sig = format!("{:?}{:?}{}", l.iter().map(|n| (n["id"].as_i64(), n["time"].as_f64().map(|t| t as i64), n["xml"].as_str().map(str::len))).collect::<Vec<_>>(), a.cfg.dismissed.last(), a.cfg.notif_seen);
    if sig == a.notes.sig {
        return;
    }
    a.notes.sig = sig;
    a.notes.all = l.iter().filter(|n| !a.cfg.dismissed.contains(&n["id"].as_i64().unwrap_or(0))).map(parse).filter(|n| !n.title.is_empty() || !n.body.is_empty()).collect();
    let top = newest(a);
    a.notes.badge = top > a.cfg.notif_seen;
    // popups for what arrived since Nimbus started
    let last = a.notes.last.replace(top.max(a.notes.last.unwrap_or(0)));
    if let Some(last) = last.filter(|l| top > *l) {
        let xml = |id: i64| l.iter().find(|n| n["id"].as_i64() == Some(id)).map_or(Value::Null, |n| n["xml"].clone());
        let mut fresh: Vec<(Note, Value)> = a.notes.all.iter().filter(|n| n.id > last).map(|n| (n.clone(), xml(n.id))).collect();
        fresh.reverse();
        if a.cfg.uses(a.cfg.nimbus_banners) {
            // with Do not disturb on (from here or from Windows) they only wait in the list
            a.ask("dndget", json!({}), move |a, r| {
                if r != Ok(Value::Bool(true)) {
                    for (n, xml) in fresh {
                        // some apps can only be answered from Windows' own banner: those are left to it
                        a.ask("learn", json!({ "app": n.app_id, "xml": xml }), move |a, r| {
                            let r = r.unwrap_or(json!({ "answers": false }));
                            if r["left"] != true {
                                let app = label(a, &n.app_id);
                                toast::show(a, app, n, r["answers"] != false);
                            }
                        });
                    }
                }
            });
        }
    }
    if (a.panel.open.is_some() && a.panel.tab == "notifs") || a.pop.card() == "notifs" {
        seen(a);
    }
    a.dirty();
}
pub fn seen(a: &mut App) {
    a.notes.badge = false;
    let n = newest(a);
    if n > a.cfg.notif_seen {
        dock::save(a, json!({ "notifSeen": n }));
    }
}
fn dismiss(a: &mut App, ids: &[i64]) {
    a.notes.all.retain(|n| !ids.contains(&n.id));
    let mut all = a.cfg.dismissed.clone();
    all.extend(ids);
    let from = all.len().saturating_sub(400);
    dock::save(a, json!({ "dismissedNotifs": all[from..] }));
}

pub fn clear(a: &mut App) {
    let ids: Vec<i64> = a.notes.all.iter().map(|n| n.id).collect();
    dismiss(a, &ids)
}
/// a notification: a press opens it
pub fn line(a: &App, z: f32, n: &Note) -> El {
    let t = &a.ptheme;
        let (id, me) = (n.id, n.clone());
        let name = label(a, &n.app_id);
        let words = col(vec![
            row(vec![sub(t, &name).grow(1.0), sub(t, sys::ago(n.time))]).gap(6.0),
            text(&n.title).bold(),
            text(&n.body).size(11.5).lh(1.35).color(t.dim).lines(2),
        ])
        .gap(1.0)
        .grow(1.0);
        let ic = icon_box(a, &format!("shell:AppsFolder\\{}", n.app_id), 30.0, z, 9.0, &first(&name));
        row(vec![ic, words, cross(18.0).key(format!("ndis:{id}")).click(move |a, _| dismiss(a, &[id]))])
            .align(Al::Start)
            .gap(11.0)
            .pad(10.0, 12.0)
            .radius(t.radius(14.0))
            .bg(t.card)
            .lit(glow(t))
            .hbg(t.card_hi)
            .ring(0.0, if t.ctl == theme::Controls::Outline { t.rim } else { NONE })
            .key(format!("note:{id}"))
            .click(move |a, _| {
                pop::hide(a);
                panel::close(a, "notification");
                let me = me.clone();
                a.ask("answers", json!({ "app": me.app_id }), move |a, r| toast::open(a, &me, me.to, &me.launch, Default::default(), r.is_ok_and(|v| v != false)))
            })
}
pub fn view(a: &App, i: usize) -> El {
    let (t, z) = (&a.ptheme, a.wins[i].z);
    let head = row(vec![
        text("Notifications").size(14.0).bold().grow(1.0),
        chip(t, "Do not disturb", if a.sys.dnd == Some(true) { Tone::Hot } else { Tone::Plain }).key("dnd").click(|a, _| sysctl::flip(a, "dnd")),
        chip(t, "Settings", Tone::Plain).key("nset").click(|a, _| {
            a.open("ms-settings:notifications");
            panel::close(a, "Windows settings")
        }),
        chip(t, "Clear all", Tone::Plain).key("nclear").click(|a, _| clear(a)),
    ])
    .gap(8.0)
    .min_h(30.0);
    let list = if a.notes.all.is_empty() {
        empty(t, Some("bell"), "You're all caught up").h(180.0)
    } else {
        let one = |n: &Note| line(a, z, n);
        stack(vec![grid(2, a.notes.all.iter().take(40).map(one).collect()).gap(8.0)]).h(230.0).scroll_y("nlist")
    };
    col(vec![head, list]).gap(8.0)
}
pub fn first(s: &str) -> String {
    s.chars().next().unwrap_or('?').to_string()
}
/// the small × that shows up on a note under the mouse
pub fn cross(size: f32) -> El {
    row(vec![ico("x", size - 4.0)]).center().sq(size).radius(6.0).hbg(rgb(0xff453a)).hcolor(white(1.0)).on_hover()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_a_notification_says() {
        let x = r#"<toast launch="a>b"><visual><binding template="ToastGeneric"><text id="1">Ciao &amp; &#x41;</text><image src=""/><text/><text><![CDATA[a <b>]]></text><text>uno</text></binding></visual><actions/></toast>"#;
        assert_eq!(texts(x), ["Ciao & A", "a <b>", "uno"]);
        assert!(texts("").is_empty() && texts("<binding").is_empty());
    }
    #[test]
    fn what_can_be_answered() {
        let x = r#"<toast scenario="reminder" launch="chat=1&amp;x>2" activationType="foreground"><visual><binding><text>Ciao</text></binding></visual><actions>
            <input id="box" type="text" placeHolderContent="Rispondi"/><input id="t" type="selection" defaultInput="15"><selection id="5" content="5 min"/><selection id="15" content="15 min"/></input>
            <action content="Invia" arguments="reply" hint-inputId="box"/><action content="Apri" activationType="protocol" arguments="https://a.b"/><action content="" activationType="system" arguments="snooze" hint-inputId="t"/><action placement="contextMenu" content="No" arguments="z"/></actions></toast>"#;
        let n = parse(&json!({ "id": 1, "xml": x }));
        assert_eq!((n.launch.as_str(), n.stays, n.title.as_str()), ("chat=1&x>2", true, "Ciao"));
        assert_eq!(n.buttons.iter().map(|b| (b.label.as_str(), b.to, b.input.as_str())).collect::<Vec<_>>(), [("Invia", To::App, "box"), ("Apri", To::Page, ""), ("Snooze", To::Windows, "t")]);
        assert_eq!((n.inputs[0].hint.as_str(), n.inputs[1].choices.len(), n.inputs[1].first), ("Rispondi", 2, 1));
        assert!(parse(&json!({ "xml": "<toast" })).buttons.is_empty());
    }
    #[test]
    fn names_of_apps() {
        assert_eq!(pretty("Microsoft.WindowsStore_8wekyb3d8bbwe!App"), "WindowsStore");
        assert_eq!(pretty(r"{6D809377}\Foo\Bar.exe"), "Bar");
        assert_eq!(pretty("com.squirrel.Discord.Discord"), "Discord");
    }
}
