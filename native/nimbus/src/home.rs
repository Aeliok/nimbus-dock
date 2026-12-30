//! Home: the player in the middle; the day on its left, the PC on its right
use crate::app::App;
use crate::color::*;
use crate::kit::*;
use crate::sys::When;
use crate::theme::{Controls, Theme};
use crate::ui::*;
use crate::*;

fn plate(t: &Theme, bg: C, k: El) -> El {
    let e = row(vec![k]).center().sq(58.0).radius(t.radius(17.0));
    match t.ctl {
        Controls::Glyph => e,
        Controls::Outline => e.ring(1.2, t.ring.unwrap_or(NONE)),
        _ => e.bg(bg),
    }
}
fn side(t: &Theme, k: Vec<El>, tab: &'static str) -> El {
    card(t, row(k).gap(14.0)).grow(1.0).hbg(t.card_hi).key(format!("go:{tab}")).click(move |a, _| panel::select(a, tab))
}
pub fn pct(v: f32) -> String {
    format!("{v:.0} %")
}
pub fn view(a: &App, i: usize, _ui: &Ui) -> El {
    let t = &a.ptheme;
    let now = When::now();
    let day = plate(t, t.accent.a(0.18), text(now.d.to_string()).size(29.0).bold().lh(1.0).spacing(-0.8).color(if t.bare() { t.fg } else { t.accent.mix(t.fg, 0.45) }).mid());
    let date = side(
        t,
        vec![
            day,
            col(vec![
                row(vec![text(now.day_name()).size(16.0).bold().color(if t.ctl == Controls::Themed { t.accent } else { t.fg }), text(now.month_name()).size(16.0).bold().color(t.dim).shrink()]).gap(5.0),
                sub(t, a.cal.next(a).unwrap_or_else(|| "Nothing planned".into())),
            ])
            .gap(1.0)
            .grow(1.0),
        ],
        "calendar",
    );
    let (ic, l1, l2) = weather::brief(a);
    let wx = side(t, vec![plate(t, t.card_hi, ic), col(vec![l1, sub(t, l2)]).gap(1.0).grow(1.0)], "weather");
    let s = &a.sys;
    let rnd = |icon: &str, k: &str, on: Option<bool>| tog(t, icon, on == Some(true)).key(k).press(0.92);
    let mut togs = row(vec![
        rnd("wifi", "h:wifi", s.wifi).click(|a, _| sysctl::radio(a, "wifi")).right(|a, _| win_page(a, "ms-settings:network-wifi")),
        rnd("bt", "h:bt", s.bt).click(|a, _| sysctl::radio(a, "bt")).right(|a, _| win_page(a, "ms-settings:bluetooth")),
        rnd("moon", "h:dark", s.dark).click(|a, _| sysctl::set_dark(a)),
        rnd(if s.mute { "mute" } else { "vol" }, "h:mute", Some(!s.mute)).click(|a, _| {
            let m = !a.sys.mute;
            sysctl::set_mute(a, m)
        }),
        rnd("sliders", "h:all", None).click(|a, _| panel::select(a, "controls")),
    ]);
    togs.justify = Ju::Between;
    let mut quick = card(t, col(vec![togs, level(t, "vol", "vol", s.vol, sysctl::set_volume)]).gap(9.0)).grow(1.0);
    quick.justify = Ju::Center;
    let st = s.stats.as_ref();
    let stat = |k: &str, v: Option<f32>, c: C| {
        row(vec![lbl(t, k).w(34.0), meter(t, k, v.unwrap_or(0.0) / 100.0, 6.0, c).grow(1.0), text(v.map_or("–".into(), pct)).size(11.5).bold().end().w(66.0)]).gap(8.0)
    };
    let net = row(vec![lbl(t, "Net").w(34.0), sub(t, st.map_or("–".into(), |s| format!("↓ {}   ↑ {}", monitor::rate(s.rx), monitor::rate(s.tx)))).grow(1.0)]).gap(8.0);
    let mut pc = side(t, vec![col(vec![stat("CPU", st.map(|s| s.cpu), t.sys[0]), stat("RAM", st.map(|s| (s.mem.0 / s.mem.1 * 100.0) as f32), t.sys[2]), net]).gap(7.0).grow(1.0)], "monitor");
    pc.align = Al::Center;
    row(vec![col(vec![date, wx]).gap(10.0).grow(1.0), media::small(a, i).w(380.0), col(vec![quick, pc]).gap(10.0).grow(1.0)]).align(Al::Stretch).gap(10.0)
}
/// a page of Windows' own settings
pub fn win_page(a: &mut App, p: &str) {
    a.open(p);
    pop::hide(a);
    panel::close(a, "Windows settings");
}
