//! The PC's figures
use crate::app::App;
use crate::kit::*;
use crate::sys;
use crate::ui::*;

pub fn gb(b: f64) -> String {
    format!("{:.1} GB", b / 1073741824.0)
}
pub fn rate(b: f64) -> String {
    if b > 1048576.0 {
        format!("{:.1} MB/s", b / 1048576.0)
    } else if b > 1024.0 {
        format!("{:.0} KB/s", b / 1024.0)
    } else {
        format!("{b:.0} B/s")
    }
}
pub fn up(sec: f64) -> String {
    let (h, m) = ((sec / 3600.0) as i64, (sec % 3600.0 / 60.0) as i64);
    if h > 0 { format!("{h} h {m} min") } else { format!("{m} min") }
}
pub fn view(a: &App, _ui: &Ui) -> El {
    let t = &a.ptheme;
    let one = |id: &str, icon: &str, title: &str, c, v: String, s: String, low: El| {
        let mut e = col(vec![row(vec![ico(icon, 17.0).color(c), lbl(t, title).size(12.0)]).gap(7.0).mar(0.0, 0.0, 8.0, 0.0), big(v), sub(t, s), low]);
        e.align = Al::Stretch;
        card(t, e).pad(14.0, 14.0).grow(1.0).clip().key(format!("mon:{id}"))
    };
    let Some(s) = &a.sys.stats else {
        return row(vec![card(t, empty(t, None, "Reading…")).grow(1.0)]).align(Al::Stretch);
    };
    let c = t.sys;
    let line = |n: usize, max: f32, c| spark(a.sys.hist[n].clone(), max, c).h(76.0).at(None, Some(0.0), Some(0.0), Some(0.0));
    let gauge = |id: &str, v: f32, c| {
        col(vec![row(vec![sub(t, "Used").grow(1.0), text(format!("{v:.0}%")).size(11.0).bold()]), meter(t, id, v / 100.0, 8.0, c)]).gap(6.0).at(None, Some(14.0), Some(14.0), Some(14.0))
    };
    let mut v = vec![one("cpu", "cpu", "Processor", c[0], crate::home::pct(s.cpu), format!("Up for {}", up(sys::uptime())), line(0, 100.0, c[0]))];
    if s.gpu >= 0.0 {
        let m = if s.vram.1 > 0.0 { format!("VRAM {} of {}", gb(s.vram.0), gb(s.vram.1)) } else { format!("VRAM {} used", gb(s.vram.0)) };
        v.push(one("gpu", "gpu", "Graphics", c[1], crate::home::pct(s.gpu), m, line(1, 100.0, c[1])));
    }
    v.push(one("ram", "ram", "Memory", c[2], gb(s.mem.0), format!("used of {}", gb(s.mem.1)), gauge("gram", (s.mem.0 / s.mem.1 * 100.0) as f32, c[2])));
    if s.disk.1 > 0.0 {
        v.push(one("disk", "disk", "Disk", c[3], gb(s.disk.0), format!("free on {} ({})", s.drive, gb(s.disk.1)), gauge("gdisk", (100.0 - s.disk.0 / s.disk.1 * 100.0) as f32, c[3])));
    }
    let top = a.sys.hist[2].iter().fold(1024.0, |m: f32, v| m.max(*v));
    v.push(one("net", "net", "Network", c[4], format!("↓ {}", rate(s.rx)), format!("↑ {} up", rate(s.tx)), line(2, top, c[4])));
    row(v).align(Al::Stretch).gap(10.0).h(212.0)
}
