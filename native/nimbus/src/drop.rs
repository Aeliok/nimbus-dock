//! Files dragged onto the dock (onto a folder of the dock they are copied into it, elsewhere they join the dock) and out of it
use crate::app::App;
use crate::sys::{base, ext, log, wide};
use crate::work::{Msg, Post};
use crate::*;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use windows::core::*;
use windows::Win32::Foundation::{HWND, POINTL};
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::*;

#[derive(Default)]
pub struct Over {
    /// what the files are over: a folder of the dock, or "bar"
    pub over: Option<String>,
    t: u64,
}

// ---------------------------------------------------------------- what Windows says
#[implement(IDropTarget)]
struct Target {
    hwnd: isize,
    post: Post,
    ok: std::cell::Cell<bool>,
}
fn files(d: Ref<IDataObject>) -> Vec<String> {
    let Some(d) = d.as_ref() else { return vec![] };
    unsafe {
        let f = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        let Ok(mut m) = d.GetData(&f) else { return vec![] };
        let h = HDROP(m.u.hGlobal.0);
        let n = DragQueryFileW(h, u32::MAX, None);
        let mut v = Vec::new();
        for i in 0..n {
            let mut b = vec![0u16; DragQueryFileW(h, i, None) as usize + 1];
            let l = DragQueryFileW(h, i, Some(&mut b)) as usize;
            v.push(String::from_utf16_lossy(&b[..l]));
        }
        ReleaseStgMedium(&mut m);
        v
    }
}
impl Target_Impl {
    fn say(&self, k: &str, p: &POINTL, f: Vec<String>) {
        self.post.send(Msg::Event("drop".into(), json!({ "k": k, "hwnd": self.hwnd as i64, "x": p.x, "y": p.y, "files": f })));
    }
    fn effect(&self, e: *mut DROPEFFECT) {
        unsafe {
            if !e.is_null() {
                *e = if self.ok.get() { DROPEFFECT_COPY & *e } else { DROPEFFECT_NONE };
            }
        }
    }
}
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        self.ok.set(!files(d).is_empty());
        self.effect(e);
        self.DragOver(MODIFIERKEYS_FLAGS(0), p, e)
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        self.effect(e);
        if self.ok.get() {
            self.say("over", p, vec![]);
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        self.say("leave", &POINTL::default(), vec![]);
        Ok(())
    }
    fn Drop(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        self.effect(e);
        self.say("drop", p, files(d));
        Ok(())
    }
}
/// a window of the dock takes files from now on
pub fn register(a: &App, win: usize) {
    if a.bench {
        return;
    }
    let h = a.wins[win].inp;
    let t: IDropTarget = Target { hwnd: h.0 as isize, post: a.work.post.clone(), ok: Default::default() }.into();
    if let Err(e) = unsafe { RegisterDragDrop(HWND(h.0), &t) } {
        log(&format!("dropping files: {e}"));
    }
}

// ---------------------------------------------------------------- what the dock does with them
pub fn event(a: &mut App, d: &Value) {
    let win = match d["win"].as_u64() {
        Some(i) => i as usize,
        None => {
            let Some(i) = a.wins.iter().position(|w| w.inp.0 as i64 == d["hwnd"].as_i64().unwrap_or(0)) else { return };
            i
        }
    };
    let n = |k: &str| d[k].as_f64().unwrap_or(0.0) as f32;
    let w = &a.wins[win];
    let (x, y) = ((n("x") - w.at[0] as f32) / w.z, (n("y") - w.at[1] as f32) / w.z);
    let mut v = Vec::new();
    if let Some(t) = &w.tree {
        t.hit(x, y, 1, &mut v);
    }
    let on = v.iter().rev().find_map(|(e, _)| {
        let k = e.key.as_deref()?;
        k.strip_prefix("stack:").or(k.strip_prefix("pstack:")).map(String::from)
    });
    // an app: what is let go there opens with it, and staying on it brings its window forward
    let app = v.iter().rev().find_map(|(e, _)| e.key.as_ref().filter(|k| k.starts_with("app:") || k.starts_with("papp:")).cloned());
    drop(v);
    let item = |a: &App, k: &str| bar::item(a, win, k.split_once(':').map_or("", |x| x.1));
    match d["k"].as_str().unwrap_or("") {
        "over" => {
            let to = on.or(app).unwrap_or_else(|| "bar".into());
            if a.drop.over.as_ref() != Some(&to) {
                rest(a);
                if let Some(h) = item(a, &to).and_then(|x| x.wins.iter().min_by_key(|w| w.z).map(|w| w.hwnd)) {
                    a.drop.t = a.after(650.0, move |a| {
                        a.drop.t = 0;
                        a.tell("winact", json!({ "hwnd": h, "toggle": false }));
                    });
                }
                a.drop.over = Some(to);
            }
        }
        "drop" => {
            rest(a);
            a.drop.over = None;
            let f: Vec<String> = d["files"].as_array().map(|v| v.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
            match on {
                Some(dir) => a.job(move || f.iter().for_each(|s| copy_into(s, &dir)), |_, _| {}),
                None if app.is_some() && !f.is_empty() && f.iter().all(|p| !matches!(ext(p).as_str(), "exe" | "lnk") && !Path::new(p).is_dir()) => {
                    if let Some(x) = app.and_then(|k| item(a, &k)) {
                        a.open_with(&x.path, f);
                    }
                }
                None => {
                    let (dirs, rest): (Vec<String>, Vec<String>) = f.into_iter().partition(|p| Path::new(p).is_dir());
                    add_stacks(a, &dirs);
                    bar::add_apps(a, &rest);
                }
            }
        }
        _ => {
            rest(a);
            a.drop.over = None
        }
    }
    a.dirty();
}
fn rest(a: &mut App) {
    let mut t = std::mem::take(&mut a.drop.t);
    a.work.cancel(&mut t);
}
/// folders join the dock
pub fn add_stacks(a: &mut App, dirs: &[String]) {
    let mut all = a.cfg.stacks.clone();
    for d in dirs {
        if !all.iter().any(|x| x.eq_ignore_ascii_case(d)) {
            all.push(d.clone());
        }
    }
    if all != a.cfg.stacks {
        dock::save(a, json!({ "stacks": all }));
    }
}
fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    if !from.is_dir() {
        return std::fs::copy(from, to).map(|_| ());
    }
    // listed before anything is made: a folder copied into itself would never end
    let all: Vec<PathBuf> = std::fs::read_dir(from)?.flatten().map(|f| f.path()).collect();
    std::fs::create_dir(to)?;
    for f in all {
        copy_all(&f, &to.join(f.file_name().unwrap_or_default()))?;
    }
    Ok(())
}
/// a name already taken gets " (2)", like in Explorer
fn copy_into(src: &str, dir: &str) {
    let (from, dir) = (Path::new(src), Path::new(dir));
    let same = |a: &Path, b: &Path| a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy());
    let low = |p: &Path| p.to_string_lossy().to_lowercase();
    if from.parent().is_some_and(|p| same(p, dir)) || format!("{}\\", low(dir)).starts_with(&format!("{}\\", low(from))) {
        return; // already there, or a folder into itself
    }
    let name = base(src);
    let e = if from.is_dir() { String::new() } else { ext(src) };
    let (stem, tail) = if e.is_empty() || name.len() <= e.len() + 1 { (name, "") } else { name.split_at(name.len() - e.len() - 1) };
    let mut to = dir.join(name);
    let mut n = 2;
    while to.exists() {
        to = dir.join(format!("{stem} ({n}){tail}"));
        n += 1;
    }
    if let Err(e) = copy_all(from, &to) {
        log(&format!("stack: couldn't copy a file: {e}"));
    }
}

/// takes a file out of Nimbus, under the mouse; returns once it has been let go
pub fn carry(p: &str) {
    let w = wide(p);
    let go = || unsafe {
        let i: IShellItem = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None)?;
        let d: IDataObject = i.BindToHandler(None, &BHID_DataObject)?;
        SHDoDragDrop(None, &d, None, DROPEFFECT_COPY | DROPEFFECT_LINK)
    };
    if let Err(e) = go() {
        log(&format!("drag: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copies_with_a_free_name() {
        let d = std::env::temp_dir().join(format!("nimbus-drop-{}", std::process::id()));
        let (from, to) = (d.join("from"), d.join("to"));
        std::fs::create_dir_all(from.join("sub")).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(from.join("a.b.txt"), "x").unwrap();
        std::fs::write(from.join("sub").join("c"), "y").unwrap();
        let s = |p: &Path| p.to_string_lossy().into_owned();
        for _ in 0..2 {
            copy_into(&s(&from.join("a.b.txt")), &s(&to));
            copy_into(&s(&from.join("sub")), &s(&to));
        }
        copy_into(&s(&to.join("a.b.txt")), &s(&to)); // already there
        copy_into(&s(&d), &s(&to)); // into itself
        let mut v: Vec<String> = std::fs::read_dir(&to).unwrap().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        assert_eq!(v, ["a.b (2).txt", "a.b.txt", "sub", "sub (2)"]);
        assert!(to.join("sub (2)").join("c").exists());
        std::fs::remove_dir_all(d).unwrap();
    }
}
