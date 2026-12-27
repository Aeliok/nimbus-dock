//! What has just been notified: bottom right, above the dock
use crate::app::{App, Kind};
use crate::gfx::*;
use crate::kit::*;
use crate::ui::*;
use crate::*;

struct Toast {
    id: u64,
    app: String,
    app_id: String,
    title: String,
    body: String,
    out: Option<f64>,
    t: u64,
}
#[derive(Default)]
pub struct Toasts {
    pub win: Option<usize>,
    /// the newest first
    all: Vec<Toast>,
    seq: u64,
}
const MAX: usize = 3;
const STAY: f64 = 6000.0;

impl Toasts {
    pub fn titles(&self) -> Vec<&str> {
        self.all.iter().filter(|t| t.out.is_none()).map(|t| t.title.as_str()).collect()
    }
}
/// reminders, the timer
pub fn notify(a: &mut App, title: &str, body: &str) {
    show(a, "Nimbus".into(), String::new(), title.into(), body.into());
}
pub fn show(a: &mut App, app: String, app_id: String, title: String, body: String) {
    a.toast.seq += 1;
    let id = a.toast.seq;
    a.toast.all.insert(0, Toast { id, app, app_id, title, body, out: None, t: 0 });
    later(a, id, STAY);
    let old: Vec<u64> = a.toast.all.iter().filter(|t| t.out.is_none()).skip(MAX).map(|t| t.id).collect();
    old.into_iter().for_each(|t| close(a, t));
    let d = a.main_win();
    let i = match a.toast.win {
        Some(i) => i,
        None => {
            let i = a.add_win(Kind::Toast, a.wins[d].screen);
            a.toast.win = Some(i);
            i
        }
    };
    let (at, z) = (a.wins[d].at, a.wins[d].z);
    a.wins[i].screen = a.wins[d].screen;
    a.place_win(i, at, z);
    a.show_win(i, true);
    a.dirty_win(i);
}
fn later(a: &mut App, id: u64, ms: f64) {
    let t = a.after(ms, move |a| close(a, id));
    if let Some(x) = a.toast.all.iter_mut().find(|x| x.id == id) {
        x.t = t;
    }
}
fn close(a: &mut App, id: u64) {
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
fn one(a: &App, z: f32, x: &Toast) -> El {
    let t = &a.ptheme;
    let ic = if x.app_id.is_empty() {
        stack(vec![ico("bell", 18.0)]).center().sq(32.0).radius(t.radius(9.0)).bg(t.card_hi)
    } else {
        icon_box(a, &format!("shell:AppsFolder\\{}", x.app_id), 32.0, z, 9.0, &notes::first(&x.app))
    };
    let mut words = vec![sub(t, &x.app)];
    if !x.title.is_empty() {
        words.push(text(&x.title).bold());
    }
    if !x.body.is_empty() {
        words.push(text(&x.body).size(11.5).lh(1.35).color(t.dim).lines(2));
    }
    let (id, app) = (x.id, x.app_id.clone());
    row(vec![ic, col(words).gap(1.0).grow(1.0), notes::cross(18.0).key(format!("tx:{id}")).click(move |a, _| close(a, id))])
        .align(Al::Start)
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
            if app.is_empty() {
                let w = a.main_win();
                panel::open(a, w, "notifs");
            } else {
                start::launch(a, &app);
            }
            close(a, id);
        })
}
pub fn view(a: &App, i: usize, ui: &Ui) -> (El, R) {
    let w = &a.wins[i];
    let (vw, vh) = (w.at[2] as f32 / w.z, w.at[3] as f32 / w.z);
    let cx = Cx { g: &a.g, z: w.z, ui };
    let (top, m) = (a.cfg.top(), a.main_win());
    let dock = a.bar(m).map(|b| b.goal.get()).filter(|r| r.w > 0.0);
    let floor = if top { dock.map_or(0.0, |r| r.bottom()) + 10.0 } else { dock.map_or(vh, |r| r.y) - 10.0 };
    // beside the panel when that is on this side
    let beside = a.cfg.full() && a.panel.open == Some(m) && a.panel.side == 1.0;
    let right = ui.to("tside", if beside { a.wins[m].hot.x - 12.0 } else { vw - 22.0 }, 300.0, Ease::Settle);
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
