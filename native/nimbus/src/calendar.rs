//! The month, the day's plans, reminders, the timer, events from other calendars
use crate::app::App;
use crate::color::*;
use crate::kit::*;
use crate::sys::{day_number, from_day, now_ms, When, MONTHS};
use crate::theme::Controls;
use crate::ui::*;
use crate::*;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub title: String,
    pub start: f64,
    pub end: f64,
    pub all_day: bool,
}
pub struct Cal {
    pub events: Vec<Event>,
    today: i64,
    sel: i64,
    month: i32,
    /// all the reminders instead of a day
    list: bool,
    mins: i32,
    all_day: bool,
    watch: bool,
    running: bool,
    total: f64,
    left: f64,
    end_at: f64,
    from: f64,
    acc: f64,
}
impl Default for Cal {
    fn default() -> Self {
        let n = When::now();
        Cal { events: vec![], today: n.day(), sel: n.day(), month: 0, list: false, mins: (n.h + 1) % 24 * 60, all_day: false, watch: false, running: false, total: 600.0, left: 600.0, end_at: 0.0, from: 0.0, acc: 0.0 }
    }
}
impl Cal {
    /// seconds left and in all, while a timer runs
    pub fn timer_left(&self) -> Option<(f64, f64)> {
        (self.running && !self.watch).then(|| (((self.end_at - now_ms()) / 1000.0).max(0.0), self.total))
    }
    /// seconds left, in all, and whether it runs: also one stopped halfway
    pub fn timer(&self) -> Option<(f64, f64, bool)> {
        let halfway = !self.running && !self.watch && self.left > 0.0 && self.left < self.total;
        self.timer_left().map(|t| (t.0, t.1, true)).or(halfway.then_some((self.left, self.total, false)))
    }
    /// what comes first, among reminders and events
    pub fn next(&self, a: &App) -> Option<String> {
        let now = now_ms();
        let r = pending(a).first().map(|r| (r.at, r.text.clone()));
        let e = self.events.iter().find(|e| e.end > now).map(|e| (e.start, if e.all_day { e.title.clone() } else { format!("{} {}", When::at(e.start).hm(), e.title) }));
        r.into_iter().chain(e).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }
    fn on(&self, day: i64) -> impl Iterator<Item = &Event> {
        self.events.iter().filter(move |e| {
            let d = When::at(e.start).day();
            d == day || (e.all_day && d <= day && When::at(e.end - 1.0).day() >= day)
        })
    }
}
fn pending(a: &App) -> Vec<config::Reminder> {
    let mut v: Vec<_> = a.cfg.reminders.iter().filter(|r| !r.done).cloned().collect();
    v.sort_by(|a, b| a.at.total_cmp(&b.at));
    v
}
pub fn clock(s: i64) -> String {
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02}") }
}

pub fn start(a: &mut App) {
    a.work.every(100.0, tick);
    a.work.every(20000.0, remind);
    a.work.every(15.0 * 60000.0, load);
    load(a);
    a.after(3000.0, remind);
}
fn tick(a: &mut App) {
    let day = (now_ms() / 1000.0) as i64;
    if day % 5 == 0 {
        let d = When::now().day();
        if d != a.cal.today {
            // a new day (Nimbus runs for days on end): the calendar goes back to today
            (a.cal.today, a.cal.sel, a.cal.month) = (d, d, 0);
        }
    }
    if !a.cal.running {
        return;
    }
    if a.cal.timer_left().is_some_and(|t| t.0 <= 0.0) {
        a.cal.running = false;
        a.cal.left = 0.0;
        toast::notify(a, "Timer", "Time is up!");
        island::time_up(a);
    }
    if a.panel.open.is_some() && a.panel.tab == "calendar" {
        a.dirty();
    }
}
fn remind(a: &mut App) {
    let now = now_ms();
    let mut all = a.cfg.raw["reminders"].as_array().cloned().unwrap_or_default();
    let mut due = Vec::new();
    for r in all.iter_mut().filter(|r| r["done"] != true && r["notified"] != true && r["at"].as_f64().is_some_and(|t| t <= now)) {
        due.push(r["text"].as_str().unwrap_or("").to_string());
        r["notified"] = json!(true);
    }
    if due.is_empty() {
        return;
    }
    dock::save(a, json!({ "reminders": all }));
    due.iter().for_each(|t| toast::notify(a, "Reminder", t));
}
pub fn add(a: &mut App) {
    let text = panel::text(a, "rtext").trim().to_string();
    if text.is_empty() {
        return panel::focus(a, Some("rtext"));
    }
    panel::set_text(a, "rtext", "");
    let c = &a.cal;
    let mins = if c.all_day { 9 * 60 } else { c.mins };
    let at = When { h: mins / 60, min: mins % 60, ..When::on(c.sel) }.ms();
    let mut all = a.cfg.raw["reminders"].as_array().cloned().unwrap_or_default();
    all.push(json!({ "id": now_ms().floor(), "text": text, "at": at, "allDay": c.all_day, "notified": false }));
    dock::save(a, json!({ "reminders": all }));
}
fn done(a: &mut App, id: f64) {
    let all: Vec<Value> = a.cfg.raw["reminders"].as_array().map(|v| v.iter().filter(|r| r["id"].as_f64() != Some(id)).cloned().collect()).unwrap_or_default();
    dock::save(a, json!({ "reminders": all }));
}
pub fn stop(a: &mut App) {
    let c = &mut a.cal;
    (c.running, c.left, c.acc) = (false, c.total, 0.0);
}
pub fn a_minute_more(a: &mut App) {
    let c = &mut a.cal;
    if c.running { c.end_at += 60000.0 } else { c.left += 60.0 }
    c.total += 60.0;
}
/// starts it, stops it halfway, goes on
pub fn go(a: &mut App) {
    let (c, now) = (&mut a.cal, now_ms());
    match (c.watch, c.running) {
        (false, true) => c.left = ((c.end_at - now) / 1000.0).max(0.0),
        (false, false) => {
            if c.left <= 0.0 {
                c.left = c.total;
            }
            c.end_at = now + c.left * 1000.0;
        }
        (true, true) => c.acc += now - c.from,
        (true, false) => c.from = now,
    }
    c.running = !c.running;
}

// ---------------------------------------------------------------- how it looks
fn label(day: i64, today: i64) -> String {
    match day - today {
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        _ => When::on(day).short(),
    }
}
fn week(day: i64) -> i64 {
    let thu = day + 3 - (day + 3).rem_euclid(7); // the Thursday of that week
    let y = from_day(thu).0;
    (thu - day_number(y, 1, 1)) / 7 + 1
}
fn month(a: &App) -> El {
    let (t, c) = (&a.ptheme, &a.cal);
    let n = When::on(c.today);
    let first = day_number(n.y, n.m + c.month, 1);
    let (y, m, _) = from_day(first);
    let from = first - (first + 3).rem_euclid(7);
    let arrow = |i: &str, d: i32| ibtn(t, i, 15.0).sq(24.0).color(t.dim).key(format!("mo{d}")).click(move |a, _| a.cal.month += d);
    let title = row(vec![text(MONTHS[m as usize - 1]).size(13.0).bold(), text(y.to_string()).size(13.0).color(t.faint)]).gap(4.0).pads(0.0, 0.0, 0.0, 7.0).grow(1.0).key("mtoday").click(|a, _| (a.cal.month, a.cal.sel) = (0, a.cal.today));
    let mut days: Vec<El> = ["M", "T", "W", "T", "F", "S", "S"].map(|d| text(d).size(10.5).color(t.faint).mid()).into();
    let marked: HashSet<i64> = a.cfg.reminders.iter().filter(|r| !r.done).map(|r| When::at(r.at).day()).collect();
    for d in from..from + 42 {
        let (_, dm, dn) = from_day(d);
        let (today, sel, has) = (d == c.today, d == c.sel, marked.contains(&d) || c.on(d).next().is_some());
        let mut n = row(vec![text(dn.to_string()).size(11.5).when(today, |e| e.bold())]).center().sq(24.0).radius(t.radius(12.0));
        if today {
            n = n.bg(t.day).color(t.day_fg);
        } else {
            n = n.hbg(t.card_hi);
        }
        if sel {
            n = n.ring(1.5, t.fg);
        }
        let mut k = vec![n];
        if has {
            k.push(el(Dir::Stack).sq(4.0).radius(2.0).bg(t.hot).at(None, None, Some(-1.0), None));
        }
        let mut e = stack(k);
        e.align = Al::Center;
        days.push(e.when(dm != m, |e| e.color(t.faint)).key(format!("day:{}", d - from)).click(move |a, _| (a.cal.sel, a.cal.list) = (d, false)));
    }
    let g = grid(7, days).rows_fill().gap_y(1.0).grow(1.0);
    card(t, col(vec![row(vec![title, arrow("left", -1), arrow("right", 1)]).gap(2.0), g]).gap(4.0)).pad(10.0, 12.0).w(262.0)
}
/// the island of the clock: the time, the month, what the chosen day holds, a timer
pub fn glance(a: &App) -> El {
    let (t, c, n) = (&a.ptheme, &a.cal, When::now());
    let day = text(format!("{}, {} {}", n.day_name(), n.month_name(), n.d)).size(12.5).color(t.dim);
    let head = row(vec![text(n.hm()).size(34.0).weight(300).lh(1.0).spacing(-1.0).grow(1.0), col(vec![day.end(), sub(t, format!("Week {}", week(c.today))).end()])]).gap(10.0).pad(2.0, 4.0);
    let now = now_ms();
    let mut all: Vec<(f64, String, String, bool)> = pending(a).iter().filter(|r| When::at(r.at).day() == c.sel).map(|r| (r.at, r.text.clone(), if r.all_day { "All day".into() } else { When::at(r.at).hm() }, r.at < now)).collect();
    all.extend(c.on(c.sel).map(|e| (e.start, e.title.clone(), if e.all_day { "All day".into() } else { When::at(e.start).hm() }, false)));
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let more = all.len().saturating_sub(3);
    let mut plans = vec![row(vec![text(label(c.sel, c.today)).size(12.5).bold().grow(1.0), sub(t, if all.is_empty() { "Nothing planned".into() } else if more > 0 { format!("{more} more") } else { String::new() })])];
    plans.extend(all.into_iter().take(3).map(|(_, what, at, late)| {
        row(vec![el(Dir::Stack).w(3.0).h(15.0).radius(1.5).bg(t.accent), text(what).size(12.0).grow(1.0), text(at).size(11.0).color(if late { t.day } else { t.dim })]).gap(9.0).pad(5.0, 9.0).radius(t.radius(9.0)).bg(t.card)
    }));
    let halfway = c.running || c.timer().is_some() || (c.watch && c.acc > 0.0);
    let timer = if halfway {
        let s = if c.watch { ((c.acc + if c.running { now - c.from } else { 0.0 }) / 1000.0) as i64 } else { c.timer_left().map_or(c.left, |x| x.0).ceil() as i64 };
        vec![
            ico("clock", 16.0).color(t.hot),
            text(clock(s)).size(17.0).bold().grow(1.0),
            ibtn(t, if c.running { "pause" } else { "play" }, 16.0).bg(t.card_hi).key("cgo").named(if c.running { "Pause" } else { "Go on" }).click(|a, _| go(a)),
            ibtn(t, "x", 16.0).bg(t.card_hi).key("cstop").named("Stop").click(|a, _| stop(a)),
        ]
    } else {
        let mut v = vec![ico("clock", 16.0).color(t.dim), text("Timer").size(12.0).grow(1.0)];
        v.extend([5, 10, 25, 60].map(|m: i32| {
            chip(t, &if m < 60 { format!("{m} min") } else { "1 h".into() }, Tone::Plain).pad(4.0, 8.0).key(format!("ct{m}")).click(move |a, _| {
                let s = m as f64 * 60.0;
                (a.cal.watch, a.cal.total, a.cal.left) = (false, s, s);
                go(a)
            })
        }));
        v
    };
    col(vec![head, month(a).w(316.0).h(230.0), col(plans).gap(4.0).pad(0.0, 4.0), row(timer).gap(6.0).h(30.0).pad(0.0, 4.0)]).gap(10.0)
}
fn agenda(a: &App) -> El {
    let (t, c, now) = (&a.ptheme, &a.cal, now_ms());
    struct Row {
        at: f64,
        id: Option<f64>,
        text: String,
        time: String,
        late: bool,
    }
    let of = |r: &config::Reminder| {
        let w = When::at(r.at);
        let time = match (c.list, r.all_day) {
            (true, true) => label(w.day(), c.today),
            (true, false) => format!("{} · {}", label(w.day(), c.today), w.hm()),
            (_, true) => "All day".into(),
            _ => w.hm(),
        };
        Row { at: r.at, id: Some(r.id), text: r.text.clone(), time, late: r.at < now }
    };
    let mut all: Vec<Row> = pending(a).iter().filter(|r| c.list || When::at(r.at).day() == c.sel).map(of).collect();
    if !c.list {
        all.extend(c.on(c.sel).map(|e| Row { at: e.start, id: None, text: e.title.clone(), time: if e.all_day { "All day".into() } else { When::at(e.start).hm() }, late: false }));
        all.sort_by(|a, b| a.at.total_cmp(&b.at));
    }
    let title = if c.list { text("All reminders").size(14.0).bold() } else { row(vec![text(label(c.sel, c.today)).size(14.0).bold(), sub(t, format!("Week {}", week(c.sel)))]).gap(6.0) };
    let head = row(vec![title.grow(1.0), seg(t, &[("cal", "Day"), ("rem", "Reminders")], if c.list { "rem" } else { "cal" }, true, |a, v| a.cal.list = v == "rem").key("csb")]).gap(8.0).min_h(30.0);
    let one = |r: Row| {
        let mark = match r.id {
            Some(id) => {
                let bg = if t.ctl == Controls::Glyph { t.dim } else { t.orange };
                el(Dir::Stack).sq(17.0).radius(8.5).ring(1.5, bg).hbg(bg).key(format!("rdone:{id}")).click(move |a, _| done(a, id))
            }
            None => el(Dir::Stack).w(3.0).h(16.0).radius(1.5).bg(t.accent),
        };
        row(vec![mark, text(r.text).grow(1.0), text(r.time).size(11.0).color(if r.late { t.day } else { t.dim })]).gap(10.0).pad(6.0, 10.0).radius(t.radius(10.0)).bg(t.card).lit(glow(t)).when(t.ctl == Controls::Outline, |e| e.ring(0.0, t.rim))
    };
    let list = if all.is_empty() { empty(t, None, if c.list { "Nothing pending" } else { "Nothing planned" }) } else { stack(vec![col(all.into_iter().map(one).collect()).gap(5.0)]).align(Al::Start) };
    let list = if matches!(list.dir, Dir::Stack) {
        let mut l = list;
        l.align = Al::Stretch;
        l.scroll_y("evlist")
    } else {
        list
    };
    let mut form = vec![txt(t, a.panel.focus == Some("rtext"), row(vec![field(a, "rtext", "New reminder", 12.5)])).grow(1.0)];
    if !c.all_day {
        let b = |i: &str, d: i32| row(vec![ico(i, 13.0)]).center().w(22.0).h(24.0).color(t.dim).hcolor(t.fg).key(format!("rt{d}")).click(move |a, _| a.cal.mins = (a.cal.mins + d).rem_euclid(1440));
        form.push(row(vec![b("left", -15), text(format!("{:02}:{:02}", c.mins / 60, c.mins % 60)).size(11.5).mid().w(36.0), b("right", 15)]).pad(2.0, 2.0).radius(t.radius(99.0)).bg(t.card).when(t.ctl == Controls::Outline, |e| e.ring(0.0, t.rim)));
    }
    form.push(chip(t, "All day", if c.all_day { Tone::Blue } else { Tone::Plain }).key("rall").click(|a, _| a.cal.all_day = !a.cal.all_day));
    form.push(chip(t, "Add", Tone::Blue).key("radd").click(|a, _| add(a)));
    card(t, col(vec![head, list.h(0.0).grow(1.0), row(form).gap(6.0)]).gap(8.0)).grow(1.0)
}
fn timer(a: &App) -> El {
    let (t, c) = (&a.ptheme, &a.cal);
    let (big, small, k) = if c.watch {
        let ms = c.acc + if c.running { now_ms() - c.from } else { 0.0 };
        let s = (ms / 1000.0) as i64;
        (format!("{:02}:{:02}", s / 60, s % 60), format!("{} tenths", (ms % 1000.0 / 100.0) as i64), (s % 60) as f32 / 60.0)
    } else {
        let l = c.timer_left().map_or(c.left, |x| x.0);
        (clock(l.ceil() as i64), if c.running { "running" } else { "timer" }.into(), (l / c.total) as f32)
    };
    let (track, hot) = (t.track, t.hot);
    let mut face = col(vec![text(big).size(19.0).bold().lh(1.15).mid(), text(small).size(10.0).color(t.faint).lh(1.2).mid()]);
    face.justify = Ju::Center;
    let ring = stack(vec![
        draw(move |p, r, _, _| {
            let (x, y) = r.mid();
            p.ring(x, y, 45.0, 4.0, 1.0, track);
            if k > 0.0 {
                p.ring(x, y, 45.0, 4.0, k.min(1.0), hot);
            }
        }),
        face,
    ])
    .sq(98.0);
    let mode = |v: bool| if v { "stopwatch" } else { "timer" };
    let head = seg(t, &[("timer", "Timer"), ("stopwatch", "Stopwatch")], mode(c.watch), true, |a, v| {
        if !a.cal.running {
            a.cal.watch = v == "stopwatch"
        }
    })
    .key("tm");
    let go_ = row(vec![ico(if c.running { "pause" } else { "play" }, 17.0)]).center().sq(36.0).radius(t.radius(18.0)).press(0.92).key("tgo").click(|a, _| go(a));
    let go_ = match t.ctl {
        Controls::Glyph => go_.color(t.fg).hbg(t.card_hi),
        Controls::Outline => go_.color(t.fg).ring(1.6, t.ring_on.unwrap_or(NONE)).hbg(t.card_hi),
        _ => go_.bg(t.hot_bg).color(t.hot_fg),
    };
    let reset = ibtn(t, "reset", 17.0).color(t.dim).key("treset").click(|a, _| stop(a));
    let low = if c.watch {
        vec![sub(t, "Elapsed time")]
    } else {
        [5, 10, 25, 60]
            .map(|m: i32| {
                let s = m as f64 * 60.0;
                chip(t, &if m < 60 { format!("{m} min") } else { "1 h".into() }, if c.total == s { Tone::Hot } else { Tone::Plain }).pad(4.0, 8.0).key(format!("tp{m}")).click(move |a, _| {
                    // while it runs: starts again from there
                    let c = &mut a.cal;
                    (c.total, c.left, c.end_at) = (s, s, now_ms() + s * 1000.0);
                })
            })
            .into()
    };
    let mut e = col(vec![head, row(vec![reset, ring, go_]).gap(12.0), row(low).gap(4.0).h(26.0)]).gap(8.0);
    (e.align, e.justify) = (Al::Center, Ju::Between);
    card(t, e).pad(12.0, 6.0).w(218.0)
}
pub fn view(a: &App, _ui: &Ui) -> El {
    row(vec![month(a), agenda(a), timer(a)]).align(Al::Stretch).gap(10.0).min_h(228.0)
}

// ---------------------------------------------------------------- external calendars (secret iCal address from Google or Outlook)
pub fn load(a: &mut App) {
    let urls = a.cfg.ics_urls.clone();
    if urls.is_empty() {
        a.cal.events.clear();
        return;
    }
    a.job(
        move || {
            let d = When::now().day();
            let (from, to) = (When::on(d - 14).ms(), When::on(d + 120).ms());
            let mut v: Vec<Event> = online::calendars(&urls).iter().flat_map(|t| parse(t, from, to)).collect();
            v.sort_by(|a, b| a.start.total_cmp(&b.start));
            v
        },
        |a, v| {
            a.cal.events = v;
            a.dirty();
        },
    );
}
#[derive(Clone, Copy, Debug)]
struct Date {
    w: When,
    ms: f64,
    all_day: bool,
}
fn date(v: &str, params: &str) -> Option<Date> {
    let n = |r: std::ops::Range<usize>| v.get(r)?.parse::<i32>().ok();
    let mut w = When { y: n(0..4)?, m: n(4..6)?, d: n(6..8)?, ..Default::default() };
    let time = (v.as_bytes().get(8) == Some(&b'T')).then(|| Some((n(9..11)?, n(11..13)?, n(13..15)?))).flatten();
    let all_day = params.contains("VALUE=DATE") && !params.contains("VALUE=DATE-TIME") || time.is_none();
    if !all_day {
        (w.h, w.min, w.s) = time?;
        if v.as_bytes().get(15) == Some(&b'Z') {
            w = When::at(w.utc_ms());
        }
    }
    Some(Date { w, ms: w.ms(), all_day })
}
const WEEK: [&str; 7] = ["SU", "MO", "TU", "WE", "TH", "FR", "SA"];
fn weekday_of(x: &str) -> i64 {
    let n = x.len();
    x.get(n.saturating_sub(2)..).and_then(|d| WEEK.iter().position(|w| *w == d)).map_or(-1, |p| p as i64)
}
/// The days of a month a monthly event falls on: "2TU" the second Tuesday, "-1FR" the last Friday, "TU" with BYSETPOS=2 the
/// same as the first, otherwise a day of the month (none in the months that don't have it)
fn month_days(r: &HashMap<&str, &str>, first: i64, day: i32) -> Vec<i64> {
    let (y, m, _) = from_day(first);
    let n = day_number(y, m + 1, 1) - first;
    let pick = |all: &[i64], p: i64| if p > 0 { all.get(p as usize - 1).copied() } else { all.len().checked_sub(p.unsigned_abs() as usize).and_then(|i| all.get(i).copied()) };
    let Some(by) = r.get("BYDAY") else {
        let days: Vec<i64> = match r.get("BYMONTHDAY") {
            Some(l) => l.split(',').filter_map(|k| k.parse::<i64>().ok()).map(|k| if k < 0 { n + 1 + k } else { k }).collect(),
            None => vec![day as i64],
        };
        return days.into_iter().filter(|k| *k >= 1 && *k <= n).map(|k| first + k - 1).collect();
    };
    let mut all: Vec<i64> = Vec::new();
    for x in by.split(',') {
        let wd = weekday_of(x);
        let nth: i64 = x.get(..x.len().saturating_sub(2)).and_then(|s| s.trim_start_matches('+').parse().ok()).unwrap_or(0);
        let same: Vec<i64> = (first..first + n).filter(|d| (d + 4).rem_euclid(7) == wd).collect();
        if nth != 0 { all.extend(pick(&same, nth)) } else { all.extend(same) }
    }
    all.sort();
    match r.get("BYSETPOS") {
        Some(p) => p.split(',').filter_map(|p| p.parse::<i64>().ok()).filter(|p| *p != 0).filter_map(|p| pick(&all, p)).collect(),
        None => all,
    }
}
#[derive(Default)]
struct Raw {
    title: String,
    start: Option<Date>,
    end: Option<Date>,
    rrule: String,
    uid: String,
    was: Option<Date>,
    off: bool,
    ex: HashSet<i64>,
}
/// The calendars' own format. An event that repeats says how; one occurrence moved or changed on its own comes apart, with the
/// same UID and the time it had (RECURRENCE-ID): that time is taken out of the series
pub fn parse(text: &str, from: f64, to: f64) -> Vec<Event> {
    let text = text.replace("\r\n", "\n").replace("\n ", "").replace("\n\t", "");
    let mut out: Vec<(Event, String)> = Vec::new();
    let mut moved = HashSet::new();
    let (mut ev, mut alarm): (Option<Raw>, bool) = (None, false);
    for line in text.lines() {
        match line {
            "BEGIN:VEVENT" => {
                ev = Some(Raw::default());
                continue;
            }
            "BEGIN:VALARM" | "END:VALARM" => {
                alarm = line.starts_with('B');
                continue;
            }
            _ if alarm => continue, // an alarm has a text of its own
            "END:VEVENT" => {
                if let Some(e) = ev.take() {
                    if let Some(w) = e.was {
                        moved.insert(format!("{}{}", e.uid, w.ms));
                    }
                    if !e.off {
                        spread(&e, from, to, &mut out);
                    }
                }
                continue;
            }
            _ => {}
        }
        let Some(e) = &mut ev else { continue };
        let Some((head, val)) = line.split_once(':') else { continue };
        // a quoted parameter may hold a colon of its own
        let (head, val) = if head.matches('"').count() % 2 == 1 {
            let Some(q) = line.find("\":") else { continue };
            (&line[..q + 1], &line[q + 2..])
        } else {
            (head, val)
        };
        let (name, params) = head.split_once(';').unwrap_or((head, ""));
        match name {
            "SUMMARY" => e.title = val.replace("\\,", ",").replace("\\;", ";").replace("\\n", " ").replace("\\N", " ").replace("\\\\", "\\"),
            "DTSTART" => e.start = date(val, params),
            "DTEND" => e.end = date(val, params),
            "RRULE" => e.rrule = val.into(),
            "UID" => e.uid = val.into(),
            "RECURRENCE-ID" => e.was = date(val, params),
            "STATUS" => e.off = val == "CANCELLED",
            "EXDATE" => e.ex.extend(val.split(',').filter_map(|v| date(v, params)).map(|d| d.ms as i64)),
            _ => {}
        }
    }
    out.into_iter().filter(|e| !moved.contains(&e.1)).map(|e| e.0).collect()
}
fn spread(e: &Raw, from: f64, to: f64, out: &mut Vec<(Event, String)>) {
    let Some(st) = e.start else { return };
    let dur = e.end.map_or(3600000.0, |x| x.ms - st.ms);
    let mut push = |ms: f64| {
        if ms >= from && ms <= to && !e.ex.contains(&(ms as i64)) {
            let of = if e.was.is_some() { String::new() } else { format!("{}{ms}", e.uid) };
            out.push((Event { title: if e.title.is_empty() { "Event".into() } else { e.title.clone() }, start: ms, end: ms + dur, all_day: st.all_day }, of));
        }
    };
    if e.rrule.is_empty() {
        return push(st.ms);
    }
    let r: HashMap<&str, &str> = e.rrule.split(';').filter_map(|x| x.split_once('=')).collect();
    let n = |k: &str| r.get(k).and_then(|v| v.parse::<i64>().ok());
    let step = n("INTERVAL").unwrap_or(1).max(1);
    let until = r.get("UNTIL").and_then(|v| date(v, "")).map_or(to, |d| d.ms + if d.all_day { 86399000.0 } else { 0.0 }); // a day: up to its end
    let mut count = n("COUNT").unwrap_or(i64::MAX);
    let s = st.w;
    let at = |day: i64| When { h: s.h, min: s.min, s: s.s, ..When::on(day) }.ms();
    let days: Option<Vec<i64>> = r.get("BYDAY").map(|v| v.split(',').map(weekday_of).filter(|d| *d >= 0).collect());
    let freq = r.get("FREQ").copied().unwrap_or("");
    let mut d = s.day();
    let mut ms = st.ms;
    for guard in 0..40000i64 {
        // a century of days
        if ms > until || ms > to || count <= 0 {
            break;
        }
        let some: Vec<i64> = match (freq, &days) {
            ("WEEKLY", Some(w)) => {
                let sun = d - (d + 4).rem_euclid(7);
                d += 7 * step;
                w.iter().map(|x| sun + x).collect()
            }
            ("MONTHLY", _) => {
                let month = |k: i64| day_number(s.y, s.m + (k * step) as i32, 1);
                d = month(guard + 1);
                month_days(&r, month(guard), s.d)
            }
            _ => {
                let was = d;
                d = match freq {
                    "DAILY" => d + step,
                    "WEEKLY" => d + 7 * step,
                    "YEARLY" => day_number(s.y + ((guard + 1) * step) as i32, s.m, s.d),
                    _ => i64::MAX,
                };
                vec![was]
            }
        };
        for x in some {
            let m = at(x);
            if m >= st.ms && m <= until && count > 0 {
                push(m);
                count -= 1;
            }
        }
        if d == i64::MAX {
            break;
        }
        ms = at(d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn days(body: &str) -> Vec<String> {
        let t = format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a\r\n{}\r\nEND:VEVENT\r\nEND:VCALENDAR", body.replace('|', "\r\n"));
        let r = parse(&t, When { y: 2026, m: 1, d: 1, ..Default::default() }.ms(), When { y: 2026, m: 12, d: 31, ..Default::default() }.ms());
        r.iter().map(|e| When::at(e.start)).map(|w| format!("{}/{} {}", w.m, w.d, w.hm())).collect()
    }
    #[test]
    fn events_that_repeat() {
        assert_eq!(days("DTSTART:20260105T100000|RRULE:FREQ=WEEKLY;BYDAY=MO,WE;COUNT=3"), ["1/5 10:00", "1/7 10:00", "1/12 10:00"]);
        assert_eq!(days("DTSTART:20260113T100000|RRULE:FREQ=MONTHLY;BYDAY=2TU;COUNT=3"), ["1/13 10:00", "2/10 10:00", "3/10 10:00"]);
        assert_eq!(days("DTSTART:20260130T090000|RRULE:FREQ=MONTHLY;BYDAY=-1FR;COUNT=2"), ["1/30 09:00", "2/27 09:00"]);
        assert_eq!(days("DTSTART:20260131T090000|RRULE:FREQ=MONTHLY;COUNT=2"), ["1/31 09:00", "3/31 09:00"]);
        assert_eq!(days("DTSTART;VALUE=DATE:20260301|RRULE:FREQ=DAILY;UNTIL=20260303|EXDATE;VALUE=DATE:20260302"), ["3/1 00:00", "3/3 00:00"]);
        assert_eq!(days("DTSTART:20200704T080000|RRULE:FREQ=YEARLY"), ["7/4 08:00"]);
        assert!(days("DTSTART:20260105T100000|STATUS:CANCELLED").is_empty());
    }
    #[test]
    fn one_occurrence_moved() {
        assert_eq!(days("DTSTART:20260105T100000|RRULE:FREQ=DAILY;COUNT=2|END:VEVENT|BEGIN:VEVENT|UID:a|RECURRENCE-ID:20260106T100000|DTSTART:20260106T150000"), ["1/5 10:00", "1/6 15:00"]);
    }
    #[test]
    fn texts() {
        let t = "BEGIN:VEVENT\nSUMMARY:Uno\\, due\n  tre\nDTSTART;TZID=\"a:b\":20260105T100000\nBEGIN:VALARM\nSUMMARY:no\nEND:VALARM\nEND:VEVENT";
        let e = parse(t, 0.0, 1e14);
        assert_eq!((e[0].title.as_str(), e[0].end - e[0].start), ("Uno, due tre", 3600000.0));
        assert_eq!((week(day_number(2026, 1, 1)), week(day_number(2027, 1, 3)), clock(3661), clock(59)), (1, 53, "1:01:01".into(), "00:59".into()));
    }
}
