//! What has just been notified: bottom right, above the dock, on the monitor in use. Its buttons do what they do in Windows'
//! own banners: the app is told which was pressed, and what was written
use crate::app::{App, Kind};
use crate::gfx::*;
use crate::kit::*;
use crate::notes::{Button, Note, To};
use crate::ui::*;
use crate::*;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

struct Toast {
    id: u64,
    app: String,
    note: Note,
    /// the app can be told of what is pressed here
    answers: bool,
    /// what was chosen in its lists
    picks: HashMap<String, usize>,
    out: Option<f64>,
    t: u64,
}
impl Toast {
    fn buttons(&self) -> impl Iterator<Item = (usize, &Button)> {
        self.note.buttons.iter().enumerate().filter(|(_, b)| b.to != To::App || self.answers)
    }
    /// a call, an alarm: until one answers
    fn stays(&self) -> bool {
        self.note.stays && self.buttons().next().is_some()
    }
    /// does this button send what is written?
    fn writes(&self, n: usize) -> bool {
        let Some(i) = self.note.inputs.iter().find(|i| i.choices.is_empty()) else { return false };
        let tied = self.note.buttons.iter().position(|b| b.input == i.id).or(self.note.buttons.iter().position(|b| b.to == To::App));
        tied == Some(n)
    }
}
#[derive(Default)]
pub struct Toasts {
    pub win: Option<usize>,
    /// the newest first
    all: Vec<Toast>,
    seq: u64,
    /// the one being answered in writing, and with which button
    pub reply: Option<(u64, usize)>,
}
const MAX: usize = 3;
const STAY: f64 = 6000.0;

impl Toasts {
    pub fn titles(&self) -> Vec<&str> {
        self.all.iter().filter(|t| t.out.is_none()).map(|t| t.note.title.as_str()).collect()
    }
}
/// reminders, the timer
pub fn notify(a: &mut App, title: &str, body: &str) {
    show(a, "Nimbus".into(), Note { title: title.into(), body: body.into(), ..Default::default() }, false);
}
pub fn show(a: &mut App, app: String, note: Note, answers: bool) {
    uia::say(a, &format!("{app}: {}. {}", note.title, note.body));
    a.toast.seq += 1;
    let id = a.toast.seq;
    a.toast.all.insert(0, Toast { id, app, note, answers, picks: HashMap::new(), out: None, t: 0 });
    later(a, id, STAY);
    // those waiting for an answer aren't pushed away by the others
    let old: Vec<u64> = a.toast.all.iter().filter(|t| t.out.is_none()).skip(MAX).filter(|t| !t.stays() && a.toast.reply.is_none_or(|r| r.0 != t.id)).map(|t| t.id).collect();
    old.into_iter().for_each(|t| close(a, t));
    let screen = a.screen_in_use();
    let i = a.toast.win.unwrap_or_else(|| a.add_win(Kind::Toast, screen));
    a.toast.win = Some(i);
    if a.toast.reply.is_none() {
        a.wins[i].screen = screen;
    }
    dock::place(a, i);
    a.show_win(i, true);
    a.dirty_win(i);
}
fn later(a: &mut App, id: u64, ms: f64) {
    let Some(x) = a.toast.all.iter().find(|x| x.id == id) else { return };
    if x.stays() || a.toast.reply.is_some_and(|r| r.0 == id) {
        return;
    }
    let ms = if x.note.long { ms * 4.0 } else { ms };
    let t = a.after(ms, move |a| close(a, id));
    if let Some(x) = a.toast.all.iter_mut().find(|x| x.id == id) {
        x.t = t;
    }
}
fn close(a: &mut App, id: u64) {
    if a.toast.reply.is_some_and(|r| r.0 == id) {
        quiet(a);
    }
    let now = a.now();
    let Some(x) = a.toast.all.iter_mut().find(|x| x.id == id && x.out.is_none()) else { return };
    x.out = Some(now);
    let mut t = std::mem::take(&mut x.t);
    a.work.cancel(&mut t);
    a.after(220.0, move |a| {
        a.toast.all.retain(|x| x.id != id);
        if let Some(w) = a.toast.win {
            if a.toast.all.is_empty() { a.show_win(w, false) } else { a.dirty_win(w) }
        }
    });
    if let Some(w) = a.toast.win {
        a.dirty_win(w);
    }
}

// ---------------------------------------------------------------- answering
/// brings to the app, or to the page, a press on a notification
pub fn open(a: &mut App, n: &Note, to: To, args: &str, typed: Map<String, Value>, answers: bool) {
    match to {
        // as Windows, only addresses: never a file or a program
        To::Page if args.split_once(':').is_some_and(|(s, _)| s.len() > 1 && !matches!(s.to_lowercase().as_str(), "file" | "shell" | "javascript") && s.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))) => a.open(args),
        To::App if answers => {
            sys::let_forward();
            a.tell("answer", json!({ "app": n.app_id, "args": args, "typed": typed }));
        }
        _ => start::launch(a, &n.app_id),
    }
}
fn press(a: &mut App, id: u64, n: usize) {
    let Some(x) = a.toast.all.iter().find(|x| x.id == id && x.out.is_none()) else { return };
    let Some(b) = x.note.buttons.get(n).cloned() else { return };
    if x.writes(n) && a.toast.reply != Some((id, n)) {
        return write(a, id, n);
    }
    let mut typed = Map::new();
    for i in &x.note.inputs {
        let v = if i.choices.is_empty() { panel::text(a, "reply") } else { i.choices.get(x.picks.get(&i.id).copied().unwrap_or(i.first)).map(|c| c.0.clone()).unwrap_or_default() };
        typed.insert(i.id.clone(), json!(v));
    }
    let (note, app, answers) = (x.note.clone(), x.app.clone(), x.answers);
    if b.to == To::Windows {
        if b.args == "snooze" {
            // the minutes chosen, or nine as in Windows
            let m = typed.get(&b.input).and_then(|v| v.as_str()?.parse::<f64>().ok()).unwrap_or(9.0);
            a.after(m * 60000.0, move |a| show(a, app, note, answers));
        }
    } else {
        open(a, &note, b.to, &b.args, typed, answers);
    }
    close(a, id);
}
/// a line to write in opens in it
fn write(a: &mut App, id: u64, n: usize) {
    let Some(w) = a.toast.win else { return };
    a.toast.reply = Some((id, n));
    if let Some(x) = a.toast.all.iter_mut().find(|x| x.id == id) {
        let mut t = std::mem::take(&mut x.t);
        a.work.cancel(&mut t);
    }
    panel::set_text(a, "reply", "");
    panel::focus(a, Some("reply"));
    let h = a.wins[w].inp.0 as isize as i64;
    a.after(30.0, move |a| a.tell("focus", json!({ "hwnd": h })));
    a.dirty_win(w);
}
/// done writing: the keyboard goes back to the window it was in
fn quiet(a: &mut App) {
    if let Some((id, _)) = a.toast.reply.take() {
        if a.panel.focus == Some("reply") {
            panel::focus(a, None);
        }
        a.tell("refocus", json!({}));
        later(a, id, 2500.0);
    }
}
pub fn key(a: &mut App, vk: u16, again: bool) {
    let Some((id, n)) = a.toast.reply else { return };
    match vk {
        0x1B => quiet(a),
        0x0D if !again => press(a, id, n),
        _ => {
            panel::edit(a, "reply", vk);
        }
    }
}

// ---------------------------------------------------------------- how it looks
fn one(a: &App, z: f32, x: &Toast) -> El {
    let (t, id, n) = (&a.ptheme, x.id, &x.note);
    let ic = if n.app_id.is_empty() {
        stack(vec![ico("bell", 18.0)]).center().sq(32.0).radius(t.radius(9.0)).bg(t.card_hi)
    } else {
        icon_box(a, &format!("shell:AppsFolder\\{}", n.app_id), 32.0, z, 9.0, &notes::first(&x.app))
    };
    let mut words = vec![sub(t, &x.app)];
    if !n.title.is_empty() {
        words.push(text(&n.title).bold());
    }
    if !n.body.is_empty() {
        words.push(text(&n.body).size(11.5).lh(1.35).color(t.dim).lines(2));
    }
    let head = row(vec![ic, col(words).gap(1.0).grow(1.0), notes::cross(18.0).key(format!("tx:{id}")).click(move |a, _| close(a, id))]).align(Al::Start).gap(10.0);
    let mut v = vec![head];
    let mut line = Vec::new();
    for i in n.inputs.iter().filter(|i| !i.choices.is_empty()) {
        // a short list: each press is the next choice
        let (k, len, at) = (i.id.clone(), i.choices.len(), x.picks.get(&i.id).copied().unwrap_or(i.first).min(i.choices.len() - 1));
        line.push(chip(t, &i.choices[at].1, Tone::Plain).key(format!("tp:{id}:{k}")).click(move |a, _| {
            if let Some(x) = a.toast.all.iter_mut().find(|x| x.id == id) {
                x.picks.insert(k.clone(), (at + 1) % len);
            }
        }));
    }
    let writing = a.toast.reply.filter(|r| r.0 == id).map(|r| r.1);
    if let Some(b) = writing {
        let hint = n.inputs.iter().find(|i| i.choices.is_empty()).map_or("", |i| i.hint.as_str());
        let send = n.buttons.get(b).map_or("Send", |b| b.label.as_str());
        v.push(row(vec![txt(t, true, row(vec![field(a, "reply", if hint.is_empty() { "Write a reply" } else { hint }, 12.5)])).grow(1.0), chip(t, send, Tone::Blue).pad(7.0, 13.0).key(format!("tb:{id}:{b}")).click(move |a, _| press(a, id, b))]).gap(7.0));
    }
    for (k, b) in x.buttons().filter(|(k, _)| writing != Some(*k)).take(5) {
        line.push(chip(t, &b.label, if x.writes(k) { Tone::Blue } else { Tone::Plain }).pad(6.0, 12.0).key(format!("tb:{id}:{k}")).click(move |a, _| press(a, id, k)));
    }
    if !line.is_empty() {
        // at most three on a line
        while !line.is_empty() {
            let rest = line.split_off(line.len().min(3));
            v.push(row(line.into_iter().map(|e| e.grow(1.0).shrink()).collect()).gap(6.0));
            line = rest;
        }
    }
    col(v)
        .gap(10.0)
        .pad(12.0, 14.0)
        .w(340.0)
        .radius(t.radius(if t.glass { 22.0 } else { 18.0 }))
        .bg(t.float)
        .ring(0.0, t.edge)
        .shade(8.0, 22.0, 0.45)
        .key(format!("toast:{id}"))
        .hover(move |a, _, on| {
            let Some(x) = a.toast.all.iter_mut().find(|x| x.id == id) else { return };
            let mut t = std::mem::take(&mut x.t);
            a.work.cancel(&mut t);
            if !on {
                later(a, id, 2500.0);
            }
        })
        .click(move |a, _| {
            if a.toast.reply.is_some_and(|r| r.0 == id) {
                return; // beside the line being written
            }
            let Some((n, answers)) = a.toast.all.iter().find(|x| x.id == id).map(|x| (x.note.clone(), x.answers)) else { return };
            if n.app_id.is_empty() {
                let w = a.main_win();
                panel::open(a, w, "notifs");
            } else {
                open(a, &n, n.to, &n.launch, Map::new(), answers);
            }
            close(a, id);
        })
}
pub fn view(a: &App, i: usize, ui: &Ui) -> (El, R) {
    let w = &a.wins[i];
    let (vw, vh) = (w.at[2] as f32 / w.z, w.at[3] as f32 / w.z);
    let cx = Cx { g: &a.g, z: w.z, ui };
    let top = a.cfg.top();
    let here = a.d.bars.iter().find(|b| b.on && a.wins[b.win].screen == w.screen);
    let dock = here.map(|b| b.goal.get()).filter(|r| r.w > 0.0);
    let floor = if top { dock.map_or(0.0, |r| r.bottom()) + 10.0 } else { dock.map_or(vh, |r| r.y) - 10.0 };
    // beside the panel when that is on this side
    let beside = here.filter(|b| a.cfg.full() && a.panel.open == Some(b.win) && a.panel.side == 1.0);
    let right = ui.to("tside", beside.map_or(vw - 22.0, |b| a.wins[b.win].hot.x - 12.0), 300.0, Ease::Settle);
    let (mut v, mut y, mut hot) = (Vec::new(), 0.0, R::default());
    // from the dock on: the oldest is the nearest to it, and the others glide there when it goes
    for x in a.toast.all.iter().rev() {
        let e = one(a, w.z, x);
        let (ew, eh) = e.natural(&cx);
        let at = ui.to(&format!("ty{}", x.id), y, 300.0, Ease::Settle);
        let come = Ease::Glide.at(ui.since(hash(&("toast", x.id)), 0.0, 360.0));
        let gone = x.out.map_or(0.0, |t| {
            ui.keep();
            (((a.now() - t) / 220.0) as f32).min(1.0)
        });
        let r = rect(right - ew, if top { floor + at } else { floor - at - eh }, ew, eh);
        hot = if hot.w > 0.0 { rect(r.x, r.y.min(hot.y), r.w, hot.bottom().max(r.bottom()) - r.y.min(hot.y)) } else { r };
        v.push(e.at(Some(r.y), None, None, Some(r.x)).opacity(come * (1.0 - gone)).shift(32.0 * (1.0 - come + gone), 0.0, 1.0).inert(x.out.is_some()));
        y += eh + 8.0;
    }
    (stack(v), hot)
}