//! NimbusHook.dll is loaded into Explorer's desktop and taskbar threads with a message hook (as Open-Shell and StartAllBack
//! do). There it catches the "open Start" command, which Explorer gets for the Windows key even when the key was pressed
//! in a game or an app running as administrator, and hands it to Nimbus while Nimbus claims it. If Nimbus isn't running,
//! or gives Start back to Windows, the command goes through untouched.
use crate::{err, lock, log, shell, taskbar, win, Res};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use std::sync::Mutex;
use windows_sys::w;
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub static ENABLED: AtomicBool = AtomicBool::new(true);
static TARGET: AtomicIsize = AtomicIsize::new(0);
static CLAIMED: Mutex<bool> = Mutex::new(false);
struct State {
    module: isize,
    hook: isize,
    tray: isize,
    hooks: Vec<isize>,
    failed: bool,
}
static STATE: Mutex<State> = Mutex::new(State { module: 0, hook: 0, tray: 0, hooks: Vec::new(), failed: false });

pub fn init(target: isize) {
    if target == 0 {
        return;
    }
    TARGET.store(target, SeqCst);
    unsafe { ChangeWindowMessageFilterEx(target as _, shell::WM_NIMBUS_START, MSGFLT_ALLOW, std::ptr::null_mut()) }; // Explorer may run with less rights than Nimbus
    if let Err(e) = load() {
        log(format!("explorer hook: {e}"));
    }
    update();
}
fn load() -> Res<()> {
    let src = std::env::current_exe().map_err(err)?.with_file_name("NimbusHook.dll");
    if !src.exists() {
        return Err("NimbusHook.dll not found".into());
    }
    // Explorer keeps the DLL loaded until it restarts: it gets a copy, so the installer can still replace the original
    let bytes = std::fs::read(src).map_err(err)?;
    let hash = bytes.iter().fold(0xcbf29ce484222325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100000001b3)); // FNV-1a: one name per version
    let dir = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").map_err(err)?).join("Nimbus").join("hook");
    std::fs::create_dir_all(&dir).map_err(err)?;
    let dll = dir.join(format!("NimbusHook-{hash:016x}.dll"));
    // a copy that doesn't match (an interrupted write) is made again
    if std::fs::read(&dll).ok().as_deref() != Some(&bytes[..]) {
        std::fs::write(&dll, &bytes).map_err(err)?;
    }
    unsafe {
        let m = LoadLibraryW(win::wide(&dll.to_string_lossy()).as_ptr());
        let p = if m.is_null() { None } else { GetProcAddress(m, c"GetMsgProc".as_ptr() as _) };
        let Some(p) = p else { return Err(format!("could not load {} ({})", dll.display(), GetLastError())) };
        let mut s = lock(&STATE);
        s.module = m as isize;
        s.hook = p as *const () as isize;
    }
    Ok(())
}

/// Nimbus claims Start while its dock replaces the taskbar, unless it just asked for Windows' own Start
pub fn claim(on: bool) {
    let t = TARGET.load(SeqCst);
    let mut claimed = lock(&CLAIMED);
    if t == 0 || on == *claimed {
        return;
    }
    *claimed = on;
    unsafe {
        if on {
            SetPropW(t as _, w!("NimbusClaim"), 1 as _);
        } else {
            RemovePropW(t as _, w!("NimbusClaim"));
        }
    }
}

/// every 2 s: keep the claim up to date and hook Explorer again after it restarted
pub fn update() {
    let on = ENABLED.load(SeqCst);
    claim(on && taskbar::HIDDEN.load(SeqCst) && !shell::start_allowed());
    let mut s = lock(&STATE);
    let unhook = |s: &mut State| s.hooks.drain(..).for_each(|h| unsafe { UnhookWindowsHookEx(h as _); });
    // off (safe mode): no new hooks; the DLL already inside Explorer stays loaded but lets everything through
    if !on {
        if !s.hooks.is_empty() {
            unhook(&mut s);
            s.tray = 0;
            log("explorer hook: off");
        }
        return;
    }
    if s.hook == 0 || s.failed {
        return;
    }
    let t = taskbar::primary();
    if t.is_null() || t as isize == s.tray {
        return;
    }
    unhook(&mut s);
    let mut threads = Vec::new();
    for h in [t, unsafe { GetShellWindow() }] {
        if h.is_null() {
            continue;
        }
        unsafe {
            let tid = GetWindowThreadProcessId(h, std::ptr::null_mut());
            if tid == 0 || threads.contains(&tid) {
                continue;
            }
            let hook = SetWindowsHookExW(WH_GETMESSAGE, Some(std::mem::transmute::<isize, unsafe extern "system" fn(i32, usize, isize) -> isize>(s.hook)), s.module as _, tid);
            if hook.is_null() {
                log(format!("explorer hook: SetWindowsHookEx failed ({})", GetLastError()));
                s.failed = true;
                return;
            }
            s.hooks.push(hook as isize);
            threads.push(tid);
            PostMessageW(h, WM_NULL, 0, 0); // a message makes the thread load the DLL now
        }
    }
    s.tray = t as isize;
    log(format!("explorer hook: in Explorer ({} thread{})", threads.len(), if threads.len() == 1 { "" } else { "s" }));
}
