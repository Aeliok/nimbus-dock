//! The volume on another monitor: the island lives in the dock of the main one, and here the figure comes up where one is
//! looking. It only shows: the mouse goes through it
use crate::app::{App, Kind};
use crate::gfx::*;
use crate::kit::*;
use crate::ui::*;
use crate::*;

#[derive(Default)]
pub struct Osd {
    win: Option<usize>,
    vol: f32,
    mute: bool,
    out: Option<f64>,
    t: u64,
    gen: u32,
}
pub fn show(a: &mut App, screen: usize, vol: f32, mute: bool) {
    let i = a.osd.win.unwrap_or_else(|| a.add_win(Kind::Osd, screen));
    a.osd.win = Some(i);
    if !a.wins[i].shown {
        a.osd.gen += 1;
    }
    (a.osd.vol, a.osd.mute, a.osd.out) = (vol, mute, None);
    a.wins[i].screen = screen;
    dock::place(a, i);
    a.show_win(i, true);
    a.dirty_win(i);
    let mut t = a.osd.t;
    a.work.cancel(&mut t);
    a.osd.t = a.after(1500.0, move |a| {
        a.osd.out = Some(a.now());
        a.dirty_win(i);
        a.osd.t = a.after(240.0, move |a| {
            a.osd.t = 0;
            a.show_win(i, false);
        });
    });
}
pub fn view(a: &App, i: usize, ui: &Ui) -> (El, R) {
    let (w, t, o) = (&a.wins[i], &a.ptheme, &a.osd);
    let v = if o.mute { 0.0 } else { o.vol / 100.0 };
    let come = Ease::Glide.at(ui.since(hash(&("osd", o.gen)), 0.0, 260.0));
    let gone = o.out.map_or(0.0, |t| {
        ui.keep();
        (((a.now() - t) / 220.0) as f32).min(1.0)
    });
    let e = row(vec![ico(if v <= 0.0 { "mute" } else { "vol" }, 19.0).color(t.accent), meter(t, "osd", v, 8.0, t.fill).w(190.0), text(if o.mute { "Off".into() } else { format!("{:.0}", o.vol) }).bold().end().w(28.0)])
        .gap(12.0)
        .pad(13.0, 18.0)
        .radius(t.outer(24.0))
        .bg(t.float)
        .ring(0.0, t.edge)
        .shade(8.0, 22.0, 0.45)
        .key("osd")
        .opacity(come * (1.0 - gone));
    // above the dock of that screen, if there is one
    let dock = a.d.bars.iter().find(|b| b.on && !b.hidden && a.wins[b.win].screen == w.screen).map(|b| b.goal.get().h + 24.0);
    let off = Some(dock.unwrap_or(44.0) - 14.0 * (1.0 - come));
    (stack(vec![if a.cfg.top() { e.at(off, None, None, None) } else { e.at(None, None, off, None) }]), R::default())
}