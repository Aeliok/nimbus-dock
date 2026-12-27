//! Pictures of programs and files. The drawing code asks for one by name and size and gets what is ready; what is missing is
//! read and prepared in the background, and the window is drawn again when it arrives.
use crate::app::App;
use crate::gfx::*;
use crate::images::{self, Style};
use crate::sys;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::SystemTime;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Want {
    pub src: String,
    pub px: u32,
    /// in the style chosen for the dock's icons
    pub styled: bool,
    /// in a style of its own: the samples in the settings
    pub sample: Option<Style>,
}
enum Src {
    Loading,
    Ready(Arc<Pic>),
    /// asked again after a while
    None(f64),
}
#[derive(Default)]
pub struct Icons {
    src: HashMap<String, Src>,
    done: HashMap<Want, (u32, Option<Img>)>,
    want: RefCell<HashSet<Want>>,
    busy: HashSet<(Want, u32)>,
    style: Option<Style>,
    /// goes up when the style changes: what was made before is shown until the new one is ready
    gen: u32,
}

pub const THUMB: &str = "thumb:";
const PICTURES: [&str; 14] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "heic", "avif", "mp4", "mov", "mkv", "webm", "avi", "pdf"];
/// has a picture of its own to show (a photo, a video, a PDF)
pub fn pictured(p: &str) -> bool {
    PICTURES.contains(&sys::ext(p).as_str())
}

impl Icons {
    /// `src`: a program, a file, a folder, "shell:AppsFolder\…", or "thumb:" and a file
    pub fn get(&self, src: &str, px: u32, styled: bool) -> Option<Img> {
        if src.is_empty() || px == 0 {
            return None;
        }
        let w = Want { src: src.into(), px, styled: styled && self.style.is_some(), sample: None };
        let have = self.done.get(&w);
        if have.is_none_or(|h| w.styled && h.0 != self.gen) {
            self.want.borrow_mut().insert(w);
        }
        have.and_then(|h| h.1.clone())
    }
    pub fn sample(&self, src: &str, px: u32, style: Option<Style>) -> Option<Img> {
        let w = Want { src: src.into(), px, styled: false, sample: style };
        let have = self.done.get(&w);
        if have.is_none() {
            self.want.borrow_mut().insert(w);
        }
        have.and_then(|h| h.1.clone())
    }
    pub fn restyle(&mut self, s: Option<Style>) {
        if s != self.style {
            self.style = s;
            self.gen += 1;
        }
    }
    /// still being read or prepared
    pub fn pending(&self) -> usize {
        self.busy.len() + self.src.values().filter(|s| matches!(s, Src::Loading)).count()
    }
    pub fn loaded(&self) -> usize {
        self.src.values().filter(|s| matches!(s, Src::Ready(_))).count()
    }
}

/// after every frame: what it asked for and wasn't there
pub fn flush(a: &mut App) {
    if a.icons.want.borrow().is_empty() {
        return;
    }
    let want: Vec<Want> = a.icons.want.borrow_mut().drain().collect();
    let now = a.now();
    for w in want {
        match a.icons.src.get(&w.src) {
            Some(Src::Loading) => {}
            Some(Src::Ready(p)) => {
                let p = p.clone();
                prepare(a, w, p);
            }
            Some(Src::None(t)) if now < *t => {}
            _ => load(a, w.src),
        }
    }
}
fn load(a: &mut App, src: String) {
    a.icons.src.insert(src.clone(), Src::Loading);
    if let Some(f) = src.strip_prefix(THUMB) {
        let f = f.to_string();
        // no picture of its own: the file's icon
        return a.job(move || images::thumb(&f, 96, 96, false).or_else(|| images::thumb(&f, 96, 96, true)), move |a, p| arrived(a, src, p));
    }
    let (s, dir) = (src.clone(), a.dir.join("icons"));
    a.job(
        move || {
            let file = source(&s);
            let there = file.to_lowercase().starts_with("shell:") || Path::new(&file).exists();
            let kept = there.then(|| kept(&dir, &file))?;
            Some((images::read_file(&kept.to_string_lossy(), 0, 0), file, kept))
        },
        move |a, r| {
            let Some((ready, file, kept)) = r else { return arrived(a, src, None) };
            if ready.is_some() {
                return arrived(a, src, ready);
            }
            a.ask("icon", json!({ "path": file, "size": 256 }), move |a, r| {
                let url = r.ok().and_then(|v| v.as_str().map(String::from));
                a.job(
                    move || match url.as_deref().and_then(images::from_url) {
                        Some(p) => {
                            let p = images::tidy(p);
                            let _ = std::fs::write(kept, images::png(&p));
                            Some(p)
                        }
                        None => images::thumb(&file, 48, 48, true),
                    },
                    move |a, p| arrived(a, src, p),
                );
            });
        },
    );
}
/// Where the icon of a program stays, ready, from one start to the next. The name changes with the program's date and size;
/// what has neither (Store apps) is read again every few days
fn kept(dir: &Path, file: &str) -> PathBuf {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let since = |t: std::io::Result<SystemTime>| t.ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    let mut h = DefaultHasher::new();
    file.to_lowercase().hash(&mut h);
    match std::fs::metadata(file) {
        Ok(m) => (m.len(), since(m.modified())).hash(&mut h),
        Err(_) => (since(Ok(SystemTime::now())) / (5 * 86400)).hash(&mut h),
    }
    dir.join(format!("{:016x}.png", h.finish()))
}
/// the folder of the icons; when many old ones have piled up it starts again
pub fn start(a: &mut App) {
    let dir = a.dir.join("icons");
    let _ = std::fs::create_dir_all(&dir);
    let old: Vec<_> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "png")).collect();
    if old.len() > 1000 {
        old.iter().for_each(|p| drop(std::fs::remove_file(p)));
    }
}
/// a shortcut's own icon, else what it leads to, else the shortcut
fn source(p: &str) -> String {
    if sys::ext(p) == "lnk" {
        if let Some((target, icon)) = sys::link(p) {
            for f in [icon, target] {
                if !f.is_empty() && Path::new(&f).exists() {
                    return f;
                }
            }
        }
    }
    p.to_string()
}
fn arrived(a: &mut App, src: String, p: Option<Pic>) {
    let s = match p {
        Some(p) if p.w > 0 => Src::Ready(Arc::new(p)),
        _ => Src::None(a.now() + 30000.0),
    };
    a.icons.src.insert(src, s);
    a.dirty();
}
fn prepare(a: &mut App, w: Want, p: Arc<Pic>) {
    let gen = a.icons.gen;
    if !a.icons.busy.insert((w.clone(), gen)) {
        return;
    }
    if a.icons.done.len() > 1500 {
        a.icons.done.clear();
    }
    let style = w.sample.clone().or_else(|| a.icons.style.clone().filter(|_| w.styled));
    let n = w.px;
    a.job(
        move || match style.and_then(|s| images::styled(&p, &s)) {
            Some(s) => images::resample(&s, n),
            None => images::resample(&p, n),
        },
        move |a, p| {
            a.icons.busy.remove(&(w.clone(), gen));
            if a.icons.done.get(&w).is_none_or(|h| h.0 <= gen) {
                a.icons.done.insert(w, (gen, Some(Rc::new(p))));
            }
            a.dirty();
        },
    );
}
/// the picture inside an answer of the helper
pub fn from_value(a: &mut App, v: &Value, then: impl FnOnce(&mut App, Option<Img>) + 'static) {
    let u = v.as_str().unwrap_or("").to_string();
    a.job(move || images::from_url(&u), move |a, p| then(a, p.map(Rc::new)));
}
