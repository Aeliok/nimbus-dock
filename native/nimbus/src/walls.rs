//! Wallpapers: the folder is read only when one presses Refresh (or picks a folder). Its pictures are shrunk once into small
//! JPEGs kept with Nimbus's data, and the section shows those: opening it reads no photos.
use crate::app::App;
use crate::color::*;
use crate::gfx::{Img, Pic};
use crate::kit::*;
use crate::sys::{ext, log, now_ms};
use crate::ui::*;
use crate::work::{Msg, Post};
use crate::*;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq)]
struct Wall {
    name: String,
    path: String,
    thumb: String,
}
#[derive(Default)]
pub struct Walls {
    all: Vec<Wall>,
    indexed: bool,
    cur: String,
    /// the one that is taking the place of another right now
    busy_with: Option<String>,
    scan: Option<(i64, i64)>,
    pics: HashMap<String, Option<Img>>,
    want: RefCell<Vec<String>>,
    busy: HashSet<String>,
    /// bring the one in use into view, once the grid is there
    show: bool,
}
const COLS: usize = 5;
const ROWS: usize = 3;
const GAP: f32 = 10.0;
const TALL: f32 = 105.0;

fn dir(a: &App) -> PathBuf {
    a.dir.join("wallthumbs")
}
fn from_url(u: &str) -> String {
    let Some(s) = u.strip_prefix("file:///") else { return u.into() };
    let (b, mut o, mut i) = (s.as_bytes(), Vec::new(), 0);
    while i < b.len() {
        match (b[i], s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(v)) => {
                o.push(v);
                i += 3;
            }
            (c, _) => {
                o.push(if c == b'/' { b'\\' } else { c });
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&o).into_owned()
}
fn to_url(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    format!("file:///{}", s.split('/').map(|x| online::enc(x).replace("%3A", ":")).collect::<Vec<_>>().join("/"))
}
fn index(f: &Path, folder: &str) -> Option<Vec<Wall>> {
    let v: Value = serde_json::from_slice(&std::fs::read(f).ok()?).ok()?;
    if v["folder"] != folder {
        return None;
    }
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    let mut all: Vec<Wall> = v["items"].as_array()?.iter().map(|x| Wall { name: s(&x["name"]), path: s(&x["path"]), thumb: from_url(&s(&x["thumb"])) }).collect();
    // the last one put in the folder comes first ("Date created" in Explorer)
    all.sort_by_cached_key(|w| std::cmp::Reverse(std::fs::metadata(&w.path).and_then(|m| m.created()).ok()));
    Some(all)
}
pub fn load(a: &mut App) {
    let (f, folder) = (dir(a).join("index.json"), a.cfg.wall_folder.clone());
    a.job(move || index(&f, &folder), |a, r| {
        let w = &mut a.walls;
        w.indexed = r.is_some();
        w.all = r.unwrap_or_default();
        w.show = true;
        a.dirty();
    });
    a.ask("wallget", json!({}), |a, r| {
        a.walls.cur = r.ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
        a.walls.show = true;
        a.dirty();
    });
}
/// the grid is on screen: the one in use is brought into view the first time
pub fn beat(a: &mut App) {
    if !a.walls.show || a.walls.all.is_empty() || a.walls.cur.is_empty() {
        return;
    }
    a.walls.show = false;
    let Some(i) = a.panel.open else { return };
    let list = shown(a);
    let Some(n) = list.iter().position(|w| in_use(a, w)) else { return };
    let ui = a.wins[i].ui.clone();
    if across(a) {
        let w = (panel::inner(a.wins[i].at[2] as f32 / a.wins[i].z) - GAP * 4.0) / COLS as f32;
        ui.scroll_set("walls", (n / ROWS) as f32 * (w + GAP) - 2.0 * (w + GAP), true);
    } else {
        ui.scroll_set("walls", (n / COLS) as f32 * (TALL + GAP) - 120.0, true);
    }
    a.dirty();
}
fn across(a: &App) -> bool {
    a.cfg.wall_scroll == "horizontal"
}
fn in_use(a: &App, w: &Wall) -> bool {
    w.path.eq_ignore_ascii_case(&a.walls.cur)
}
fn shown(a: &App) -> Vec<&Wall> {
    let q = panel::text(a, "wsearch").trim().to_lowercase();
    a.walls.all.iter().filter(|w| q.is_empty() || w.name.to_lowercase().contains(&q)).collect()
}
/// one click and it's on the desktop; the dock's colours follow right away when they come from the wallpaper
fn choose(a: &mut App, path: &str) {
    if path.eq_ignore_ascii_case(&a.walls.cur) {
        return;
    }
    let was = std::mem::replace(&mut a.walls.cur, path.into());
    a.dirty();
    if a.walls.busy_with.is_none() {
        put(a, path.into(), was);
    } // otherwise it comes after the one that is arriving, and those chosen in the meantime are skipped
}
/// the desktop now goes softly from the one it has to `path` (fade.rs); `was`: the one it has
fn put(a: &mut App, path: String, was: String) {
    a.walls.busy_with = Some(path.clone());
    let desk = fade::desktop().filter(|_| !a.bench && !a.d.fullscreen && fade::wanted()).map(|h| h.0 as isize);
    a.job(move || desk.and_then(|h| fade::start(h, fade::BELOW_ALL)), move |a, f| {
        a.ask("wallset", json!({ "path": path }), move |a, r| {
            let ok = r.is_ok();
            match r {
                Ok(_) => {
                    look::refresh(a);
                    // of an HDR picture the colours are taken from the copy Windows makes, a little later
                    for ms in [2000.0, 6000.0] {
                        a.after(ms, look::refresh);
                    }
                }
                Err(e) => {
                    log(&format!("wallpaper: {e}"));
                    if a.walls.cur == path {
                        a.walls.cur = was.clone();
                    }
                }
            }
            a.dirty();
            let now = if ok { path } else { was };
            let Some(f) = f else { return arrived(a, now) };
            if ok {
                let _ = f.go.send(());
            }
            a.job(move || f.over.recv_timeout(std::time::Duration::from_secs(12)).is_ok(), move |a, _| arrived(a, now));
        });
    });
}
fn arrived(a: &mut App, now: String) {
    a.walls.busy_with = None;
    let next = a.walls.cur.clone();
    if !next.eq_ignore_ascii_case(&now) {
        put(a, next, now);
    }
}
// ---------------------------------------------------------------- the small pictures
impl Walls {
    /// they are read again, from their small copies, when the section is opened
    pub fn rest(&mut self) {
        self.pics.clear();
    }
}
/// after a frame: what it wanted to show and wasn't there; what is far from the eye is let go
pub fn flush(a: &mut App) {
    let want: Vec<String> = a.walls.want.borrow_mut().drain(..).collect();
    if a.walls.pics.len() > 150 {
        let keep: HashSet<&String> = want.iter().collect();
        a.walls.pics.retain(|k, _| keep.contains(k));
    }
    for f in want {
        if a.walls.pics.contains_key(&f) || !a.walls.busy.insert(f.clone()) {
            continue;
        }
        let g = f.clone();
        a.job(move || images::read_file(&g, 0, 0), move |a, p| {
            a.walls.busy.remove(&f);
            a.walls.pics.insert(f, p.map(Rc::new));
            a.dirty();
        });
    }
}
fn shrink(p: &str) -> Option<Pic> {
    images::thumb(p, 360, 220, false).or_else(|| images::read_file(p, 360, 0))
}
fn read(dir: &Path, folder: &str, post: &Post) -> Option<Vec<Wall>> {
    std::fs::create_dir_all(dir).ok()?;
    let mut names: Vec<String> = std::fs::read_dir(folder).map(|d| d.flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    names.retain(|n| matches!(ext(n).as_str(), "jpg" | "jpeg" | "png" | "bmp" | "webp" | "gif" | "jxr" | "wdp" | "hdp"));
    names.sort_by_key(|n| n.to_lowercase());
    let old: HashMap<String, String> = index(&dir.join("index.json"), folder).unwrap_or_default().into_iter().map(|w| (w.path, w.thumb)).collect();
    let made = std::fs::metadata(dir.join("index.json")).and_then(|m| m.modified()).ok();
    let (mut all, mut keep) = (Vec::new(), HashSet::from(["index.json".to_string()]));
    let total = names.len();
    for (i, name) in names.into_iter().enumerate() {
        let p = Path::new(folder).join(&name);
        let Ok(m) = p.metadata() else { continue };
        let path = p.to_string_lossy().into_owned();
        // only new or changed pictures are shrunk again
        let kept = old.get(&path).filter(|t| Path::new(t).is_file() && made.is_some_and(|x| m.modified().is_ok_and(|y| y < x)));
        let thumb = match kept {
            Some(t) => PathBuf::from(t),
            None => {
                let out = dir.join(format!("{:016x}.jpg", ui::hash(&(path.to_lowercase(), m.len(), m.modified().ok()))));
                let Some(b) = shrink(&path).and_then(|p| images::jpeg(&p, 0.82)) else { continue };
                if std::fs::write(&out, b).is_err() {
                    continue;
                }
                out
            }
        };
        keep.insert(thumb.file_name().unwrap_or_default().to_string_lossy().into_owned());
        all.push(Wall { name, path, thumb: thumb.to_string_lossy().into_owned() });
        if i % 5 == 0 {
            post.send(Msg::Event("wallprogress".into(), json!([i + 1, total])));
        }
    }
    let items: Vec<Value> = all.iter().map(|w| json!({ "name": w.name, "path": w.path, "thumb": to_url(Path::new(&w.thumb)) })).collect();
    std::fs::write(dir.join("index.json"), json!({ "folder": folder, "items": items, "at": now_ms() }).to_string()).ok()?;
    for f in std::fs::read_dir(dir).ok()?.flatten() {
        let n = f.file_name().to_string_lossy().into_owned();
        if n.ends_with(".jpg") && !keep.contains(&n) {
            let _ = std::fs::remove_file(f.path());
        }
    }
    log(&format!("wallpapers: {} pictures indexed", all.len()));
    Some(all)
}
fn scan(a: &mut App) {
    if a.walls.scan.is_some() {
        return;
    }
    a.walls.scan = Some((0, 0));
    let (d, folder, post) = (dir(a), a.cfg.wall_folder.clone(), a.work.post.clone());
    a.job(move || read(&d, &folder, &post), |a, _| {
        a.walls.scan = None;
        a.walls.pics.clear();
        load(a);
    });
}
pub fn progress(a: &mut App, v: &Value) {
    if a.walls.scan.is_some() {
        a.walls.scan = Some((v[0].as_i64().unwrap_or(0), v[1].as_i64().unwrap_or(0)));
    }
}

// ---------------------------------------------------------------- how it looks
fn one(a: &App, ui: &Ui, w: &Wall, cw: f32, ch: f32, dim: bool) -> El {
    let t = &a.ptheme;
    a.walls.want.borrow_mut().push(w.thumb.clone());
    let key = format!("wall:{}", w.path);
    let hov = ui.hovered(hash(&key) << 3);
    let q = t.radius(14.0);
    let mut k = Vec::new();
    if let Some(Some(p)) = a.walls.pics.get(&w.thumb) {
        let shade = ui.to(&format!("d{key}"), if dim && !hov { 0.28 } else { 0.0 }, 220.0, Ease::Linear);
        k.push(pic(p, cw, ch).cover().radius(q));
        if shade > 0.0 {
            k.push(el(Dir::Stack).w(cw).h(ch).radius(q).bg(black(shade)));
        }
    }
    let cur = in_use(a, w);
    let ring = ui.to(&format!("r{key}"), if cur { 1.0 } else { 0.0 }, 220.0, Ease::Linear);
    if ring > 0.0 {
        let c = t.accent.fade(ring);
        k.push(draw(move |p, r, _, _| p.stroke(r.grow(2.0), (q + 2.0, q + 2.0), 2.0, c)).at(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert(true));
    }
    if cur {
        k.push(row(vec![ico("check", 14.0)]).center().sq(20.0).radius(10.0).bg(t.accent_bg).color(t.accent_fg).at(None, Some(7.0), Some(7.0), None));
    }
    let path = w.path.clone();
    let e = stack(k).w(cw).h(ch).radius(q).bg(t.card).lit_over(glow(t)).pop(1.075).press(0.95).key(key).click(move |a, _| choose(a, &path));
    if hov { e.shade(10.0, 26.0, 0.45) } else { e }
}
pub fn view(a: &App, i: usize, ui: &Ui, vw: f32) -> El {
    let t = &a.ptheme;
    let all = shown(a);
    let count = match a.walls.scan {
        Some((d, n)) => format!("Reading {d}/{n}…"),
        None if all.is_empty() => String::new(),
        None => format!("{} wallpaper{}", all.len(), if all.len() > 1 { "s" } else { "" }),
    };
    let head = row(vec![
        txt(t, a.panel.focus == Some("wsearch"), row(vec![ico("search", 15.0).color(t.dim), field(a, "wsearch", "Search wallpapers", 12.0)]).gap(8.0)).w(230.0),
        sub(t, count).grow(1.0),
        seg_ico(t, &[("vertical", "scrollv", "Scroll up and down"), ("horizontal", "scrollh", "Scroll sideways")], &a.cfg.wall_scroll, |a, v| {
            dock::save(a, json!({ "wallScroll": v }));
            a.walls.show = true;
        })
        .key("wdir"),
        chip_ico(t, "restart", "Refresh", "wscan").off(a.walls.scan.is_some()).click(|a, _| scan(a)),
        chip_ico(t, "folder", "Choose folder", "wpick").click(|a, _| {
            settings::pick(a, settings::Pick::Folder, |a, v| {
                if let Some(f) = v.into_iter().next() {
                    dock::save(a, json!({ "wallFolder": f }));
                    a.walls.scan = None;
                    scan(a);
                }
            })
        }),
    ])
    .gap(8.0);
    let vh = a.wins[i].at[3] as f32 / a.wins[i].z;
    let h = (vh - 250.0).min(372.0);
    let cw = (panel::inner(vw) - GAP * 4.0) / COLS as f32;
    let some = ui.over.borrow().len() > 1 && all.iter().any(|w| ui.hovered(hash(&format!("wall:{}", w.path)) << 3));
    let g = if all.is_empty() {
        empty(t, None, if !a.walls.all.is_empty() { "No results" } else if a.walls.indexed { "No images in this folder" } else { "Press Refresh to read the folder" }).h(h)
    } else {
        // only what is near the eye is there
        let (side, per, long) = if across(a) { (true, ROWS, cw) } else { (false, COLS, TALL) };
        let n = all.len().div_ceil(per);
        let seen = if side { panel::inner(vw) } else { h };
        let at = ui.scroll_state("walls").0;
        let from = ((at / (long + GAP)) as usize).saturating_sub(2).min(n - 1);
        let to = (((at + seen) / (long + GAP)) as usize + 3).min(n);
        let ch = if side { (h - 16.0 - GAP * 2.0) / ROWS as f32 } else { TALL };
        let skip = |k: usize| k as f32 * (long + GAP);
        let mut v = vec![el(Dir::Stack).w(if side { skip(from) } else { 0.0 }).h(if side { 0.0 } else { skip(from) })];
        for l in all.chunks(per).skip(from).take(to - from) {
            let k = l.iter().map(|w| one(a, ui, w, cw, ch, some)).collect();
            v.push(if side { col(k).gap(GAP).mar(0.0, GAP, 0.0, 0.0).align(Al::Start) } else { row(k).gap(GAP).mar(0.0, 0.0, GAP, 0.0) });
        }
        let rest = skip(n - to);
        v.push(el(Dir::Stack).w(if side { rest } else { 0.0 }).h(if side { 0.0 } else { rest }));
        if side {
            row(v).align(Al::Start).pad(8.0, 8.0).h(h).scroll_x("walls").mar(0.0, -8.0, -8.0, -8.0)
        } else {
            let mut c = col(v);
            c.align = Al::Start;
            stack(vec![c]).pad(8.0, 8.0).h(h).scroll_y("walls").mar(0.0, -8.0, -8.0, -8.0)
        }
    };
    col(vec![head, g]).gap(2.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses_of_files() {
        let p = r"C:\Users\a b\è#1.jpg";
        assert_eq!(from_url(&to_url(Path::new(p))), p);
        assert_eq!(from_url("file:///C:/x/a%20b.jpg"), r"C:\x\a b.jpg");
    }
}
