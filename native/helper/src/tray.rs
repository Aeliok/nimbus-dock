//! Tray (notification area): apps' icons arrive here first and are passed on to Explorer
use crate::{icons, lock, log, win};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicI32, Ordering::SeqCst};
use std::sync::Mutex;
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// the layout Shell_NotifyIcon sends: handles are 32-bit here, also on 64-bit Windows
#[repr(C)]
#[derive(Clone, Copy)]
struct TrayData {
    signature: i32,
    message: u32,
    cb: i32,
    hwnd: u32,
    uid: u32,
    flags: u32,
    callback: u32,
    icon: u32,
    tip: [u16; 128],
    state: u32,
    state_mask: u32,
    info: [u16; 256],
    version: u32,
    info_title: [u16; 64],
    info_flags: u32,
    guid: [u8; 16],
    balloon: u32,
}
struct Item {
    key: String,
    hwnd: u32,
    uid: u32,
    cb: u32,
    version: u32,
    pid: u32,
    tip: String,
    icon: Option<String>,
    hidden: bool,
}
static ITEMS: Mutex<Vec<Item>> = Mutex::new(Vec::new()); // in the order they arrived
pub static VERSION: AtomicI32 = AtomicI32::new(0);
fn changed() {
    VERSION.fetch_add(1, SeqCst);
}

pub unsafe fn from_copy_data(l: isize) {
    if l == 0 {
        return;
    }
    let c = &*(l as *const COPYDATASTRUCT);
    if c.dwData == 1 && !c.lpData.is_null() && c.cbData as usize >= size_of::<TrayData>() {
        handle(std::ptr::read_unaligned(c.lpData as *const TrayData));
    }
}
fn guid(g: &[u8; 16]) -> String {
    let h = |r: &[u8]| r.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let r = |a: usize, b: usize| h(&g[a..b].iter().rev().copied().collect::<Vec<_>>());
    format!("{}-{}-{}-{}-{}", r(0, 4), r(4, 6), r(6, 8), h(&g[8..10]), h(&g[10..]))
}
fn handle(d: TrayData) {
    const ADD: u32 = 0;
    const MODIFY: u32 = 1;
    const DELETE: u32 = 2;
    const SET_VERSION: u32 = 4;
    let key = if d.flags & 0x20 != 0 { guid(&d.guid) } else { format!("{}:{}", d.hwnd, d.uid) };
    let has_icon = d.flags & 0x2 != 0 && d.icon != 0;
    // drawn before taking the lock
    let icon = if has_icon && (d.message == ADD || d.message == MODIFY) { icons::from_handle(d.icon as isize as _) } else { None };
    let mut items = lock(&ITEMS);
    let at = items.iter().position(|i| i.key == key);
    match d.message {
        DELETE => {
            if let Some(i) = at {
                items.remove(i);
                changed();
            }
            return;
        }
        SET_VERSION => {
            if let Some(i) = at {
                items[i].version = d.version;
            }
            return;
        }
        ADD | MODIFY => {}
        _ => return,
    }
    let at = match at {
        Some(i) => i,
        // an icon added before Nimbus started that only gets updated now: it counts as new (if it brings its picture)
        None if d.message == MODIFY && !has_icon => return,
        None => {
            let pid = win::pid_of(win::hwnd(d.hwnd as i64));
            items.push(Item { key, hwnd: d.hwnd, uid: d.uid, cb: 0, version: 0, pid, tip: String::new(), icon: None, hidden: false });
            log(format!("tray: + {}", win::exe_path(pid).rsplit('\\').next().unwrap_or("")));
            items.len() - 1
        }
    };
    let it = &mut items[at];
    it.hwnd = d.hwnd;
    it.uid = d.uid;
    if d.flags & 0x1 != 0 {
        it.cb = d.callback;
    }
    if has_icon {
        it.icon = icon;
    }
    if d.flags & 0x4 != 0 {
        it.tip = win::text(&d.tip);
    }
    if d.flags & 0x8 != 0 && d.state_mask & 1 != 0 {
        it.hidden = d.state & 1 != 0;
    }
    changed();
}
/// icons of programs that are gone
pub fn cleanup() {
    let mut items = lock(&ITEMS);
    let n = items.len();
    items.retain(|i| unsafe { IsWindow(win::hwnd(i.hwnd as i64)) != 0 });
    if items.len() != n {
        changed();
    }
}
pub fn list() -> Value {
    let snap: Vec<_> = lock(&ITEMS).iter().filter(|i| !i.hidden).filter_map(|i| i.icon.clone().map(|ic| (i.key.clone(), i.tip.clone(), i.pid, ic))).collect();
    // sharp executable icon when available (the tray one is usually 16 px); not for system processes
    snap.into_iter().map(|(id, tip, pid, ic)| json!({ "id": id, "tip": tip, "icon": icons::for_process(pid).unwrap_or(ic) })).collect()
}
pub fn click(id: &str, button: &str) {
    let Some((hw, uid, cb, version, pid)) = lock(&ITEMS).iter().find(|i| i.key == id).map(|i| (i.hwnd, i.uid, i.cb, i.version, i.pid)) else { return };
    unsafe {
        AllowSetForegroundWindow(pid);
        win::force_foreground(hw as i64);
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        const SELECT: u32 = WM_USER; // NIN_SELECT
        let msgs: &[u32] = match button {
            "right" => &[WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU],
            "double" => &[WM_LBUTTONDBLCLK, WM_LBUTTONUP],
            _ => &[WM_LBUTTONDOWN, WM_LBUTTONUP, SELECT],
        };
        for &m in msgs {
            if version >= 4 {
                PostMessageW(win::hwnd(hw as i64), cb, (((p.x & 0xFFFF) | (p.y << 16)) as isize) as usize, ((m & 0xFFFF) | (uid << 16)) as i32 as isize);
            } else if m != WM_CONTEXTMENU && m != SELECT {
                PostMessageW(win::hwnd(hw as i64), cb, uid as usize, m as isize);
            }
        }
    }
}
