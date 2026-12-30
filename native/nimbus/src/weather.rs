//! Weather (Open-Meteo)
use crate::app::App;
use crate::color::*;
use crate::kit::*;
use crate::sys::{day_number, now_ms, When, DAYS};
use crate::theme::Theme;
use crate::ui::*;
use crate::*;
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
struct Hour {
    at: String,
    code: i64,
    day: bool,
    t: f64,
}
#[derive(Clone, Debug, Default, PartialEq)]
struct Day {
    date: String,
    code: i64,
    lo: f64,
    hi: f64,
}
#[derive(Clone, Debug, Default)]
struct Data {
    place: String,
    code: i64,
    day: bool,
    t: f64,
    feels: f64,
    humidity: f64,
    wind: f64,
    sunrise: String,
    sunset: String,
    offset: f64,
    hours: Vec<Hour>,
    days: Vec<Day>,
}
#[derive(Default)]
pub struct Weather {
    data: Option<Data>,
    at: f64,
    err: String,
    busy: bool,
    again: bool,
}
/// symbol and words of a weather code
fn wmo(c: i64, day: bool) -> (&'static str, &'static str) {
    match c {
        0 => (if day { "sun" } else { "moon" }, "Clear"),
        1 => (if day { "cloudsun" } else { "cloud" }, "Mostly clear"),
        2 => (if day { "cloudsun" } else { "cloud" }, "Partly cloudy"),
        3 => ("cloud", "Overcast"),
        4..=48 => ("fog", "Fog"),
        49..=57 => ("rain", "Drizzle"),
        58..=67 => ("rain", "Rain"),
        68..=77 => ("snow", "Snow"),
        78..=82 => ("rain", "Showers"),
        83..=86 => ("snow", "Snow showers"),
        _ => ("storm", "Thunderstorm"),
    }
}
fn icon(t: &Theme, c: i64, day: bool, s: f32) -> El {
    let n = wmo(c, day).0;
    ico(n, s).color(t.wx(if n == "cloudsun" { "sun" } else { n }))
}
fn read(place: String, v: &Value) -> Option<Data> {
    let (c, h, d) = (&v["current"], &v["hourly"], &v["daily"]);
    let f = |v: &Value| v.as_f64().unwrap_or(0.0);
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    let hours = h["time"].as_array()?.iter().enumerate().map(|(i, t)| Hour { at: s(t), code: f(&h["weather_code"][i]) as i64, day: f(&h["is_day"][i]) != 0.0, t: f(&h["temperature_2m"][i]) }).collect();
    let days: Vec<Day> = d["time"].as_array()?.iter().enumerate().take(6).map(|(i, t)| Day { date: s(t), code: f(&d["weather_code"][i]) as i64, lo: f(&d["temperature_2m_min"][i]), hi: f(&d["temperature_2m_max"][i]) }).collect();
    if days.is_empty() {
        return None;
    }
    Some(Data {
        place,
        code: f(&c["weather_code"]) as i64,
        day: f(&c["is_day"]) != 0.0,
        t: f(&c["temperature_2m"]),
        feels: f(&c["apparent_temperature"]),
        humidity: f(&c["relative_humidity_2m"]),
        wind: f(&c["wind_speed_10m"]),
        sunrise: s(&d["sunrise"][0]),
        sunset: s(&d["sunset"][0]),
        offset: f(&v["utc_offset_seconds"]),
        hours,
        days,
    })
}
pub fn load(a: &mut App, force: bool) {
    if a.wx.busy {
        a.wx.again |= force; // the city changed while the old one was being asked for
        return;
    }
    if !force && a.wx.data.is_some() && a.now() - a.wx.at < 15.0 * 60000.0 {
        return;
    }
    a.wx.busy = true;
    let city = a.cfg.city.clone();
    a.job(move || online::weather(&city), |a, r| {
        a.wx.busy = false;
        match r.and_then(|(p, v)| read(p, &v).ok_or("no answer from the service".to_string())) {
            Ok(d) => {
                a.wx.at = a.now();
                a.wx.data = Some(d);
                a.wx.err.clear();
            }
            Err(e) => a.wx.err = e,
        }
        if std::mem::take(&mut a.wx.again) {
            load(a, true);
        }
        a.dirty();
    });
}
fn deg(v: f64) -> String {
    format!("{:.0}°", v.round() + 0.0)
}
/// for the bar: the symbol and the degrees
pub fn small(a: &App) -> (El, String) {
    match &a.wx.data {
        Some(d) => (icon(&a.theme, d.code, d.day, 16.0), deg(d.t)),
        None => (ico("cloud", 16.0).color(a.theme.dim), "\u{2013}".into()),
    }
}
/// for Home: the symbol, what it's like now, the day's highest and lowest
pub fn brief(a: &App) -> (El, El, String) {
    let t = &a.ptheme;
    let Some(d) = &a.wx.data else {
        return (ico("cloud", 34.0).color(t.wx("cloud")), text(if a.wx.err.is_empty() { "Weather…" } else { "Weather unavailable" }).size(16.0).bold(), String::new());
    };
    let l = row(vec![text(deg(d.t)).size(20.0).bold(), text(wmo(d.code, d.day).1).size(16.0).bold().shrink()]).gap(9.0);
    (icon(t, d.code, d.day, 38.0), l, format!("High {} · Low {}", deg(d.days[0].hi), deg(d.days[0].lo)))
}
/// the next hours, from the current one; the list is in that city's own time
fn from_now(d: &Data, now: f64) -> usize {
    let s = ((now / 1000.0 + d.offset) as i64).max(0);
    let w = When::on(s.div_euclid(86400));
    let (h, m) = (s.rem_euclid(86400) / 3600, s.rem_euclid(3600) / 60);
    let at = format!("{:04}-{:02}-{:02}T{h:02}:{m:02}", w.y, w.m, w.d);
    d.hours.iter().position(|x| x.at > at).unwrap_or(d.hours.len()).saturating_sub(1)
}
/// the island of the weather: now, the next hours, the next days
pub fn glance(a: &App) -> El {
    let t = &a.ptheme;
    let Some(d) = &a.wx.data else {
        return empty(t, None, &if a.wx.err.is_empty() { "Loading weather…".into() } else { format!("Weather unavailable: {}", a.wx.err) }).h(120.0);
    };
    let now = row(vec![
        icon(t, d.code, d.day, 44.0),
        text(deg(d.t)).size(38.0).weight(300).lh(1.0).spacing(-1.5),
        col(vec![text(wmo(d.code, d.day).1).size(12.5).bold().end(), sub(t, format!("High {} · Low {}", deg(d.days[0].hi), deg(d.days[0].lo))).end(), sub(t, format!("Feels like {}", deg(d.feels))).end()]).grow(1.0),
    ])
    .gap(12.0);
    let hours = d.hours.iter().skip(from_now(d, now_ms())).step_by(2).take(6).enumerate().map(|(k, h)| {
        let mut c = col(vec![text(if k == 0 { "Now" } else { h.at.get(11..16).unwrap_or("") }).size(10.5).color(t.dim), icon(t, h.code, h.day, 20.0), text(deg(h.t)).size(12.0).bold()]).gap(6.0).grow(1.0);
        c.align = Al::Center;
        c
    });
    let days = d.days.iter().skip(1).take(3).enumerate().map(|(i, x)| {
        let n = |r: std::ops::Range<usize>| x.date.get(r).and_then(|s| s.parse().ok()).unwrap_or(1);
        let name = if i == 0 { "Tomorrow" } else { DAYS[(day_number(n(0..4), n(5..7), n(8..10)) + 4).rem_euclid(7) as usize] };
        row(vec![text(name).size(12.0).grow(1.0), icon(t, x.code, true, 17.0), text(deg(x.lo)).size(12.0).color(t.dim).end().w(30.0), text(deg(x.hi)).size(12.0).bold().end().w(30.0)]).gap(8.0)
    });
    col(vec![now, row(hours.collect()).pad(10.0, 4.0).radius(t.radius(14.0)).bg(t.card), col(days.collect()).gap(7.0).pad(0.0, 4.0)]).gap(12.0)
}
pub fn place(a: &App) -> String {
    a.wx.data.as_ref().map_or("Weather".into(), |d| d.place.clone())
}
pub fn view(a: &App) -> El {
    let t = &a.ptheme;
    let Some(d) = &a.wx.data else {
        let s = if a.wx.err.is_empty() { "Loading weather…".into() } else { format!("Weather unavailable: {}", a.wx.err) };
        return row(vec![card(t, empty(t, None, &s)).grow(1.0)]).align(Al::Stretch);
    };
    let mut now = col(vec![
        text(&d.place).size(13.0).bold(),
        row(vec![icon(t, d.code, d.day, 54.0), text(deg(d.t)).size(46.0).weight(300).lh(1.0).spacing(-2.0)]).gap(14.0),
        col(vec![text(wmo(d.code, d.day).1).bold(), sub(t, format!("Feels like {}", deg(d.feels)))]),
    ]);
    now.justify = Ju::Between;
    let from = from_now(d, now_ms());
    let hm = |s: &str| s.get(11..16).unwrap_or("").to_string();
    let hours = d.hours.iter().skip(from).take(7).enumerate().map(|(k, h)| {
        let l = text(if k == 0 { "Now".into() } else { hm(&h.at) }).size(11.0);
        let mut c = col(vec![if k == 0 { l.bold() } else { l.color(t.dim) }, icon(t, h.code, h.day, 24.0), text(deg(h.t)).bold()]).gap(9.0).grow(1.0);
        c.align = Al::Center;
        c
    });
    let mut hours = row(hours.collect());
    hours.align = Al::Center;
    let det = |i: &str, l: &str, v: String| row(vec![ico(i, 18.0).color(t.dim), col(vec![sub(t, l).size(10.5).lh(1.3), text(v).size(12.0).bold().lh(1.3)])]).gap(8.0);
    let details = grid(4, vec![
        det("drop", "Humidity", format!("{:.0}%", d.humidity)),
        det("wind", "Wind", format!("{:.0} km/h", d.wind)),
        det("sunrise", "Sunrise", hm(&d.sunrise)),
        det("moon", "Sunset", hm(&d.sunset)),
    ])
    .gap(8.0);
    let lo = d.days.iter().map(|x| x.lo).fold(f64::MAX, f64::min);
    let span = (d.days.iter().map(|x| x.hi).fold(f64::MIN, f64::max) - lo).max(1.0);
    let days = d.days.iter().enumerate().map(|(i, x)| {
        let name = match i {
            0 => "Today",
            1 => "Tomorrow",
            _ => {
                let n = |r: std::ops::Range<usize>| x.date.get(r).and_then(|s| s.parse().ok()).unwrap_or(1);
                &DAYS[(day_number(n(0..4), n(5..7), n(8..10)) + 4).rem_euclid(7) as usize][..3]
            }
        };
        let (p, q, track) = (((x.lo - lo) / span) as f32, ((x.hi - lo) / span) as f32, t.track);
        let range = draw(move |g, r, _, _| {
            g.fill(r, 2.0, track);
            let (x0, x1) = (r.x + r.w * p, r.x + r.w * q);
            let bar = gfx::rect(x0, r.y, (x1 - x0).max(4.0), r.h);
            g.gradient(bar, (2.0, 2.0), rgb(0x6cb8ff), rgb(0xffc531), true);
        })
        .h(4.0)
        .grow(1.0);
        row(vec![text(name).w(66.0), stack(vec![icon(t, x.code, true, 19.0)]).w(22.0), text(deg(x.lo)).color(t.dim).end().w(28.0), range, text(deg(x.hi)).bold().end().w(28.0)]).gap(8.0)
    });
    let mut days = col(days.collect());
    days.justify = Ju::Between;
    row(vec![card(t, now).w(210.0), col(vec![card(t, hours).grow(1.0), card(t, details)]).gap(10.0).grow(1.0), card(t, days).w(270.0)]).align(Al::Stretch).gap(10.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_hour_in_that_city() {
        let h = |s: &str| Hour { at: s.into(), ..Default::default() };
        let d = Data { offset: 3600.0, hours: vec![h("1970-01-01T00:00"), h("1970-01-01T01:00"), h("1970-01-01T02:00"), h("1970-01-01T03:00")], ..Default::default() };
        assert_eq!(from_now(&d, 0.0), 1);
        assert_eq!(from_now(&d, 3599.0 * 1000.0), 1);
        assert_eq!(from_now(&d, 3600.0 * 1000.0), 2);
        assert_eq!(wmo(61, true), ("rain", "Rain"));
    }
}
