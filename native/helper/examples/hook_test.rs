//! Checks NimbusHook.dll without touching Explorer: this process plays Explorer's part, with windows of the same classes.
//! Run with the dock closed: cargo run --release --example hook_test
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use windows_sys::core::PCWSTR;
use windows_sys::w;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

static NIMBUS: AtomicU32 = AtomicU32::new(0); // Start handed to Nimbus
static WINDOWS: AtomicU32 = AtomicU32::new(0); // Start left to Windows
static OTHER: AtomicU32 = AtomicU32::new(0); // any other system command

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        m if m == WM_APP + 1 => NIMBUS.fetch_add(1, SeqCst),
        WM_SYSCOMMAND if w & 0xFFF0 == SC_TASKLIST as usize => WINDOWS.fetch_add(1, SeqCst),
        WM_SYSCOMMAND => OTHER.fetch_add(1, SeqCst),
        _ => return DefWindowProcW(h, m, w, l),
    };
    0
}
unsafe fn make(class: PCWSTR) -> HWND {
    let mut c: WNDCLASSW = std::mem::zeroed();
    c.lpfnWndProc = Some(proc);
    c.hInstance = GetModuleHandleW(null());
    c.lpszClassName = class;
    RegisterClassW(&c);
    CreateWindowExW(WS_EX_TOOLWINDOW, class, w!(""), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), c.hInstance, null())
}
unsafe fn pump() {
    let mut m: MSG = std::mem::zeroed();
    while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
        DispatchMessageW(&m);
    }
}
fn check(what: &str, got: (u32, u32, u32), want: (u32, u32, u32)) {
    println!("{} {what}: nimbus {}, windows {}, other {}", if got == want { "ok  " } else { "FAIL" }, got.0, got.1, got.2);
    if got != want {
        std::process::exit(1);
    }
}

fn main() {
    unsafe {
        let dll = std::env::current_exe().unwrap().parent().unwrap().with_file_name("NimbusHook.dll");
        let path: Vec<u16> = dll.to_string_lossy().encode_utf16().chain(Some(0)).collect();
        let (tray, desk, target) = (make(w!("Shell_TrayWnd")), make(w!("Progman")), make(w!("NimbusHookTarget")));
        let lib = LoadLibraryW(path.as_ptr());
        let f = GetProcAddress(lib, c"GetMsgProc".as_ptr() as _).expect("GetMsgProc");
        let hook = SetWindowsHookExW(WH_GETMESSAGE, Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(i32, usize, isize) -> isize>(f)), null_mut(), GetCurrentThreadId());
        assert!(!hook.is_null());
        PostMessageW(tray, WM_NULL, 0, 0);
        pump();
        let marked = |h| !GetPropW(h, w!("NimbusHooked")).is_null();
        println!("subclassed: tray {}, desktop {}", marked(tray), marked(desk));
        assert!(marked(tray) && marked(desk));
        let round = |what: &str, want| {
            for c in [&NIMBUS, &WINDOWS, &OTHER] {
                c.store(0, SeqCst);
            }
            for h in [tray, desk] {
                PostMessageW(h, WM_SYSCOMMAND, SC_TASKLIST as usize, 0);
                PostMessageW(h, WM_SYSCOMMAND, SC_MINIMIZE as usize, 0);
                pump();
                SendMessageW(h, WM_SYSCOMMAND, SC_TASKLIST as usize, 0);
                pump();
            }
            check(what, (NIMBUS.load(SeqCst), WINDOWS.load(SeqCst), OTHER.load(SeqCst)), want);
        };
        round("not claimed", (0, 4, 2));
        SetPropW(target, w!("NimbusClaim"), 1 as _);
        round("claimed", (4, 0, 2));
        // Nimbus is gone: the hook is removed and the DLL released, the windows must keep working
        UnhookWindowsHookEx(hook);
        FreeLibrary(lib);
        round("claimed, hook removed", (4, 0, 2)); // the windows themselves still hand it over
        DestroyWindow(target);
        round("Nimbus closed", (0, 4, 2));
        println!("PASS");
    }
}
