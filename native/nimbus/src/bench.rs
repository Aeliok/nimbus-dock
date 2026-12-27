//! For the checks: Nimbus draws into memory, on an isolated copy of the settings, and does what it reads from standard input,
//! one JSON object a line. Every command is answered with one line.
use crate::app::*;
use serde_json::{json, Value};
use std::io::{BufRead, Write};

pub fn listen(post: crate::work::Post) {
    std::thread::spawn(move || {
        for l in std::io::stdin().lock().lines().map_while(Result::ok) {
            post.send(crate::work::Msg::Line(l));
        }
        post.send(crate::work::Msg::Quit);
    });
}
fn say(v: Value) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{v}").and_then(|_| o.flush());
}
fn middle(a: &App, i: usize, key: &str, part: f32) -> Option<(f32, f32)> {
    let r = a.wins.get(i)?.tree.as_ref()?.find(key)?.rect;
    Some((r.x + r.w * part, r.mid().1))
}
pub fn line(a: &mut App, l: &str) {
    let Ok(v) = serde_json::from_str::<Value>(l) else { return say(json!({ "error": "not JSON" })) };
    let i = v["win"].as_u64().unwrap_or(0) as usize;
    let f = |k: &str| v[k].as_f64().map(|x| x as f32);
    if i >= a.wins.len() {
        return say(json!({ "error": "no such window" }));
    }
    // a place: by name, or in layout units
    let at = v["key"].as_str().and_then(|k| middle(a, i, k, f("part").unwrap_or(0.5))).or_else(|| Some((f("x")?, f("y")?)));
    let mut out = json!({ "ok": true });
    match v["do"].as_str().unwrap_or("") {
        "wait" => {
            a.after(f("ms").unwrap_or(0.0) as f64, |_| say(json!({ "ok": true })));
            return;
        }
        "shot" => {
            a.render(i);
            let ok = a.wins[i].last.as_ref().is_some_and(|p| std::fs::write(v["path"].as_str().unwrap_or("shot.png"), crate::images::png(p)).is_ok());
            out = json!({ "ok": ok, "z": a.wins[i].z });
        }
        "time" => {
            // how long a frame takes, everything included
            let n = 60;
            let t = std::time::Instant::now();
            (0..n).for_each(|_| a.render(i));
            out = json!({ "ms": t.elapsed().as_secs_f64() * 1000.0 / n as f64 });
        }
        "move" | "click" | "right" | "middle" | "wheel" | "down" | "up" => {
            let Some((x, y)) = at.or(a.wins[i].mouse.filter(|_| v["key"].is_null())) else { return say(json!({ "error": "not there" })) };
            a.mouse_move(i, x, y);
            match v["do"].as_str().unwrap_or("") {
                "click" => {
                    a.mouse_down(i);
                    a.mouse_up(i);
                }
                "down" => a.mouse_down(i),
                "up" => a.mouse_up(i),
                "right" => a.mouse_other(i, false),
                "middle" => a.mouse_other(i, true),
                "wheel" => a.mouse_wheel(i, f("delta").unwrap_or(-1.0)),
                _ => {}
            }
        }
        "leave" => a.mouse_leave(i),
        "press" => crate::dock::key(a, i, v["vk"].as_u64().unwrap_or(0) as u16, false),
        "type" => v["text"].as_str().unwrap_or("").encode_utf16().for_each(|c| crate::dock::typed(a, i, c)),
        "event" => crate::dock::event(a, v["name"].as_str().unwrap_or(""), v["data"].clone()),
        "cfg" => crate::dock::save(a, v["set"].clone()),
        "demo" => demo(a, &v),
        "where" => out = json!({ "at": at }),
        "quit" => a.quit = true,
        d => out = crate::dock::check(a, d, &v),
    }
    say(out);
}
/// made-up content for the pictures of the README: nothing of this PC shows in them
fn demo(a: &mut App, v: &Value) {
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    let list = |k: &str| v[k].as_array().cloned().unwrap_or_default();
    let y = &mut a.sys;
    (y.ssid, y.wifi, y.bt, y.dark, y.dnd, y.night) = (s(&v["ssid"]), Some(true), Some(true), Some(true), Some(false), Some(false));
    (y.vol, y.mute, y.bright) = (v["vol"].as_f64().unwrap_or(50.0) as f32, false, None);
    y.bats = list("bats").iter().map(|b| (s(&b[0]), b[1].as_i64().unwrap_or(0))).collect();
    y.sessions = list("mixer").iter().zip(1..).map(|(m, pid)| crate::sysctl::Session { pid, name: s(&m[0]), exe: s(&m[1]), vol: m[2].as_f64().unwrap_or(0.0) as f32, mute: false }).collect();
    let g = 1024.0 * 1024.0 * 1024.0;
    y.stats = Some(crate::sysctl::Stats { cpu: 23.0, gpu: 38.0, vram: (4.2 * g, 16.0 * g), mem: (13.1 * g, 32.0 * g), disk: (612.0 * g, 953.0 * g), drive: "C:".into(), rx: 2.4e6, tx: 3.1e5, ethernet: false });
    for (k, h) in y.hist.iter_mut().enumerate() {
        let (f, size) = (0.23 + k as f32 * 0.09, if k == 2 { 1.6e6 } else { 14.0 });
        h.iter_mut().enumerate().for_each(|(i, x)| *x = size * (1.5 + (i as f32 * f).sin() * 0.7 + (i as f32 * f * 2.7).cos() * 0.4));
    }
    crate::start::demo(a, list("apps").iter().map(|p| (s(&p[1]), s(&p[0]))).collect());
    list("clips").iter().for_each(|c| crate::clips::put_text(a, &s(c)));
    a.dirty();
}