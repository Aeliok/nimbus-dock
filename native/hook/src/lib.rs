//! NimbusHook.dll: loaded into Explorer by Nimbus's helper through a standard message hook (the way Open-Shell does it).
//! Explorer opens Start when its desktop or taskbar thread gets WM_SYSCOMMAND / SC_TASKLIST (Windows key, Ctrl+Esc).
//! While Nimbus claims Start, that command is handed to Nimbus instead, so the Windows key opens Nimbus even when it was
//! pressed in a game or an app running as administrator, which Nimbus's own keyboard hook can't see.
//! Without Nimbus (or when it asks for Windows' own Start) nothing changes: Start opens as usual.
//! No standard library and no allocation: it lives inside Explorer, so it stays as small and simple as possible.
#![no_std]
#![allow(non_snake_case, clippy::missing_safety_doc)]

use core::ffi::c_void;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use windows_sys::core::PCWSTR;
use windows_sys::w;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::{DisableThreadLibraryCalls, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN};
use windows_sys::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows_sys::Win32::Graphics::Gdi::SetWindowRgn;
use windows_sys::Win32::UI::Shell::{SHAppBarMessage, ABM_SETSTATE, APPBARDATA};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

const WM_NIMBUS_START: u32 = WM_APP + 1;
type WndProc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

static ORIG_TRAY: AtomicIsize = AtomicIsize::new(0);
static ORIG_DESK: AtomicIsize = AtomicIsize::new(0);
static DONE_TRAY: AtomicBool = AtomicBool::new(false);
static DONE_DESK: AtomicBool = AtomicBool::new(false);
static PINNED: AtomicBool = AtomicBool::new(false);

/// Nimbus's helper owns this window and sets "NimbusClaim" on it while its dock replaces the taskbar
unsafe fn claim() -> bool {
    let nimbus = FindWindowW(w!("NimbusHookTarget"), null());
    if nimbus.is_null() || GetPropW(nimbus, w!("NimbusClaim")).is_null() {
        return false;
    }
    PostMessageW(nimbus, WM_NIMBUS_START, 0, 0);
    true
}

fn is_start(m: u32, w: WPARAM) -> bool {
    m == WM_SYSCOMMAND && (w & 0xFFF0) == SC_TASKLIST as usize
}

unsafe fn forward(orig: &AtomicIsize, h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if is_start(m, w) && claim() {
        return 0;
    }
    match orig.load(SeqCst) {
        0 => DefWindowProcW(h, m, w, l),
        p => CallWindowProcW(Some(core::mem::transmute::<isize, WndProc>(p)), h, m, w, l),
    }
}
unsafe extern "system" fn tray_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    forward(&ORIG_TRAY, h, m, w, l)
}
unsafe extern "system" fn desk_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    forward(&ORIG_DESK, h, m, w, l)
}

/// the window of this class that this Explorer thread owns
unsafe fn owned(cls: PCWSTR) -> HWND {
    let (me, tid) = (GetCurrentProcessId(), GetCurrentThreadId());
    let mut h: HWND = null_mut();
    loop {
        h = FindWindowExW(null_mut(), h, cls, null());
        if h.is_null() {
            return h;
        }
        let mut pid = 0;
        if GetWindowThreadProcessId(h, &mut pid) == tid && pid == me {
            return h;
        }
    }
}

/// Nimbus hid the taskbar and is gone, helper and all, without putting it back (ended by force, or by an antivirus): after
/// 20 seconds it is shown again, with the setting it had
unsafe extern "system" fn look_after(h: HWND, _: u32, _: usize, _: u32) {
    static ALONE: AtomicIsize = AtomicIsize::new(0);
    let hid = GetPropW(h, w!("NimbusHid")) as usize;
    if hid == 0 || !FindWindowW(w!("NimbusHookTarget"), null()).is_null() {
        ALONE.store(0, SeqCst);
        return;
    }
    if ALONE.fetch_add(1, SeqCst) < 3 {
        return;
    }
    ALONE.store(0, SeqCst);
    RemovePropW(h, w!("NimbusHid"));
    let mut d: APPBARDATA = core::mem::zeroed();
    d.cbSize = core::mem::size_of::<APPBARDATA>() as u32;
    d.hWnd = h;
    d.lParam = (hid - 1) as isize;
    SHAppBarMessage(ABM_SETSTATE, &mut d);
    show(h);
    let mut s: HWND = null_mut();
    loop {
        s = FindWindowExW(null_mut(), s, w!("Shell_SecondaryTrayWnd"), null());
        if s.is_null() {
            return;
        }
        show(s);
    }
}
unsafe fn show(h: HWND) {
    SetWindowRgn(h, null_mut(), 1);
    ShowWindow(h, SW_SHOW);
}
/// stays loaded as long as Explorer runs: a window or a timer must never call into an unloaded procedure
unsafe fn pin() {
    if !PINNED.swap(true, SeqCst) {
        let mut me = null_mut();
        GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_PIN | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, pin as *const () as PCWSTR, &mut me);
    }
}
/// one timer per taskbar, whatever versions of Nimbus have been here since Explorer started
unsafe fn watch() {
    let h = owned(w!("Shell_TrayWnd"));
    if !h.is_null() && GetPropW(h, w!("NimbusWatch")).is_null() {
        pin();
        if SetTimer(h, 0x4E49_4D42, 5000, Some(look_after)) != 0 {
            SetPropW(h, w!("NimbusWatch"), 1 as *mut c_void);
        }
    }
}

/// sent commands go through the window procedure: subclass once per window (a newer Nimbus finds the mark and skips it)
unsafe fn subclass(cls: PCWSTR, new: WndProc, orig: &AtomicIsize) -> bool {
    let h = owned(cls);
    if h.is_null() {
        return false;
    }
    if !GetPropW(h, w!("NimbusHooked")).is_null() {
        return true;
    }
    pin();
    SetPropW(h, w!("NimbusHooked"), 1 as *mut c_void);
    // known before it's replaced: a message can't arrive in between without its original procedure
    orig.store(GetWindowLongPtrW(h, GWLP_WNDPROC), SeqCst);
    SetWindowLongPtrW(h, GWLP_WNDPROC, new as *const () as isize);
    true
}

#[no_mangle]
pub unsafe extern "system" fn GetMsgProc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        if !DONE_TRAY.load(SeqCst) && subclass(w!("Shell_TrayWnd"), tray_proc, &ORIG_TRAY) {
            DONE_TRAY.store(true, SeqCst);
            watch();
        }
        if !DONE_DESK.load(SeqCst) && subclass(w!("Progman"), desk_proc, &ORIG_DESK) {
            DONE_DESK.store(true, SeqCst);
        }
        // posted commands (the Windows key) are dropped before they're dispatched
        let msg = l as *mut MSG;
        if w == PM_REMOVE as usize && !msg.is_null() && is_start((*msg).message, (*msg).wParam) && claim() {
            (*msg).message = WM_NULL;
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}

#[no_mangle]
pub unsafe extern "system" fn DllMain(inst: *mut c_void, reason: u32, _: *mut c_void) -> i32 {
    if reason == 1 {
        DisableThreadLibraryCalls(inst);
    }
    1
}
