//! The rest of the system: watchdog, statistics, theme, wallpaper, notifications, banners, virtual desktops, devices
use crate::{apps, lock, log, win, Res};
use serde_json::{json, Map, Value};
use std::ffi::{c_char, c_void};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering::SeqCst};
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant, SystemTime};
use windows::core::GUID;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::NetworkManagement::IpHelper::*;
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::Performance::*;
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use winreg::enums::*;
use winreg::RegKey;

fn hkcu() -> RegKey {
    RegKey::predef(HKEY_CURRENT_USER)
}
fn bytes(k: &RegKey, name: &str) -> Option<Vec<u8>> {
    k.get_raw_value(name).ok().map(|v| v.bytes.to_vec())
}

// ---------------------------------------------------------------- watchdog
// If Nimbus stops answering (its main process frozen: the dock no longer reacts to clicks), restart it.
// Nimbus pings every few seconds; a sleep/hibernate pause is not counted as a freeze.
static LAST_PING: Mutex<Option<SystemTime>> = Mutex::new(None);
static RESTART: Mutex<Option<String>> = Mutex::new(None);
pub fn ping() {
    *lock(&LAST_PING) = Some(SystemTime::now());
}
/// Nimbus, to learn how it ended
static NIMBUS: Mutex<Option<(isize, String)>> = Mutex::new(None);
pub fn nimbus_is(pid: u32, exe: String) {
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, pid) };
    if !h.is_null() {
        *lock(&NIMBUS) = Some((h as isize, exe));
    }
}
/// closed by a fault of its own: not by the user, by Task Manager (1), by the installer (-1) or with the session
fn is_crash(code: u32) -> bool {
    code >= 0xC000_0000 && code != 0xC000_013A && code != u32::MAX
}
fn crashed() -> Option<String> {
    let (h, exe) = lock(&NIMBUS).take()?;
    let mut code = 0;
    let known = unsafe { WaitForSingleObject(h as _, 5000) == WAIT_OBJECT_0 && GetExitCodeProcess(h as _, &mut code) != 0 };
    (known && is_crash(code) && !crate::taskbar::SESSION_ENDING.load(SeqCst)).then_some(exe)
}
/// three times in five minutes are enough: then it isn't going to work, and the PC is better off without it
fn once_more(before: &str, now: u64) -> Option<String> {
    let near: Vec<&str> = before.split(',').filter(|t| t.parse::<u64>().is_ok_and(|t| now.saturating_sub(t) < 300)).collect();
    (near.len() < 3).then(|| near.into_iter().map(String::from).chain([now.to_string()]).collect::<Vec<_>>().join(","))
}
pub fn watchdog_relaunch() {
    let mut exe = lock(&RESTART).take();
    if exe.is_none() {
        exe = crashed();
        if exe.is_some() {
            let Ok((k, _)) = hkcu().create_subkey("Software\\Nimbus") else { return };
            let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            match once_more(&k.get_value::<String, _>("Crashes").unwrap_or_default(), now) {
                Some(l) => drop(k.set_value("Crashes", &l)),
                None => {
                    let _ = k.delete_value("Crashes");
                    let say = "Nimbus stopped working several times in a row, so it wasn't started again. The Windows taskbar is back.\n\nYou can open Nimbus from Start to try again. What went wrong is in %APPDATA%\\Nimbus\\nimbus.log.";
                    unsafe { MessageBoxW(null_mut(), win::wide(say).as_ptr(), win::wide("Nimbus").as_ptr(), MB_ICONWARNING | MB_SETFOREGROUND | MB_TOPMOST) };
                    return;
                }
            }
        }
    }
    let Some(exe) = exe else { return };
    std::thread::sleep(Duration::from_millis(1500));
    if let Err(e) = std::process::Command::new(exe).arg("--restarted").spawn() {
        log(format!("watchdog: {e}"));
    }
}
fn times() -> (i64, i64) {
    let z = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut i, mut k, mut u) = (z, z, z);
    unsafe { GetSystemTimes(&mut i, &mut k, &mut u) };
    let n = |t: FILETIME| (t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64;
    (n(i), n(k) + n(u))
}
pub fn watchdog_start(pid: u32, exe: String) {
    static STARTED: Once = Once::new();
    if pid == 0 || exe.is_empty() {
        return;
    }
    STARTED.call_once(|| {
        ping();
        std::thread::spawn(move || {
            let mut tick = SystemTime::now();
            let (mut idle0, mut busy0) = times();
            loop {
                std::thread::sleep(Duration::from_secs(5));
                let now = SystemTime::now();
                let since = |t: SystemTime| now.duration_since(t).unwrap_or_default();
                // a starved system (a game compiling shaders, everything at 100%) isn't Nimbus being stuck: the silence only
                // counts while the processor has room to spare and this thread itself woke up on time
                let (idle1, busy1) = times();
                let (idle, busy) = (idle1 - idle0, busy1 - busy0);
                (idle0, busy0) = (idle1, busy1);
                let saturated = busy > 0 && idle * 100 / busy < 8;
                let late = since(tick).as_secs_f64();
                tick = now;
                let silence = {
                    let mut g = lock(&LAST_PING);
                    let last = g.get_or_insert(now);
                    if late > 30.0 {
                        *last = now; // the PC was asleep
                    } else if late > 8.0 || saturated {
                        *last += since(*last).min(Duration::from_secs(5)); // overloaded: wait longer
                    }
                    since(*last)
                };
                if silence < Duration::from_secs(45) {
                    continue;
                }
                *lock(&RESTART) = Some(exe); // the helper's exit path starts Nimbus again once the old one is gone
                let killed = unsafe {
                    let p = OpenProcess(PROCESS_TERMINATE, 0, pid);
                    let ok = !p.is_null() && TerminateProcess(p, 1) != 0;
                    if !p.is_null() {
                        CloseHandle(p);
                    }
                    ok
                };
                log(format!("watchdog: Nimbus stopped responding, {}", if killed { "restarted it" } else { "but it could not be closed" }));
                return;
            }
        });
    });
}

#[cfg(test)]
mod starting_again {
    use super::*;
    #[test]
    fn after_a_crash_but_not_for_ever() {
        assert!(is_crash(0xC0000409) && is_crash(0xC0000005));
        assert!(![0, 1, u32::MAX, 0x40010004, 0xC000013A].into_iter().any(is_crash));
        let mut l = String::new();
        for t in [1000, 1010, 1020] {
            l = once_more(&l, t).expect("not three yet");
        }
        assert_eq!((l.as_str(), once_more(&l, 1030)), ("1000,1010,1020", None));
        assert_eq!(once_more(&l, 1305).as_deref(), Some("1010,1020,1305"));
        assert_eq!(once_more("nonsense,,", 5).as_deref(), Some("5"));
    }
}

// ---------------------------------------------------------------- Windows light/dark theme, wallpaper
const THEME: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
pub fn dark() -> bool {
    hkcu().open_subkey(THEME).is_ok_and(|k| k.get_value::<u32, _>("AppsUseLightTheme").unwrap_or(1) == 0)
}
pub fn set_dark(on: bool) -> Res<()> {
    let light = u32::from(!on);
    let (k, _) = hkcu().create_subkey(THEME).map_err(crate::err)?;
    k.set_value("AppsUseLightTheme", &light).map_err(crate::err)?;
    k.set_value("SystemUsesLightTheme", &light).map_err(crate::err)?;
    // open apps switch theme right away
    let mut r = 0;
    unsafe { SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, win::wide("ImmersiveColorSet").as_ptr() as isize, SMTO_ABORTIFHUNG, 200, &mut r) };
    Ok(())
}
pub fn wallpaper() -> String {
    hkcu().open_subkey("Control Panel\\Desktop").and_then(|k| k.get_value("WallPaper")).unwrap_or_default()
}
pub fn set_wallpaper(path: &str) {
    unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, win::wide(path).as_ptr() as _, 3) };
}

/// Windows wants this right turned on in the process that asks
unsafe fn may_turn_off() {
    use windows_sys::Win32::Security::*;
    let mut token = null_mut();
    if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token) != 0 {
        let mut p: TOKEN_PRIVILEGES = std::mem::zeroed();
        p.PrivilegeCount = 1;
        p.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        if LookupPrivilegeValueW(null(), win::wide("SeShutdownPrivilege").as_ptr(), &mut p.Privileges[0].Luid) != 0 {
            AdjustTokenPrivileges(token, 0, &p, 0, null_mut(), null_mut());
        }
        CloseHandle(token);
    }
}
/// installs the updates that wait, then turns off or restarts
pub fn update_and(restart: bool) -> Res<()> {
    use windows_sys::Win32::System::Shutdown::*;
    let how = SHUTDOWN_INSTALL_UPDATES | if restart { SHUTDOWN_RESTART } else { SHUTDOWN_POWEROFF };
    let r = unsafe {
        may_turn_off();
        InitiateShutdownW(null(), null(), 0, how, SHTDN_REASON_MAJOR_OPERATINGSYSTEM | SHTDN_REASON_MINOR_UPGRADE | SHTDN_REASON_FLAG_PLANNED)
    };
    if r == 0 { Ok(()) } else { Err(format!("Windows refused ({r})")) }
}

/// suspends the PC. On its own thread: the call only comes back when the PC wakes up
pub fn sleep() {
    use windows_sys::Win32::System::Power::SetSuspendState;
    std::thread::spawn(|| unsafe {
        std::thread::sleep(Duration::from_millis(400)); // the panel closes first
        may_turn_off();
        if SetSuspendState(0, 0, 0) == 0 {
            log(format!("sleep: Windows refused ({})", GetLastError()));
        }
    });
}

// ---------------------------------------------------------------- statistics
pub fn stats() -> Value {
    let (rx, tx, ethernet) = network();
    let mut b = [0u16; 260];
    unsafe { GetSystemDirectoryW(b.as_mut_ptr(), 260) };
    let drive: String = win::text(&b).chars().take(2).collect();
    let (mut free, mut total) = (0u64, 0u64);
    unsafe { GetDiskFreeSpaceExW(win::wide(&format!("{drive}\\")).as_ptr(), &mut free, &mut total, null_mut()) };
    static GPU: Once = Once::new();
    GPU.call_once(|| {
        VRAM_TOTAL.store(vram_total(), SeqCst);
        std::thread::spawn(gpu_loop);
    });
    json!({ "rx": rx, "tx": tx, "ethernet": ethernet, "drive": drive, "diskFree": free, "diskTotal": total,
        "gpu": GPU_USAGE.load(SeqCst), "vramUsed": VRAM_USED.load(SeqCst), "vramTotal": VRAM_TOTAL.load(SeqCst) })
}
/// bytes received and sent since the PC started, and whether a real network cable is connected
fn network() -> (u64, u64, bool) {
    let (mut rx, mut tx, mut eth) = (0, 0, false);
    unsafe {
        let mut size = 32 * 1024u32;
        let mut buf: Vec<u64> = Vec::new(); // aligned for the structures inside
        for _ in 0..4 {
            buf.resize(size as usize / 8 + 1, 0);
            match GetAdaptersAddresses(0, GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER, null(), buf.as_mut_ptr() as _, &mut size) {
                ERROR_BUFFER_OVERFLOW => continue,
                NO_ERROR => {}
                _ => return (0, 0, false),
            }
            let mut a = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
            while !a.is_null() {
                let x = &*a;
                a = x.Next;
                if x.OperStatus != 1 || x.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
                    continue;
                }
                let mut row: MIB_IF_ROW2 = std::mem::zeroed();
                row.InterfaceLuid = x.Luid;
                if GetIfEntry2(&mut row) == NO_ERROR {
                    rx += row.InOctets;
                    tx += row.OutOctets;
                }
                if x.IfType == IF_TYPE_ETHERNET_CSMACD && !x.Description.is_null() {
                    let n = (0..).take_while(|&i| *x.Description.add(i) != 0).count();
                    let d = String::from_utf16_lossy(std::slice::from_raw_parts(x.Description, n));
                    eth |= !["Virtual", "Hyper-V", "VMware", "VirtualBox", "Loopback"].iter().any(|v| d.contains(v));
                }
            }
            break;
        }
    }
    (rx, tx, eth)
}

// graphics card, from Windows' performance counters (no admin rights needed)
static GPU_USAGE: AtomicI64 = AtomicI64::new(-1);
static VRAM_USED: AtomicI64 = AtomicI64::new(0);
static VRAM_TOTAL: AtomicI64 = AtomicI64::new(0);
struct Counters {
    query: isize,
    engine: isize,
    memory: isize,
}
const NO_CAP: u32 = 0x8000; // PDH_FMT_NOCAP100
impl Counters {
    /// ready to read: the usage needs two samples
    unsafe fn open() -> Option<Counters> {
        let mut query = 0isize;
        if PdhOpenQueryW(null(), 0, &mut query) != 0 {
            return None;
        }
        let add = |path: &str| {
            let mut c = 0isize;
            PdhAddEnglishCounterW(query, win::wide(path).as_ptr(), 0, &mut c);
            c
        };
        let c = Counters { query, engine: add("\\GPU Engine(*)\\Utilization Percentage"), memory: add("\\GPU Adapter Memory(*)\\Dedicated Usage") };
        PdhCollectQueryData(query);
        std::thread::sleep(Duration::from_millis(500));
        Some(c)
    }
    unsafe fn values(counter: isize) -> Vec<(String, f64)> {
        const MORE_DATA: u32 = 0x800007D2;
        let (mut size, mut n) = (0u32, 0u32);
        if counter == 0 || PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE | NO_CAP, &mut size, &mut n, null_mut()) != MORE_DATA {
            return Vec::new();
        }
        let mut buf = vec![0u64; size as usize / 8 + 1];
        let p = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE | NO_CAP, &mut size, &mut n, p) != 0 {
            return Vec::new();
        }
        std::slice::from_raw_parts(p, n as usize).iter().filter(|x| x.FmtValue.CStatus <= 1).map(|x| {
            let len = (0..).take_while(|&i| *x.szName.add(i) != 0).count();
            (String::from_utf16_lossy(std::slice::from_raw_parts(x.szName, len)), x.FmtValue.Anonymous.doubleValue)
        }).collect()
    }
}
impl Drop for Counters {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}
fn gpu_loop() {
    let (mut c, mut round) = (None, 0u32);
    loop {
        // the list follows the running programs: made again every now and then
        if round % 10 == 0 || c.is_none() {
            c = unsafe { Counters::open() };
        }
        round += 1;
        if let Some(c) = &c {
            unsafe {
                PdhCollectQueryData(c.query);
                let e = Counters::values(c.engine);
                let sum: f64 = e.iter().filter(|x| x.0.contains("engtype_3D")).map(|x| x.1).sum();
                GPU_USAGE.store(if e.is_empty() { -1 } else { sum.round_ties_even().clamp(0.0, 100.0) as i64 }, SeqCst);
                VRAM_USED.store(Counters::values(c.memory).iter().map(|x| x.1 as i64).max().unwrap_or(0), SeqCst);
            }
        }
        std::thread::sleep(Duration::from_millis(1500));
    }
}
/// video memory of the main graphics card (from the driver registry)
fn vram_total() -> i64 {
    let Ok(k) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey("SYSTEM\\ControlSet001\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}") else { return 0 };
    let size = |sub: String| {
        let g = k.open_subkey(sub).ok()?;
        let b = bytes(&g, "HardwareInformation.qwMemorySize").or_else(|| bytes(&g, "HardwareInformation.MemorySize"))?;
        b.first_chunk::<8>().map(|b| i64::from_le_bytes(*b)).or_else(|| b.first_chunk::<4>().map(|b| u32::from_le_bytes(*b) as i64))
    };
    k.enum_keys().flatten().filter(|s| s.len() == 4 && s.bytes().all(|c| c.is_ascii_digit())).filter_map(size).max().unwrap_or(0)
}

// ---------------------------------------------------------------- notifications (read-only access to the notification center database)
#[link(name = "winsqlite3", kind = "raw-dylib")]
extern "system" {
    fn sqlite3_open_v2(file: *const c_char, db: *mut *mut c_void, flags: i32, vfs: *const c_char) -> i32;
    fn sqlite3_close(db: *mut c_void) -> i32;
    fn sqlite3_prepare_v2(db: *mut c_void, sql: *const c_char, n: i32, stmt: *mut *mut c_void, tail: *mut *const c_char) -> i32;
    fn sqlite3_step(stmt: *mut c_void) -> i32;
    fn sqlite3_finalize(stmt: *mut c_void) -> i32;
    fn sqlite3_column_int64(stmt: *mut c_void, col: i32) -> i64;
    fn sqlite3_column_blob(stmt: *mut c_void, col: i32) -> *const u8;
    fn sqlite3_column_bytes(stmt: *mut c_void, col: i32) -> i32;
    fn sqlite3_busy_timeout(db: *mut c_void, ms: i32) -> i32;
}
fn query(path: &Path, flags: i32, limit: u32) -> Option<Vec<Value>> {
    let file = std::ffi::CString::new(path.to_string_lossy().as_bytes()).ok()?;
    let sql = std::ffi::CString::new(format!("SELECT n.Id, h.PrimaryId, n.ArrivalTime, n.Payload FROM Notification n JOIN NotificationHandler h ON h.RecordId = n.HandlerId WHERE n.Type = 'toast' ORDER BY n.ArrivalTime DESC LIMIT {limit}")).ok()?;
    let mut out = Vec::new();
    unsafe {
        let mut db = null_mut();
        let mut done = false;
        if sqlite3_open_v2(file.as_ptr(), &mut db, flags | 0x8000, null()) == 0 {
            sqlite3_busy_timeout(db, 1500);
            let mut st = null_mut();
            if sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut st, null_mut()) == 0 {
                let col = |c| {
                    let (p, n) = (sqlite3_column_blob(st, c), sqlite3_column_bytes(st, c));
                    if p.is_null() || n <= 0 { String::new() } else { String::from_utf8_lossy(std::slice::from_raw_parts(p, n as usize)).into_owned() }
                };
                let rc = loop {
                    match sqlite3_step(st) {
                        100 => {
                            let ft = sqlite3_column_int64(st, 2);
                            let time = if ft > 0 { (ft - 116444736000000000) / 10000 } else { 0 };
                            out.push(json!({ "id": sqlite3_column_int64(st, 0), "app": col(1), "time": time, "xml": col(3) }));
                        }
                        rc => break rc,
                    }
                };
                sqlite3_finalize(st);
                done = rc == 101;
            }
        }
        sqlite3_close(db);
        done.then_some(out)
    }
}
pub fn notifs(limit: u32) -> Value {
    let Some(path) = std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Microsoft\\Windows\\Notifications\\wpndatabase.db")).filter(|p| p.exists()) else { return json!([]) };
    if let Some(v) = query(&path, 0x1, limit) {
        return Value::Array(v);
    }
    // file locked by Windows: read a copy (with its WAL log)
    let tmp = std::env::temp_dir().join("nimbus-wpn");
    let copy = || -> std::io::Result<()> {
        std::fs::create_dir_all(&tmp)?;
        std::fs::copy(&path, tmp.join("wpn.db"))?;
        let (wal, to) = (path.with_file_name("wpndatabase.db-wal"), tmp.join("wpn.db-wal"));
        if wal.exists() {
            std::fs::copy(wal, to)?;
        } else if to.exists() {
            std::fs::remove_file(to)?;
        }
        Ok(())
    };
    if let Err(e) = copy() {
        log(format!("notifications: {e}"));
        return json!([]);
    }
    json!(query(&tmp.join("wpn.db"), 0x2, limit).unwrap_or_default())
}

// Windows banners turned off app by app (notifications still reach the notification center): Nimbus shows them
const BANNERS: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings";
// each app's own setting, kept in the registry until it's put back: a crash, a power cut or a shutdown can't lose it
const BANNERS_SAVED: &str = "Software\\Nimbus\\Banners";
const NOT_SET: u32 = u32::MAX; // the app had no ShowBanner value
static BANNERS_ON: Mutex<bool> = Mutex::new(false); // held while working: a check under way can't undo a restore
pub fn banners_off() {
    *lock(&BANNERS_ON) = true;
    banners_apply();
    static TIMER: Once = Once::new();
    TIMER.call_once(|| {
        std::thread::spawn(|| loop {
            std::thread::sleep(Duration::from_secs(20));
            banners_apply(); // new apps
        });
    });
}
fn banners_apply() {
    let on = lock(&BANNERS_ON);
    if !*on {
        return;
    }
    let (Ok(root), Ok((saved, _))) = (hkcu().open_subkey(BANNERS), hkcu().create_subkey(BANNERS_SAVED)) else { return };
    let left = apps::left_to_windows();
    for name in root.enum_keys().flatten() {
        if left.contains(&name) {
            continue;
        }
        let Ok(k) = root.open_subkey_with_flags(&name, KEY_READ | KEY_SET_VALUE) else { continue };
        let cur = k.get_value::<u32, _>("ShowBanner").ok();
        if cur == Some(0) {
            continue;
        }
        // saved first, then changed: without a saved value it's left alone
        if saved.get_raw_value(&name).is_err() && saved.set_value(&name, &cur.unwrap_or(NOT_SET)).is_err() {
            continue;
        }
        let _ = k.set_value("ShowBanner", &0u32);
    }
}
/// apps just left to Windows have their banners back
pub fn banners_left() {
    let _on = lock(&BANNERS_ON);
    let left = apps::left_to_windows();
    if let Ok(saved) = hkcu().open_subkey_with_flags(BANNERS_SAVED, KEY_READ | KEY_SET_VALUE) {
        give_back(&saved, |n| left.iter().any(|l| l == n));
    }
}
pub fn banners_restore() {
    let mut on = lock(&BANNERS_ON);
    *on = false;
    let Ok(saved) = hkcu().open_subkey_with_flags(BANNERS_SAVED, KEY_READ | KEY_SET_VALUE) else { return };
    give_back(&saved, |_| true);
}
/// the banners of some apps as they were
fn give_back(saved: &RegKey, which: impl Fn(&str) -> bool) {
    for name in saved.enum_values().flatten().map(|v| v.0).filter(|n| which(n)).collect::<Vec<_>>() {
        let put_back = || -> std::io::Result<()> {
            let was: u32 = saved.get_value(&name)?;
            match hkcu().open_subkey_with_flags(format!("{BANNERS}\\{name}"), KEY_READ | KEY_SET_VALUE) {
                Ok(k) if was == NOT_SET => match k.delete_value("ShowBanner") {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                    _ => {}
                },
                Ok(k) => k.set_value("ShowBanner", &was)?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {} // the app is gone
                Err(e) => return Err(e),
            }
            saved.delete_value(&name) // forgotten only once it's back in place
        };
        if let Err(e) = put_back() {
            log(format!("banners: {name}: {e}"));
        }
    }
}

// ---------------------------------------------------------------- virtual desktops (from the registry; switched with Ctrl+Win+arrows)
const DESKTOPS: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\VirtualDesktops";
fn desktop_ids() -> (Vec<[u8; 16]>, Option<usize>) {
    let k = hkcu().open_subkey(DESKTOPS).ok();
    let ids: Vec<[u8; 16]> = k.as_ref().and_then(|k| bytes(k, "VirtualDesktopIDs")).unwrap_or_default().chunks_exact(16).map(|c| c.try_into().unwrap()).collect();
    let cur = k.as_ref().and_then(|k| bytes(k, "CurrentVirtualDesktop")).or_else(|| {
        // Windows 10: per session
        let mut sid = 0;
        unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut sid) };
        let k = hkcu().open_subkey(format!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\SessionInfo\\{sid}\\VirtualDesktops")).ok()?;
        bytes(&k, "CurrentVirtualDesktop")
    });
    let at = cur.and_then(|c| ids.iter().position(|i| i[..] == c[..]));
    (ids, at)
}
pub fn desktops() -> Value {
    let (ids, cur) = desktop_ids();
    let names: Vec<String> = ids.iter().enumerate().map(|(i, id)| {
        let g = GUID { data1: u32::from_le_bytes(id[0..4].try_into().unwrap()), data2: u16::from_le_bytes([id[4], id[5]]), data3: u16::from_le_bytes([id[6], id[7]]), data4: id[8..].try_into().unwrap() };
        let name = hkcu().open_subkey(format!("{DESKTOPS}\\Desktops\\{{{g:?}}}")).and_then(|k| k.get_value::<String, _>("Name")).unwrap_or_default();
        if name.is_empty() { format!("Desktop {}", i + 1) } else { name }
    }).collect();
    json!({ "names": names, "cur": cur.unwrap_or(0) })
}
pub fn desktop_go(index: i64) {
    let (ids, Some(cur)) = desktop_ids() else { return };
    if index < 0 || index as usize >= ids.len() {
        return;
    }
    let by = index - cur as i64;
    for _ in 0..by.abs() {
        win::keys(&[0x11, 0x5B, if by > 0 { 0x27 } else { 0x25 }]);
        std::thread::sleep(Duration::from_millis(90));
    }
}

// ---------------------------------------------------------------- Peek, Bluetooth batteries, file associations, recycle bin
#[link(name = "dwmapi", kind = "raw-dylib")]
extern "system" {
    // window preview on the desktop (like hovering Windows taskbar thumbnails); undocumented
    #[link_ordinal(113)]
    fn DwmpActivateLivePreview(on: i32, hwnd: HWND, topmost: HWND, kind: u32, reserved: *const c_void) -> i32;
}
pub static PEEK: AtomicBool = AtomicBool::new(false);
pub fn peek(hw: i64, on: bool, keep: i64) {
    PEEK.store(on, SeqCst);
    unsafe { DwmpActivateLivePreview(i32::from(on), if on { win::hwnd(hw) } else { null_mut() }, win::hwnd(keep), 3, null()) };
}

#[repr(C)]
struct PropKey {
    fmtid: GUID,
    pid: u32,
}
#[repr(C)]
struct DevInfo {
    size: u32,
    class: GUID,
    inst: u32,
    reserved: usize,
}
#[link(name = "setupapi", kind = "raw-dylib")]
extern "system" {
    fn SetupDiGetClassDevsW(class: *const GUID, enumerator: *const u16, hwnd: HWND, flags: u32) -> isize;
    fn SetupDiEnumDeviceInfo(set: isize, i: u32, d: *mut DevInfo) -> i32;
    fn SetupDiGetDevicePropertyW(set: isize, d: *const DevInfo, key: *const PropKey, kind: *mut u32, buf: *mut u8, size: u32, need: *mut u32, flags: u32) -> i32;
    fn SetupDiDestroyDeviceInfoList(set: isize) -> i32;
}
/// battery level that Bluetooth devices (headphones, mice, keyboards) report to Windows
pub fn bt_battery() -> Value {
    static CACHE: Mutex<Option<(Instant, Value)>> = Mutex::new(None);
    let mut cache = lock(&CACHE);
    if let Some((_, v)) = cache.as_ref().filter(|c| c.0.elapsed() < Duration::from_secs(30)) {
        return v.clone();
    }
    const BATTERY: PropKey = PropKey { fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5), pid: 2 };
    const NAME: PropKey = PropKey { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
    let mut found: Vec<(String, u8)> = Vec::new();
    unsafe {
        let set = SetupDiGetClassDevsW(null(), null(), null_mut(), 0x2 | 0x4); // every device present
        let mut d = DevInfo { size: size_of::<DevInfo>() as u32, class: GUID::zeroed(), inst: 0, reserved: 0 };
        let mut i = 0;
        while set != -1 && SetupDiEnumDeviceInfo(set, i, &mut d) != 0 {
            i += 1;
            let mut buf = [0u8; 512];
            let mut read = |key: &PropKey| {
                let (mut kind, mut need) = (0, 0);
                (SetupDiGetDevicePropertyW(set, &d, key, &mut kind, buf.as_mut_ptr(), 512, &mut need, 0) != 0 && need > 0).then(|| buf[..need as usize].to_vec())
            };
            let Some(pct) = read(&BATTERY).map(|b| b[0]) else { continue };
            let name = read(&NAME).map_or("Device".into(), |b| win::text(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()));
            // "Headphones Hands-Free AG Audio" → "Headphones"
            let end = ["Hands-Free", "Avrcp", "Stereo", "AG Audio"].iter().filter_map(|s| name.find(s)).min();
            let name = end.map_or(name.as_str(), |e| name[..e].trim_end()).to_string();
            if pct <= 100 && !found.iter().any(|f| f.0 == name) {
                found.push((name, pct));
            }
        }
        if set != -1 {
            SetupDiDestroyDeviceInfoList(set);
        }
    }
    let v: Value = found.into_iter().map(|(n, p)| json!({ "name": n, "pct": p })).collect();
    *cache = Some((Instant::now(), v.clone()));
    v
}

/// which program opens each extension (for recent files in the app menu)
pub fn assoc(exts: &str) -> Value {
    let mut out = Map::new();
    for e in exts.split(',').filter(|e| !e.is_empty()) {
        let mut b = [0u16; 520];
        let mut n = 520;
        if unsafe { AssocQueryStringW(0, ASSOCSTR_EXECUTABLE, win::wide(e).as_ptr(), null(), b.as_mut_ptr(), &mut n) } == 0 {
            out.insert(e.to_string(), json!(win::text(&b)));
        }
    }
    Value::Object(out)
}
/// no Windows confirmation (Nimbus asks), no sound
pub fn empty_bin() {
    unsafe { SHEmptyRecycleBinW(null_mut(), null(), 0x1 | 0x4) };
}
