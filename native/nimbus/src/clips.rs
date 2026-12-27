//! What was copied, to be pasted again, and the emoji
use crate::app::App;
use crate::gfx::{Img, Pic};
use crate::kit::*;
use crate::sys::{ago, now_ms};
use crate::theme::Controls;
use crate::ui::*;
use crate::*;
use serde_json::json;
use std::rc::Rc;
use std::sync::Arc;
use windows::core::w;
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;

const TEXT: u32 = 13; // CF_UNICODETEXT
const DIB: u32 = 8; // CF_DIB
const MAX: usize = 40;
#[derive(Clone)]
pub enum What {
    Text(Arc<str>),
    /// small one to show, whole one as PNG, and its name
    Image(Img, Option<Arc<Vec<u8>>>, String),
}
#[derive(Clone)]
pub struct Clip {
    id: u64,
    what: What,
    time: f64,
    hash: u64,
}
#[derive(Default)]
pub struct Clips {
    pub all: Vec<Clip>,
    seq: u64,
    pub emoji: bool,
    /// for the checks: the clipboard they use instead of the real one
    fake: Option<String>,
}
impl Clips {
    pub fn summary(&self) -> Vec<String> {
        self.all.iter().map(|c| match &c.what {
            What::Text(t) => t.chars().take(80).collect(),
            What::Image(_, _, n) => n.clone(),
        }).collect()
    }
}

// ---------------------------------------------------------------- Windows' clipboard
struct Open;
impl Open {
    fn new(h: HWND) -> Option<Open> {
        // another program may hold it for an instant
        for _ in 0..6 {
            if unsafe { OpenClipboard(Some(h)) }.is_ok() {
                return Some(Open);
            }
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
        None
    }
    fn get(&self, f: u32) -> Option<Vec<u8>> {
        unsafe {
            let h = HGLOBAL(GetClipboardData(f).ok()?.0);
            let p = GlobalLock(h);
            if p.is_null() {
                return None;
            }
            let v = std::slice::from_raw_parts(p as *const u8, GlobalSize(h)).to_vec();
            let _ = GlobalUnlock(h);
            Some(v)
        }
    }
    fn put(&self, f: u32, b: &[u8]) -> bool {
        unsafe {
            let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, b.len().max(1)) else { return false };
            let p = GlobalLock(h);
            if p.is_null() {
                return false;
            }
            std::ptr::copy_nonoverlapping(b.as_ptr(), p as *mut u8, b.len());
            let _ = GlobalUnlock(h);
            SetClipboardData(f, Some(HANDLE(h.0))).is_ok()
        }
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}
fn has(f: u32) -> bool {
    unsafe { IsClipboardFormatAvailable(f) }.is_ok()
}
fn png() -> u32 {
    unsafe { RegisterClipboardFormatW(w!("PNG")) }
}
fn utf16(b: &[u8]) -> String {
    let u: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    String::from_utf16_lossy(&u)
}
fn owner(a: &App) -> HWND {
    a.wins[a.main_win()].vis
}
pub fn get_text(a: &App) -> Option<String> {
    if a.bench {
        return a.clips.fake.clone();
    }
    has(TEXT).then(|| Open::new(owner(a))?.get(TEXT).map(|b| utf16(&b)))?
}
pub fn put_text(a: &mut App, s: &str) {
    if a.bench {
        a.clips.fake = Some(s.into());
        return changed(a);
    }
    let Some(o) = Open::new(owner(a)) else { return };
    let b: Vec<u8> = s.encode_utf16().chain(Some(0)).flat_map(u16::to_le_bytes).collect();
    unsafe {
        let _ = EmptyClipboard();
    }
    o.put(TEXT, &b);
}
/// a bitmap in memory becomes a file WIC can read
fn bmp(dib: &[u8]) -> Option<Vec<u8>> {
    let n = |i: usize| Some(u32::from_le_bytes(dib.get(i..i + 4)?.try_into().ok()?));
    let (head, bits, comp, used) = (n(0)?, n(12)? >> 16, n(16)?, n(32)?);
    let colours = if used > 0 { used } else if bits <= 8 { 1 << bits } else { 0 };
    let masks = if head == 40 && comp == 3 { 12 } else { 0 };
    let off = 14 + head + masks + colours * 4;
    let mut v = Vec::with_capacity(dib.len() + 14);
    v.extend(b"BM");
    v.extend((dib.len() as u32 + 14).to_le_bytes());
    v.extend([0; 4]);
    v.extend(off.to_le_bytes());
    v.extend(dib);
    Some(v)
}
fn dib(p: &Pic) -> Vec<u8> {
    let mut v = Vec::with_capacity(p.px.len() + 40);
    for x in [40u32, p.w, p.h, 1 | 32 << 16, 0, p.px.len() as u32, 0, 0, 0, 0] {
        v.extend(x.to_le_bytes());
    }
    for r in p.px.chunks_exact(p.w as usize * 4).rev() {
        v.extend(r);
    }
    v
}
/// something was copied (the helper keeps quiet about what passwords managers mark as private)
pub fn changed(a: &mut App) {
    if a.bench {
        if let Some(t) = a.clips.fake.clone() {
            add_text(a, t);
        }
        return;
    }
    let Some(o) = Open::new(owner(a)) else { return };
    let p = png();
    let pic = if has(p) { o.get(p) } else if has(DIB) && !has(TEXT) || has(2) && !has(TEXT) { o.get(DIB).and_then(|d| bmp(&d)) } else { None };
    if let Some(b) = pic {
        drop(o);
        a.job(
            move || {
                let hash = ui::hash(&b);
                let full = images::read(&b, 0, 0)?;
                let small = images::read(&b, 360, 0)?;
                let name = format!("Image {}×{}", full.w, full.h);
                let keep = (full.w as u64 * (full.h as u64) < 4_000_000).then(|| Arc::new(images::png(&full)));
                Some((hash, small, keep, name))
            },
            |a, r| {
                if let Some((hash, small, keep, name)) = r {
                    add(a, What::Image(Rc::new(small), keep, name), hash);
                }
            },
        );
        return;
    }
    let t = o.get(TEXT).map(|b| utf16(&b));
    drop(o);
    if let Some(t) = t {
        add_text(a, t);
    }
}
fn add_text(a: &mut App, t: String) {
    if !t.trim().is_empty() {
        let h = ui::hash(t.as_str());
        add(a, What::Text(t.into()), h);
    }
}
fn add(a: &mut App, what: What, hash: u64) {
    let c = &mut a.clips;
    c.all.retain(|x| x.hash != hash);
    c.seq += 1;
    c.all.insert(0, Clip { id: c.seq, what, time: now_ms(), hash });
    c.all.truncate(MAX);
    a.dirty();
}
/// back to the clipboard and, if asked, pasted into the program used before
fn put(a: &mut App, w: &What) {
    match w {
        What::Text(t) => put_text(a, t),
        What::Image(small, full, _) => {
            if a.bench {
                return a.did("clipboard image");
            }
            let p = full.as_ref().and_then(|b| images::read(b, 0, 0)).map_or_else(|| small.clone(), Rc::new);
            let Some(o) = Open::new(owner(a)) else { return };
            unsafe {
                let _ = EmptyClipboard();
            }
            o.put(DIB, &dib(&p));
            o.put(png(), &images::png(&p));
        }
    }
}
fn paste(a: &mut App, w: &What) {
    put(a, w);
    panel::close(a, "paste");
    a.after(180.0, |a| {
        a.tell("refocus", json!({}));
        a.after(80.0, |a| a.tell("keys", json!({ "vks": [0x11, 0x56] })));
    });
}

// ---------------------------------------------------------------- how it looks
fn clips(a: &App) -> El {
    let t = &a.ptheme;
    let btn = |i: &str, on: bool| ibtn(t, i, 16.0).color(if on { t.accent } else { t.dim }).when(!on, |e| e.on_hover());
    let shape = |v: Vec<El>, key: String| {
        row(v).gap(8.0).pads(8.0, 8.0, 8.0, 13.0).min_h(48.0).radius(t.radius(13.0)).bg(t.card).hbg(t.card_hi).lit(glow(t)).key(key).when(t.ctl == Controls::Outline, |e| e.ring(0.0, t.rim))
    };
    let words = |s: &str| text(s.chars().take(300).collect::<String>().replace(['\r', '\n', '\t'], " ")).size(12.0).grow(1.0);
    let mut v = Vec::new();
    for (i, p) in a.cfg.clip_pins.iter().enumerate() {
        let (w, q) = (What::Text(p.as_str().into()), p.clone());
        let pin = btn("pin", true).key(format!("unpin:{i}")).click(move |a, _| {
            let l: Vec<String> = a.cfg.clip_pins.iter().filter(|x| **x != q).cloned().collect();
            dock::save(a, json!({ "clipPins": l }))
        });
        v.push(shape(vec![words(p), sub(t, "Pinned"), pin], format!("pinned:{i}")).click(move |a, _| paste(a, &w)));
    }
    for c in &a.clips.all {
        let (id, w) = (c.id, c.what.clone());
        let mut k = Vec::new();
        match &c.what {
            What::Text(s) if a.cfg.clip_pins.iter().any(|p| **p == **s) => continue,
            What::Text(s) => {
                let s2 = s.to_string();
                k.push(words(s));
                k.push(sub(t, ago(c.time)));
                k.push(btn("pin", false).key(format!("pin:{id}")).click(move |a, _| {
                    let mut l = vec![s2.clone()];
                    l.extend(a.cfg.clip_pins.iter().take(19).cloned());
                    dock::save(a, json!({ "clipPins": l }))
                }));
            }
            What::Image(p, _, name) => {
                let f = (54.0 / p.h as f32).min(200.0 / p.w as f32).min(1.0);
                k.push(pic(p, p.w as f32 * f, p.h as f32 * f).radius(t.radius(6.0)));
                k.push(sub(t, name).grow(1.0));
                k.push(sub(t, ago(c.time)));
            }
        }
        k.push(btn("x", false).key(format!("cdel:{id}")).click(move |a, _| a.clips.all.retain(|c| c.id != id)));
        v.push(shape(k, format!("clip:{id}")).click(move |a, _| paste(a, &w)));
    }
    if v.is_empty() {
        return empty(t, Some("clip"), "Copy something (Ctrl+C) and find it here. Click to paste it.").h(230.0);
    }
    stack(vec![grid(2, v).gap(8.0)]).h(230.0).scroll_y("clist")
}
fn emojis(a: &App) -> El {
    let t = &a.ptheme;
    let q = start::norm(panel::text(a, "esearch").trim());
    let one = |e: &str, k: &str| {
        let s = e.to_string();
        row(vec![text(e).size(20.0).face(1).mid()]).center().h(34.0).radius(t.radius(8.0)).hbg(t.card_hi).pop(1.12).key(format!("emo:{k}{e}")).click(move |a, _| {
            let mut l = vec![s.clone()];
            l.extend(a.cfg.emoji_recent.iter().filter(|x| **x != s).take(15).cloned());
            dock::save(a, json!({ "emojiRecent": l }));
            paste(a, &What::Text(s.as_str().into()))
        })
    };
    let title = |s: &str| text(s).size(11.5).bold().color(t.dim).mar(6.0, 8.0, 2.0, 8.0);
    let mut v = Vec::new();
    if q.is_empty() {
        let recent = &a.cfg.emoji_recent;
        if !recent.is_empty() {
            v.push(title("Recent"));
            v.push(grid(22, recent.iter().map(|e| one(e, "r")).collect()).gap(2.0));
        }
        for (c, l) in EMOJI {
            v.push(title(c));
            v.push(grid(22, l.split(' ').map(|e| one(e, "")).collect()).gap(2.0));
        }
    } else {
        let all: Vec<El> = EMOJI.iter().flat_map(|x| x.1.split(' ')).filter(|e| WORDS.iter().any(|w| w.0 == *e && w.1.contains(&q))).map(|e| one(e, "")).collect();
        if all.is_empty() {
            return empty(t, None, "No emoji for this word").h(230.0);
        }
        v.push(grid(22, all).gap(2.0));
    }
    stack(vec![col(v).pads(0.0, 6.0, 0.0, 0.0)]).h(230.0).scroll_y("clist")
}
pub fn view(a: &App, _i: usize, _ui: &Ui) -> El {
    let t = &a.ptheme;
    let e = a.clips.emoji;
    let mut head = vec![seg(t, &[("clips", "Copied"), ("emoji", "Emoji")], if e { "emoji" } else { "clips" }, true, |a, v| {
        a.clips.emoji = v == "emoji";
        a.wins.iter().for_each(|w| w.ui.scroll_set("clist", 0.0, true));
        let f = a.clips.emoji.then_some("esearch");
        panel::focus(a, f);
    })
    .key("csub"), space()];
    head.push(if e {
        txt(t, a.panel.focus == Some("esearch"), row(vec![ico("search", 15.0).color(t.dim), field(a, "esearch", "Search emoji", 12.0)]).gap(8.0)).pad(5.0, 11.0).w(210.0)
    } else {
        chip(t, "Clear all", Tone::Plain).key("cclear").click(|a, _| a.clips.all.clear())
    });
    col(vec![row(head).min_h(30.0), if e { emojis(a) } else { clips(a) }]).gap(8.0)
}

const EMOJI: [(&str, &str); 8] = [
    ("Smileys", "😀 😃 😄 😁 😆 😅 🤣 😂 🙂 😉 😊 😇 🥰 😍 🤩 😘 😋 😛 😜 🤪 😝 🤑 🤗 🤭 🤫 🤔 🤐 🤨 😐 😑 😶 😏 😒 🙄 😬 😌 😔 😪 😴 😷 🤒 🤕 🤢 🤮 🥵 🥶 🥴 😵 🤯 🤠 🥳 😎 🤓 🧐 😕 😟 🙁 😮 😯 😲 😳 🥺 😦 😧 😨 😰 😥 😢 😭 😱 😖 😣 😞 😓 😩 😫 🥱 😤 😡 😠 🤬 😈 👿 💀 ☠️ 💩 🤡 👻 👽 🤖"),
    ("Gestures", "👋 🤚 🖐️ ✋ 🖖 👌 🤌 🤏 ✌️ 🤞 🤟 🤘 🤙 👈 👉 👆 👇 ☝️ 👍 👎 ✊ 👊 🤛 🤜 👏 🙌 👐 🤲 🤝 🙏 ✍️ 💅 💪 🦾 👀 👁️ 🧠 🫶"),
    ("Hearts", "❤️ 🧡 💛 💚 💙 💜 🖤 🤍 🤎 💔 ❣️ 💕 💞 💓 💗 💖 💘 💝 💟 ♥️ 🔥 ✨ ⭐ 🌟 💫 💥 💯 💢 💤"),
    ("Animals", "🐶 🐱 🐭 🐹 🐰 🦊 🐻 🐼 🐨 🐯 🦁 🐮 🐷 🐸 🐵 🐔 🐧 🐦 🐤 🦆 🦅 🦉 🦇 🐺 🐗 🐴 🦄 🐝 🦋 🐌 🐞 🐢 🐍 🐙 🦑 🦀 🐠 🐬 🐳 🦈 🐊 🐘 🦒 🐈 🐕"),
    ("Food", "🍏 🍎 🍐 🍊 🍋 🍌 🍉 🍇 🍓 🍒 🍑 🥭 🍍 🥥 🥝 🍅 🥑 🍆 🥔 🥕 🌽 🌶️ 🥦 🍄 🥐 🍞 🧀 🥚 🍳 🥓 🍔 🍟 🍕 🌭 🥪 🌮 🌯 🍝 🍜 🍣 🍱 🍩 🍪 🎂 🍰 🍫 🍿 ☕ 🍵 🥤 🍺 🍷 🍸"),
    ("Activities", "⚽ 🏀 🏈 ⚾ 🎾 🏐 🎱 🏓 🥊 🎮 🕹️ 🎲 🧩 🎯 🎳 🎨 🎬 🎤 🎧 🎼 🎹 🥁 🎸 🎻 🏆 🥇 🎉 🎊 🎁 🎈"),
    ("Objects", "⌚ 📱 💻 ⌨️ 🖥️ 🖱️ 🖨️ 💾 💿 📷 📸 📹 🎥 📺 📻 🎙️ ⏰ ⏳ 💡 🔦 🔋 🔌 💸 💵 💳 💎 🔧 🔨 ⚙️ 🔒 🔑 📦 📌 📎 ✂️ 📝 📚 📖 🔍 🚀 ✈️ 🚗 🏠"),
    ("Symbols", "✅ ❌ ❓ ❗ ⚠️ 🚫 ⛔ ➕ ➖ ✖️ ➗ ♾️ 💲 ™️ ©️ ®️ 🔴 🟠 🟡 🟢 🔵 🟣 ⚫ ⚪ 🔺 🔻 ▶️ ⏸️ ⏹️ ⏺️ ⏭️ ⏮️ 🔁 🔀 🔊 🔇 🔔 🔕 💬 💭 🗯️ ♻️ ☑️ 🆗 🆕 🆒"),
];
const WORDS: [(&str, &str); 34] = [
    ("😂", "laugh tears joy"), ("🤣", "laugh rofl"), ("😭", "cry sob"), ("😍", "love heart eyes"), ("❤️", "heart love"), ("🔥", "fire lit"), ("👍", "ok thumbs up yes"), ("👎", "no thumbs down"),
    ("🙏", "thanks please pray"), ("😎", "cool sunglasses"), ("💀", "skull dead"), ("🤔", "think"), ("🥳", "party"), ("🎉", "party celebrate"), ("✅", "done check ok"), ("❌", "no cross error"),
    ("⚠️", "warning"), ("👀", "eyes look"), ("💯", "hundred"), ("🚀", "rocket"), ("😴", "sleep"), ("😡", "angry"), ("🥺", "please pleading"), ("🤡", "clown"), ("👋", "hi wave hello bye"),
    ("💪", "strong muscle"), ("✨", "sparkles"), ("🎮", "game controller"), ("🍕", "pizza"), ("☕", "coffee"), ("🍺", "beer"), ("🎧", "headphones music"), ("🐶", "dog"), ("🐱", "cat"),
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_picture_there_and_back() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        }
        let px: Vec<u8> = (0..24u8).map(|i| if i % 4 == 3 { 255 } else { i * 9 }).collect();
        let p = Pic { w: 3, h: 2, px };
        let q = images::read(&bmp(&dib(&p)).unwrap(), 0, 0).unwrap();
        assert_eq!((q.w, q.h, q.px), (3, 2, p.px));
    }
}
