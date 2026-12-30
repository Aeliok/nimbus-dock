//! Shut down, restart, sleep, lock, sign out: now or later
use crate::app::App;
use crate::kit::*;
use crate::sys::{now_ms, uptime, When};
use crate::theme::Controls;
use crate::ui::*;
use crate::*;
use serde_json::json;

const ACTS: [(&str, &str, &str, bool); 5] = [("shutdown", "power", "Shut down", true), ("restart", "restart", "Restart", true), ("sleep", "moon", "Sleep", false), ("lock", "lock", "Lock", false), ("logout", "logout", "Sign out", true)];
/// important actions are asked twice, not in one go
pub const CONFIRM: f64 = 450.0;
#[derive(Default)]
pub struct Power {
    sure: Option<(&'static str, f64)>,
}
pub fn run(a: &mut App, what: &str) {
    match what {
        "shutdown" => a.exec("shutdown", &["/s", "/t", "0"]),
        "restart" => a.exec("shutdown", &["/r", "/t", "0"]),
        "logout" => a.exec("shutdown", &["/l"]),
        "lock" => a.exec("rundll32.exe", &["user32.dll,LockWorkStation"]),
        // through the helper: the usual rundll32 command hibernates instead, where hibernation is on
        "sleep" => a.tell("sleep", json!({})),
        "upoff" => a.tell("updateand", json!({ "restart": false })),
        "uprestart" => a.tell("updateand", json!({ "restart": true })),
        _ => {}
    }
}
/// when the PC will turn off by itself: not if it has been turned off since that was asked
fn later(a: &App) -> Option<f64> {
    let s = a.cfg.raw.get("shutdown")?;
    let (at, asked, now) = (s["at"].as_f64()?, s["asked"].as_f64()?, now_ms());
    (at > now && now - asked <= uptime() * 1000.0).then_some(at)
}
fn press(a: &mut App, id: &'static str, confirm: bool) {
    let now = a.now();
    if confirm {
        match a.set.power.sure {
            Some((s, at)) if s == id => {
                if now - at < CONFIRM {
                    return;
                }
            }
            _ => {
                a.set.power.sure = Some((id, now));
                a.after(3000.0, move |a| {
                    if a.set.power.sure == Some((id, now)) {
                        a.set.power.sure = None;
                        a.dirty();
                    }
                });
                return;
            }
        }
    }
    a.set.power.sure = None;
    pop::hide(a);
    panel::close(a, "power");
    run(a, id);
}
fn act(a: &App, (id, icon, label, confirm): (&'static str, &str, &str, bool), s: f32) -> El {
    let t = &a.ptheme;
    let sure = a.set.power.sure.is_some_and(|s| s.0 == id);
    let c = row(vec![ico(icon, s * 0.42)]).center().sq(s).radius(s / 2.0).press(0.95).lit(glow(t)).key(format!("pw:{id}")).named(if sure { format!("Confirm: {label}") } else { label.to_string() });
    let c = match t.ctl {
        Controls::Glyph | Controls::Outline => c.hbg(t.card_hi).when(sure, |e| e.color(t.red)).when(t.ctl == Controls::Outline, |e| e.ring(1.2, t.ring.unwrap_or(color::NONE))),
        _ if sure => c.bg(t.red).color(color::white(1.0)),
        _ => c.bg(t.tog_bg).hbg(t.fg.a(if t.light { 0.13 } else { 0.2 })),
    };
    let mut e = col(vec![c.click(move |a, _| press(a, id, confirm)), text(if sure { "Confirm" } else { label }).size(12.5).when(sure, |e| e.color(t.red))]).gap(10.0).grow(1.0);
    e.align = Al::Center;
    e
}
/// the five buttons, this large
pub fn acts(a: &App, s: f32) -> El {
    row(ACTS.map(|x| act(a, x, s)).into())
}
/// when the PC turns off by itself, and the buttons to choose it
pub fn by_itself(a: &App) -> (String, Vec<El>) {
    let t = &a.ptheme;
    let off = later(a);
    let chips = if off.is_some() {
        vec![chip(t, "Cancel", Tone::Blue).key("pwc").click(|a, _| {
            a.exec("shutdown", &["/a"]);
            dock::keep(a, "shutdown", json!({}));
        })]
    } else {
        [30, 60, 120]
            .map(|m: i32| {
                chip(t, &if m < 60 { format!("{m} min") } else { format!("{} h", m / 60) }, Tone::Plain).key(format!("pws{m}")).click(move |a, _| {
                    a.exec("shutdown", &["/s", "/t", &(m * 60).to_string()]);
                    dock::keep(a, "shutdown", json!({ "at": now_ms() + m as f64 * 60000.0, "asked": now_ms() }));
                })
            })
            .into()
    };
    let say = off.map_or("The PC turns off by itself".into(), |at| format!("The PC turns off at {}", When::at(at).hm()));
    (say, chips)
}
pub fn view(a: &App) -> El {
    let t = &a.ptheme;
    let mut main = acts(a, 62.0);
    if a.sys.updates {
        let up = |(id, l): (&'static str, &str)| {
            let sure = a.set.power.sure.is_some_and(|s| s.0 == id);
            chip(t, if sure { "Confirm" } else { l }, if sure { Tone::Hot } else { Tone::Blue }).pad(7.0, 14.0).key(format!("pw:{id}")).click(move |a, _| press(a, id, true))
        };
        main = col(vec![main, row(vec![ico("restart", 15.0).color(t.dim), sub(t, "Windows has updates ready").color(t.dim).grow(1.0), up(("upoff", "Update and shut down")), up(("uprestart", "Update and restart"))]).gap(8.0)]).gap(16.0);
    }
    let (say, chips) = by_itself(a);
    let mut info = col(vec![col(vec![text("Shut down later").bold(), sub(t, say)]), row(chips).gap(6.0), sub(t, format!("On for {}", monitor::up(uptime())))]).gap(12.0);
    info.justify = Ju::Center;
    row(vec![card(t, main).grow(1.0), card(t, info).w(230.0)]).align(Al::Stretch).gap(10.0)
}
