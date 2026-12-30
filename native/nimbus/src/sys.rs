//! Small things about Windows: folders, files, the log, dates, programs to start
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Time::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

pub fn env(k: &str) -> String {
    std::env::var(k).unwrap_or_default()
}
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
/// the last part of a path
pub fn base(p: &str) -> &str {
    p.rsplit(['\\', '/']).next().unwrap_or(p)
}
pub fn base_low(p: &str) -> String {
    base(p).to_lowercase()
}
/// name of the program, without .exe or .lnk
pub fn stem(p: &str) -> String {
    let b = base_low(p);
    b.strip_suffix(".exe").or(b.strip_suffix(".lnk")).unwrap_or(&b).to_string()
}
pub fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}
pub fn ext(p: &str) -> String {
    base(p).rsplit_once('.').map_or(String::new(), |e| e.1.to_lowercase())
}
/// Documents, Downloads, Pictures, Music, Videos: wherever the user moved them
pub fn folder(name: &str) -> String {
    let id = match name {
        "Documents" => &FOLDERID_Documents,
        "Downloads" => &FOLDERID_Downloads,
        "Music" => &FOLDERID_Music,
        "Videos" => &FOLDERID_Videos,
        _ => &FOLDERID_Pictures,
    };
    unsafe {
        SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).map_or_else(
            |_| format!("{}\\{name}", env("USERPROFILE")),
            |p| {
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as _));
                s
            },
        )
    }
}

// ---------------------------------------------------------------- the log
static LOG: OnceLock<(PathBuf, Mutex<()>)> = OnceLock::new();
/// it starts over once it passes 1 MB (the previous one is kept)
pub fn log_to(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let p = dir.join("nimbus.log");
    if std::fs::metadata(&p).is_ok_and(|m| m.len() > 1 << 20) {
        let _ = std::fs::rename(&p, dir.join("nimbus.old.log"));
    }
    let _ = LOG.set((p, Mutex::new(())));
    std::panic::set_hook(Box::new(|i| log(&format!("error: {i}"))));
}
pub fn log_path() -> String {
    LOG.get().map_or(String::new(), |l| l.0.to_string_lossy().into())
}
pub fn log(s: &str) {
    let Some((p, m)) = LOG.get() else { return };
    let _g = m.lock();
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(p) {
        let t = unsafe { GetSystemTime() };
        let _ = writeln!(f, "[{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z] {s}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds);
    }
}

// ---------------------------------------------------------------- dates
/// ms since 1970
pub fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}
/// days since 1970 of a date; months from 1, and any number of them
pub fn day_number(y: i32, m: i32, d: i32) -> i64 {
    let (y, m) = (y + (m - 1).div_euclid(12), (m - 1).rem_euclid(12) + 1);
    let y = if m <= 2 { y - 1 } else { y } as i64;
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) as i64 + 2) / 5 + d as i64 - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}
pub fn from_day(n: i64) -> (i32, i32, i32) {
    let z = n + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    ((yoe + era * 400 + (m <= 2) as i64) as i32, m as i32, (doy - (153 * mp + 2) / 5 + 1) as i32)
}
/// a local date and time
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct When {
    pub y: i32,
    pub m: i32,
    pub d: i32,
    pub h: i32,
    pub min: i32,
    pub s: i32,
}
impl When {
    pub fn now() -> When {
        When::at(now_ms())
    }
    pub fn at(ms: f64) -> When {
        let t = ((ms / 1000.0).floor() as i64 + 11_644_473_600) * 10_000_000;
        let ft = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
        unsafe {
            let (mut u, mut l) = (SYSTEMTIME::default(), SYSTEMTIME::default());
            let _ = FileTimeToSystemTime(&ft, &mut u);
            let _ = SystemTimeToTzSpecificLocalTime(None, &u, &mut l);
            When { y: l.wYear as i32, m: l.wMonth as i32, d: l.wDay as i32, h: l.wHour as i32, min: l.wMinute as i32, s: l.wSecond as i32 }
        }
    }
    /// midnight of a day
    pub fn on(day: i64) -> When {
        let (y, m, d) = from_day(day);
        When { y, m, d, ..Default::default() }
    }
    pub fn day(&self) -> i64 {
        day_number(self.y, self.m, self.d)
    }
    /// 0 is Sunday
    pub fn weekday(&self) -> usize {
        (self.day() + 4).rem_euclid(7) as usize
    }
    /// as if it were in UTC
    pub fn utc_ms(&self) -> f64 {
        (self.day() * 86400 + (self.h * 3600 + self.min * 60 + self.s) as i64) as f64 * 1000.0
    }
    pub fn ms(&self) -> f64 {
        let (y, m, d) = from_day(self.day());
        let l = SYSTEMTIME { wYear: y as u16, wMonth: m as u16, wDay: d as u16, wHour: self.h as u16, wMinute: self.min as u16, wSecond: self.s as u16, ..Default::default() };
        let (mut u, mut f) = (SYSTEMTIME::default(), FILETIME::default());
        unsafe {
            if TzSpecificLocalTimeToSystemTime(None, &l, &mut u).is_err() || SystemTimeToFileTime(&u, &mut f).is_err() {
                return self.utc_ms();
            }
        }
        (((f.dwHighDateTime as i64) << 32 | f.dwLowDateTime as i64) / 10_000 - 11_644_473_600_000) as f64
    }
    pub fn hm(&self) -> String {
        format!("{:02}:{:02}", self.h, self.min)
    }
}
pub const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
pub const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
impl When {
    pub fn day_name(&self) -> &'static str {
        DAYS[self.weekday()]
    }
    pub fn month_name(&self) -> &'static str {
        MONTHS[(self.m - 1).clamp(0, 11) as usize]
    }
    /// "Tue, Mar 4"
    pub fn short(&self) -> String {
        format!("{}, {} {}", &self.day_name()[..3], &self.month_name()[..3], self.d)
    }
}
pub fn ago(ms: f64) -> String {
    let m = ((now_ms() - ms) / 60000.0).round();
    if m < 1.0 {
        "now".into()
    } else if m < 60.0 {
        format!("{m} min")
    } else if m < 1440.0 {
        format!("{} h", (m / 60.0).round())
    } else {
        let d = When::at(ms);
        format!("{} {}", &d.month_name()[..3], d.d)
    }
}

// ---------------------------------------------------------------- starting things
fn shell(file: &str, args: &str) -> bool {
    unsafe {
        let (f, a) = (wide(file), wide(args));
        let r = ShellExecuteW(None, w!("open"), PCWSTR(f.as_ptr()), if args.is_empty() { PCWSTR::null() } else { PCWSTR(a.as_ptr()) }, None, SW_SHOWNORMAL);
        r.0 as isize > 32
    }
}
/// a file, a folder, an address, a page of Windows Settings, an app of Start ("shell:AppsFolder\…")
pub fn open(what: &str) {
    let ok = match what {
        "control" | "taskmgr" => shell(&format!("{what}.exe"), ""),
        w if w.to_lowercase().starts_with("shell:") => shell("explorer.exe", &w.replace('"', "")),
        w => {
            // programs start in their own folder, as from Explorer
            let (f, dir) = (wide(w), wide(Path::new(w).parent().and_then(|d| d.to_str()).unwrap_or("")));
            unsafe { ShellExecuteW(None, None, PCWSTR(f.as_ptr()), None, if w.contains(":\\") { PCWSTR(dir.as_ptr()) } else { PCWSTR::null() }, SW_SHOWNORMAL).0 as isize > 32 }
        }
    };
    if !ok {
        log(&format!("not opened: {what}"));
    }
}
pub fn show_in_folder(p: &str) {
    shell("explorer.exe", &format!("/select,\"{}\"", p.replace('"', "")));
}
/// a program without its window; what it prints, if it ended well
pub fn run(exe: &str, args: &[&str]) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let o = std::process::Command::new(exe).args(args).creation_flags(0x0800_0000).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}
/// a program that goes on by itself, without a window
pub fn hidden(exe: &str, args: &[&str]) {
    use std::os::windows::process::CommandExt;
    if let Err(e) = std::process::Command::new(exe).args(args).creation_flags(0x0800_0000 | 0x0000_0200).spawn() {
        log(&format!("not started: {e}"));
    }
}
/// as administrator: Windows asks the user
pub fn open_admin(what: &str) {
    let f = wide(what);
    let r = unsafe { ShellExecuteW(None, windows::core::w!("runas"), PCWSTR(f.as_ptr()), None, None, SW_SHOWNORMAL).0 as isize };
    if r <= 32 {
        log(&format!("not opened as administrator ({r})"));
    }
}
/// files, with a program, a shortcut or an app of Start
pub fn open_with(app: &str, files: &[String]) {
    let store = app.strip_prefix("shell:AppsFolder\\").filter(|id| id.contains('!'));
    let ok = if let Some(id) = store {
        let go = || unsafe {
            let all: Vec<_> = files.iter().map(|f| ILCreateFromPathW(PCWSTR(wide(f).as_ptr()))).collect();
            let r = SHCreateShellItemArrayFromIDLists(&all.iter().map(|p| *p as *const _).collect::<Vec<_>>()).and_then(|items| {
                let m: IApplicationActivationManager = CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)?;
                m.ActivateForFile(PCWSTR(wide(id).as_ptr()), &items, windows::core::w!("open"))
            });
            all.iter().for_each(|p| ILFree(Some(*p)));
            r
        };
        go().is_ok()
    } else {
        // a path that ends with a bar would eat the quotes
        let one = |f: &String| format!("\"{}{}\"", f, if f.ends_with('\\') { "\\" } else { "" });
        shell(app, &files.iter().map(one).collect::<Vec<_>>().join(" "))
    };
    if !ok {
        log("files not opened with that app");
    }
}
/// the program that gets the press may bring its window forward
pub fn let_forward() {
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(windows::Win32::UI::WindowsAndMessaging::ASFW_ANY);
    }
}
pub fn animations() -> bool {
    use windows::Win32::UI::WindowsAndMessaging as sp;
    let mut on = 1i32;
    unsafe {
        let _ = sp::SystemParametersInfoW(sp::SPI_GETCLIENTAREAANIMATION, 0, Some((&mut on as *mut i32).cast()), sp::SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    on != 0
}
pub fn launch(exe: &str, args: &[String]) {
    if let Err(e) = std::process::Command::new(exe).args(args).spawn() {
        log(&format!("not opened: {e}"));
    }
}

/// where a shortcut leads, and the file its icon comes from
pub fn link(p: &str) -> Option<(String, String)> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(PCWSTR(wide(p).as_ptr()), STGM_READ).ok()?;
        let (mut t, mut i, mut n) = ([0u16; 1024], [0u16; 1024], 0);
        let _ = l.GetPath(&mut t, std::ptr::null_mut(), 0);
        let _ = l.GetIconLocation(&mut i, &mut n);
        let s = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]);
        let mut icon = [0u16; 1024];
        let k = windows::Win32::System::Environment::ExpandEnvironmentStringsW(PCWSTR(i.as_ptr()), Some(&mut icon));
        Some((s(&t), if k > 0 { s(&icon) } else { String::new() }))
    }
}
/// where a shortcut leads; any other file: itself
pub fn target(p: &str) -> String {
    if ext(p) != "lnk" {
        return p.to_string();
    }
    link(p).map(|l| l.0).filter(|t| !t.is_empty()).unwrap_or_else(|| p.to_string())
}

pub fn uptime() -> f64 {
    unsafe { GetTickCount64() as f64 / 1000.0 }
}
pub fn memory() -> (f64, f64) {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe {
        let _ = GlobalMemoryStatusEx(&mut m);
    }
    ((m.ullTotalPhys - m.ullAvailPhys) as f64, m.ullTotalPhys as f64)
}
/// the processor's idle and total time so far
pub fn cpu_times() -> (u64, u64) {
    let (mut i, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    let v = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    unsafe {
        let _ = windows::Win32::System::Threading::GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u));
    }
    (v(i), v(k) + v(u)) // the kernel's time includes the idle one
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn days_and_dates() {
        assert_eq!(day_number(1970, 1, 1), 0);
        assert_eq!(day_number(2026, 14, 1), day_number(2027, 2, 1));
        for n in (-1000..60000).step_by(37) {
            let (y, m, d) = from_day(n);
            assert_eq!(day_number(y, m, d), n);
        }
        let w = When { y: 2026, m: 12, d: 27, h: 13, min: 5, s: 9 };
        assert_eq!((w.weekday(), w.short().as_str()), (0, "Sun, Dec 27"));
        assert_eq!(When::at(w.ms()), w);
        let s = When { m: 7, ..w }; // summer time
        assert_eq!(When::at(s.ms()), s);
    }
    #[test]
    fn names() {
        assert_eq!((stem(r"C:\A b\Code.EXE").as_str(), base("x"), cap("steam").as_str(), ext("a.B.Png").as_str()), ("code", "x", "Steam", "png"));
    }
}
