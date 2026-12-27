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
fn parse(n: &Value) -> Note {
    let mut t = texts(n["xml"].as_str().unwrap_or("")).into_iter();
    Note { id: n["id"].as_i64().unwrap_or(0), time: n["time"].as_f64().unwrap_or(0.0), app_id: n["app"].as_str().unwrap_or("").into(), title: t.next().unwrap_or_default(), body: t.collect::<Vec<_>>().join(" · ") }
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
        let mut fresh: Vec<Note> = a.notes.all.iter().filter(|n| n.id > last).cloned().collect();
        fresh.reverse();
        if a.cfg.uses(a.cfg.nimbus_banners) {
            // with Do not disturb on (from here or from Windows) they only wait in the list
            a.ask("dndget", json!({}), move |a, r| {
                if r != Ok(Value::Bool(true)) {
                    for n in fresh {
                        let app = label(a, &n.app_id);
                        toast::show(a, app, n.app_id, n.title, n.body);
                    }
                }
            });
        }
    }
    if a.panel.open.is_some() && a.panel.tab == "notifs" {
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

pub fn view(a: &App, i: usize) -> El {
    let (t, z) = (&a.ptheme, a.wins[i].z);
    let head = row(vec![
        text("Notifications").size(14.0).bold().grow(1.0),
        chip(t, "Do not disturb", if a.sys.dnd == Some(true) { Tone::Hot } else { Tone::Plain }).key("dnd").click(|a, _| sysctl::flip(a, "dnd")),
        chip(t, "Settings", Tone::Plain).key("nset").click(|a, _| {
            a.open("ms-settings:notifications");
            panel::close(a, "Windows settings")
        }),
        chip(t, "Clear all", Tone::Plain).key("nclear").click(|a, _| {
            let ids: Vec<i64> = a.notes.all.iter().map(|n| n.id).collect();
            dismiss(a, &ids)
        }),
    ])
    .gap(8.0)
    .min_h(30.0);
    let list = if a.notes.all.is_empty() {
        empty(t, Some("bell"), "You're all caught up").h(180.0)
    } else {
        let one = |n: &Note| {
            let (id, app) = (n.id, n.app_id.clone());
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
                    start::launch(a, &app);
                    panel::close(a, "notification")
                })
        };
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
    fn names_of_apps() {
        assert_eq!(pretty("Microsoft.WindowsStore_8wekyb3d8bbwe!App"), "WindowsStore");
        assert_eq!(pretty(r"{6D809377}\Foo\Bar.exe"), "Bar");
        assert_eq!(pretty("com.squirrel.Discord.Discord"), "Discord");
    }
}
