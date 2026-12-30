//! Controls: the tiles, the sound of each app, the Wi-Fi networks
use crate::app::App;
use crate::color::*;
use crate::gfx::rect;
use crate::home::win_page;
use crate::kit::*;
use crate::sysctl::*;
use crate::theme::{Controls, Theme};
use crate::ui::*;
use crate::*;
use serde_json::json;

pub fn view(a: &App, i: usize, _ui: &Ui) -> El {
    match a.panel.view {
        "wifi" => networks(a),
        "audio" => audio(a, i),
        "bt" => bluetooth(a),
        _ => tiles(a, i),
    }
}
/// a small button inside a tile
fn more(t: &Theme, key: &str, f: impl Fn(&mut App) + 'static) -> El {
    row(vec![ico("right", 15.0)]).center().w(20.0).h(26.0).radius(8.0).color(t.dim).hcolor(t.fg).hbg(t.card_hi).key(format!("more:{key}")).named(match key { "wifi" => "More about Wi-Fi", "bt" => "More about Bluetooth", "night" => "More about Night light", "dnd" => "More about Do not disturb", _ => "More" }).click(move |a, _| f(a))
}
pub fn tile(t: &Theme, key: &str, icon: &str, title: &str, s: String, on: bool, go: Option<El>) -> El {
    let mut v = vec![tog(t, icon, on), col(vec![text(title).size(12.5).bold().lh(1.3), sub(t, s).color(t.dim).lh(1.3)]).grow(1.0)];
    let gap = if go.is_some() { 7.0 } else { 10.0 };
    v.extend(go);
    let e = row(v).gap(gap).pad(9.0, 11.0).min_h(62.0).radius(t.radius(18.0)).press(0.97).lit(glow(t)).key(format!("tile:{key}")).when(matches!(key, "wifi" | "bt" | "dark" | "night" | "dnd"), |e| e.state(on));
    match (on, t.ctl) {
        (true, Controls::Glyph) => e.bg(t.card_hi).hbg(t.card_hi),
        (_, Controls::Outline) => e.ring(0.0, if on { t.fg.a(0.5) } else { t.rim }).hbg(t.card_hi),
        (true, _) => e.bg(t.accent.a(0.15)).hbg(t.accent.a(0.23)),
        _ => e.bg(t.card).hbg(t.card_hi),
    }
}
pub fn onoff(v: Option<bool>, none: &str) -> String {
    v.map_or(none, |v| if v { "On" } else { "Off" }).into()
}
fn tiles(a: &App, i: usize) -> El {
    let (t, s, z) = (&a.ptheme, &a.sys, a.wins[i].z);
    let on = |v: Option<bool>| v == Some(true);
    let page = |p: &'static str| move |a: &mut App| win_page(a, p);
    let r = a.screens[a.wins[i].screen].r;
    let eth = s.stats.as_ref().is_some_and(|s| s.ethernet);
    let wifi = if on(s.wifi) && !s.ssid.is_empty() { s.ssid.clone() } else { onoff(s.wifi, "Not available") };
    let all = vec![
        tile(t, "wifi", "wifi", "Wi-Fi", wifi, on(s.wifi), Some(more(t, "wifi", |a| {
            panel::page(a, "wifi");
            sysctl::wifi(a);
        })))
        .click(|a, _| radio(a, "wifi"))
        .right(|a, _| win_page(a, "ms-settings:network-wifi")),
        tile(t, "bt", "bt", "Bluetooth", onoff(s.bt, "Not available"), on(s.bt), Some(more(t, "bt", |a| {
            a.sys.bt_all = None;
            panel::page(a, "bt");
            bt_devices(a);
        }))).click(|a, _| radio(a, "bt")).right(|a, _| win_page(a, "ms-settings:bluetooth")),
        tile(t, "eth", "eth", "Ethernet", if eth { "Connected" } else { "Not connected" }.into(), eth, None).click(|a, _| win_page(a, "ms-settings:network-ethernet")),
        tile(t, "dark", "moon", "Dark mode", onoff(s.dark, "–"), on(s.dark), None).click(|a, _| set_dark(a)),
        tile(t, "night", "night", "Night light", onoff(s.night, "Settings"), on(s.night), Some(more(t, "night", page("ms-settings:nightlight")))).click(|a, _| flip(a, "night")),
        tile(t, "dnd", "dnd", "Do not disturb", onoff(s.dnd, "Settings"), on(s.dnd), Some(more(t, "dnd", page("ms-settings:notifications")))).click(|a, _| flip(a, "dnd")),
        tile(t, "shot", "crop", "Screenshot", "Pick an area".into(), false, None).click(|a, _| win_page(a, "ms-screenclip:")),
        tile(t, "rec", "rec", "Record", "Screen video".into(), false, None).click(|a, _| {
            panel::close(a, "record");
            a.after(250.0, |a| a.tell("keys", json!({ "vks": [0x5b, 0x12, 0x52] })));
        }),
        tile(t, "display", "monitor", "Display", format!("{}×{}", r[2] - r[0], r[3] - r[1]), false, None).click(|a, _| win_page(a, "ms-settings:display")),
    ];
    let mut left = vec![grid(3, all).gap(8.0)];
    let mut bats: Vec<(&str, String, i64, bool)> = a.d.battery.iter().map(|b| ("battery", "This PC".to_string(), b.0 as i64, b.1)).collect();
    for (n, p) in &s.bats {
        let l = n.to_lowercase();
        bats.push((if l.contains("mouse") || l.contains("mx ") { "zap" } else { "headphones" }, n.clone(), *p, false));
    }
    if !bats.is_empty() {
        let one = |(ic, n, p, ch): (&str, String, i64, bool)| {
            row(vec![ico(ic, 16.0), text(n).size(11.5).max_w(150.0), text(format!("{p}%{}", if ch { " ⚡" } else { "" })).size(11.5).bold()]).gap(7.0).pad(6.0, 11.0).radius(t.radius(99.0)).bg(t.card).when(p <= 20, |e| e.color(t.red))
        };
        left.push(row(bats.into_iter().take(4).map(one).collect()).gap(8.0));
    }
    let mut right = vec![
        row(vec![text("Sound").size(14.0).bold().grow(1.0), chip(t, "Output and mixer", Tone::Plain).key("audio").click(|a, _| {
            panel::page(a, "audio");
            outputs(a);
            sysctl::sessions(a);
        })])
        .min_h(30.0),
        level(t, "vol", "vol", s.vol, set_volume),
    ];
    right.extend(microphone(a));
    if !s.sessions.is_empty() {
        let one = |x: &Session| app_line(a, x, z);
        right.push(stack(vec![col(s.sessions.iter().map(one).collect()).gap(8.0)]).max_h(128.0).scroll_y("mixmini"));
    }
    if let Some(b) = s.bright {
        right.push(space());
        right.push(text("Brightness").bold());
        right.push(level(t, "bright", "sun", b, set_bright));
    }
    row(vec![col(left).gap(8.0).grow(1.0), card(t, col(right).gap(9.0)).w(316.0)]).align(Al::Stretch).gap(10.0)
}
/// on or off, and who is listening
pub fn microphone(a: &App) -> Option<El> {
    let (t, s) = (&a.ptheme, &a.sys);
    let off = s.mic_mute?;
    let say = if off { "Off".into() } else if s.mic.is_empty() { "On".into() } else { format!("Used by {}", s.mic.join(", ")) };
    Some(row(vec![ico(if off { "micoff" } else { "mic" }, 15.0).color(if off { t.red } else { t.dim }), text("Microphone").size(12.0).grow(1.0), sub(t, say).color(if off { t.red } else { t.dim }).max_w(130.0)]).gap(10.0).pad(4.0, 6.0).mar(0.0, -6.0, 0.0, -6.0).radius(t.radius(9.0)).hbg(t.card_hi).key("microw").state(!off).click(|a, _| flip_mic(a)))
}
/// an app that plays: a press on its icon mutes it
pub fn app_line(a: &App, x: &Session, z: f32) -> El {
    let t = &a.ptheme;
    let pid = x.pid;
    let ic = app_icon(a, x, 20.0, z).opacity(if x.mute { 0.35 } else { 1.0 });
    row(vec![
        row(vec![ic]).center().sq(28.0).radius(t.radius(8.0)).hbg(t.card_hi).key(format!("sm:{pid}")).named(format!("Mute {}", x.name)).state(x.mute).click(move |a, _| app_mute(a, pid)),
        text(&x.name).size(11.5).w(78.0),
        app_level(t, x),
    ])
    .gap(8.0)
}
fn app_icon(a: &App, x: &Session, size: f32, z: f32) -> El {
    let n = (size * z).round();
    a.icons.get(&x.exe, n as u32, false).map_or_else(|| ico("music", 17.0), |p| gfx_pic(&p, n / z))
}
fn gfx_pic(p: &gfx::Img, s: f32) -> El {
    pic(p, s, s)
}
fn app_level(t: &Theme, x: &Session) -> El {
    let (pid, v) = (x.pid, x.vol);
    row(vec![slider(t, &format!("sv:{pid}"), v / 100.0, true, None, move |a, v, ph| {
        if ph != Phase::Up {
            set_app_volume(a, pid, (v * 100.0).round())
        }
    }).named(format!("Volume of {}", x.name)), text(format!("{v:.0}%")).size(11.0).color(t.dim).end().w(34.0)])
    .gap(8.0)
    .grow(1.0)
    .wheel(move |a, e| set_app_volume(a, pid, (v + if e.delta > 0.0 { 2.0 } else { -2.0 }).clamp(0.0, 100.0)))
}
fn head(t: &Theme, title: &str, link: &str, to: &'static str) -> El {
    row(vec![
        ibtn(t, "left", 17.0).key("back").click(|a, _| panel::page(a, "")),
        text(title).size(14.0).bold().grow(1.0),
        chip(t, link, Tone::Plain).key("winpage").click(move |a, _| win_page(a, to)),
    ])
    .gap(8.0)
    .min_h(30.0)
}
/// a line one can choose: a network, an output
pub fn net(t: &Theme, on: bool, v: Vec<El>) -> El {
    let e = row(v).gap(10.0).pad(10.0, 12.0).radius(t.radius(13.0)).ring(0.0, if t.ctl == Controls::Outline { t.rim } else { NONE });
    if on { e.bg(t.accent_bg).color(t.accent_fg) } else { e.bg(t.card).hbg(t.card_hi).lit(glow(t)) }
}
pub fn network(a: &App, n: &Net) -> El {
    let (t, s) = (&a.ptheme, &a.sys);
    let here = n.ssid == s.ssid;
    let say = if s.joining == n.ssid { "Connecting…" } else if here { "Connected" } else if n.open { "Open" } else if n.saved { "Saved" } else { "" };
    let mut v = vec![ico("wifi", 18.0).opacity(0.35 + n.signal / 150.0), text(&n.ssid).grow(1.0), text(say).size(11.0).opacity(0.7)];
    if !n.open {
        v.push(ico("lock", 14.0).opacity(0.6));
    }
    let n = n.clone();
    net(t, here, v).key(format!("net:{}", n.ssid)).click(move |a, _| join(a, &n))
}
fn networks(a: &App) -> El {
    let (t, s) = (&a.ptheme, &a.sys);
    let list = match &s.nets {
        None => empty(t, None, "Looking for networks…").h(170.0),
        Some(n) if n.is_empty() => empty(t, None, "No networks found (is Wi-Fi off?)").h(170.0),
        Some(n) => {
            let one = |n: &Net| network(a, n);
            stack(vec![grid(3, n.iter().map(one).collect()).gap(8.0)]).max_h(210.0).scroll_y("wifi")
        }
    };
    col(vec![head(t, "Wi-Fi networks", "Windows settings", "ms-settings:network-wifi"), list]).gap(8.0)
}
/// headphones and speakers, to connect or let go with a press
fn bluetooth(a: &App) -> El {
    let (t, s) = (&a.ptheme, &a.sys);
    let list = match &s.bt_all {
        _ if s.bt == Some(false) => empty(t, None, "Bluetooth is off").h(170.0),
        None => empty(t, None, "Looking for devices\u{2026}").h(170.0),
        Some(v) if v.is_empty() => empty(t, None, "No headphones or speakers yet: pair them in Windows settings").h(170.0),
        Some(v) => {
            let one = |(name, on): &(String, bool)| {
                let (n, on) = (name.clone(), *on);
                let pct = s.bats.iter().find(|b| b.0 == n).map(|b| format!("{}%  ", b.1)).unwrap_or_default();
                let say = if s.bt_busy == n { "One moment\u{2026}".to_string() } else if on { format!("{pct}Connected") } else { "Connect".into() };
                net(t, on, vec![ico("headphones", 18.0), text(name).grow(1.0), text(say).size(11.0).opacity(0.75)]).key(format!("btd:{n}")).state(on).click(move |a, _| bt_connect(a, &n, !on))
            };
            stack(vec![grid(2, v.iter().map(one).collect()).gap(8.0)]).max_h(210.0).scroll_y("btlist")
        }
    };
    col(vec![head(t, "Headphones and speakers", "Windows settings", "ms-settings:bluetooth"), list]).gap(8.0)
}
/// where the sound comes out: a press changes it
pub fn outputs_list(a: &App) -> Vec<El> {
    let (t, s) = (&a.ptheme, &a.sys);
    let outs = s.outs.iter().map(|(id, name, on)| {
        let id = id.clone();
        let mut v = vec![ico("vol", 17.0), text(name).grow(1.0)];
        if *on {
            v.push(ico("check", 16.0));
        }
        net(t, *on, v).key(format!("out:{id}")).click(move |a, _| {
            a.ask("setoutput", json!({ "id": id }), |a, _| outputs(a));
        })
    });
    outs.collect()
}
fn audio(a: &App, i: usize) -> El {
    let (t, s, z) = (&a.ptheme, &a.sys, a.wins[i].z);
    let outs = outputs_list(a);
    let mix = s.sessions.iter().map(|x| {
        let pid = x.pid;
        row(vec![app_icon(a, x, 22.0, z), text(&x.name).w(130.0), app_level(t, x), ibtn(t, if x.mute { "mute" } else { "vol" }, 17.0).color(if x.mute { t.faint } else { t.fg }).key(format!("sm:{pid}")).named(format!("Mute {}", x.name)).state(x.mute).click(move |a, _| app_mute(a, pid))]).gap(10.0)
    });
    let mix: Vec<El> = mix.collect();
    let part = |l: &str, v: Vec<El>, none: &str, k: &str| {
        let e = if v.is_empty() { empty(t, None, none).h(80.0) } else { stack(vec![col(v).gap(6.0)]).max_h(170.0).scroll_y(k) };
        col(vec![lbl(t, l), e]).gap(8.0)
    };
    let _ = rect(0.0, 0.0, 0.0, 0.0);
    col(vec![
        head(t, "Sound", "Windows mixer", "ms-settings:apps-volume"),
        row(vec![part("Play through", outs, "No outputs", "outs").w(300.0), part("Volume of each app", mix, "No app is playing audio", "mix").grow(1.0)]).align(Al::Start).gap(20.0),
    ])
    .gap(8.0)
}
