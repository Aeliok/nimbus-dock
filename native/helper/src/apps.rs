//! What apps offer outside their windows: the way back from a notification, the tasks in the menu of their icon, who is
//! listening or watching right now
use crate::{audio, err, lock, log, win, Res};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use windows::core::{Interface, GUID, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Storage::Packaging::Appx::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Notifications::{INotificationActivationCallback, NOTIFICATION_USER_INPUT_DATA};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::*;
use winreg::enums::*;
use winreg::RegKey;

const APP_MODEL: GUID = GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3);
const APP_ID: PROPERTYKEY = PROPERTYKEY { fmtid: APP_MODEL, pid: 5 };
const TOAST_ACTIVATOR: PROPERTYKEY = PROPERTYKEY { fmtid: APP_MODEL, pid: 26 };
const TITLE: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xf29f85e0_4ff9_1068_ab91_08002b27b3d9), pid: 2 };

fn shell_item(name: &str) -> Option<IShellItem2> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(name), None).ok() }
}
fn guid(s: &str) -> Option<GUID> {
    let s = s.trim().trim_matches(['{', '}']);
    unsafe { CLSIDFromString(&HSTRING::from(format!("{{{s}}}"))).ok() }
}

/// the program behind the name an app gives itself (Firefox goes by a number): its file, or the folder of its package
pub fn program(id: &str) -> String {
    const TARGET: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25), pid: 2 };
    if let Some(d) = package_dir(id) {
        return d.to_string_lossy().into_owned();
    }
    let linked = shell_item(&format!("shell:AppsFolder\\{id}")).and_then(|i| unsafe { i.GetString(&TARGET).ok().map(|p| audio::take(p)) });
    linked.filter(|p| p.to_lowercase().ends_with(".exe")).or_else(|| {
        // a Firefox without a shortcut
        [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().find_map(|root| {
            let k = RegKey::predef(root).open_subkey("Software\\Mozilla\\Firefox\\TaskBarIDs").ok()?;
            let dir = k.enum_values().flatten().map(|v| v.0).find(|n| k.get_value::<String, _>(n).is_ok_and(|v| win::same_text(&v, id)))?;
            Some(format!("{dir}\\firefox.exe"))
        })
    }).unwrap_or_default()
}

// ---------------------------------------------------------------- notifications
/// where the app's package is, for an app of the Store
fn package_dir(id: &str) -> Option<PathBuf> {
    let family = HSTRING::from(id.split_once('!')?.0);
    unsafe {
        let (mut n, mut len) = (0, 0);
        let _ = GetPackagesByPackageFamily(&family, &mut n, None, &mut len, None);
        if n == 0 {
            return None;
        }
        let (mut names, mut buf) = (vec![PWSTR::null(); n as usize], vec![0u16; len as usize]);
        GetPackagesByPackageFamily(&family, &mut n, Some(names.as_mut_ptr()), &mut len, Some(PWSTR(buf.as_mut_ptr()))).ok().ok()?;
        let full = names.first()?;
        let mut len = 0;
        let _ = GetPackagePathByFullName(PCWSTR(full.0), &mut len, None);
        let mut path = vec![0u16; len as usize];
        GetPackagePathByFullName(PCWSTR(full.0), &mut len, Some(PWSTR(path.as_mut_ptr()))).ok().ok()?;
        Some(PathBuf::from(win::text(&path)))
    }
}
/// the object an app leaves with Windows to be told that its notification was pressed
fn activator(id: &str) -> Option<GUID> {
    static KNOWN: Mutex<Option<HashMap<String, Option<GUID>>>> = Mutex::new(None);
    if let Some(g) = lock(&KNOWN).get_or_insert_with(HashMap::new).get(id) {
        return *g;
    }
    let in_registry = |root| {
        let k = RegKey::predef(root).open_subkey(format!("Software\\Classes\\AppUserModelId\\{id}")).ok()?;
        guid(&k.get_value::<String, _>("CustomActivator").ok()?)
    };
    let found = in_registry(HKEY_CURRENT_USER)
        .or_else(|| in_registry(HKEY_LOCAL_MACHINE))
        .or_else(|| unsafe { shell_item(&format!("shell:AppsFolder\\{id}"))?.GetCLSID(&TOAST_ACTIVATOR).ok() })
        .or_else(|| {
            let m = std::fs::read_to_string(package_dir(id)?.join("AppxManifest.xml")).ok()?;
            guid(m.split_once("ToastActivatorCLSID=\"")?.1.split('"').next()?)
        });
    lock(&KNOWN).get_or_insert_with(HashMap::new).insert(id.into(), found);
    found
}
pub fn can_answer(id: &str) -> bool {
    activator(id).is_some()
}
/// a notification, or one of its buttons, was pressed. The app may have to start first: on a thread of its own
pub fn answer(id: String, args: String, typed: Vec<(String, String)>) -> Res<()> {
    let class = activator(&id).ok_or("no way back to this app")?;
    std::thread::spawn(move || {
        let go = || unsafe {
            let c: INotificationActivationCallback = CoCreateInstance(&class, None, CLSCTX_LOCAL_SERVER)?;
            let _ = CoAllowSetForegroundWindow(&c, None);
            let text: Vec<(HSTRING, HSTRING)> = typed.iter().map(|(k, v)| (HSTRING::from(k), HSTRING::from(v))).collect();
            let data: Vec<NOTIFICATION_USER_INPUT_DATA> = text.iter().map(|(k, v)| NOTIFICATION_USER_INPUT_DATA { Key: PCWSTR(k.as_ptr()), Value: PCWSTR(v.as_ptr()) }).collect();
            c.Activate(&HSTRING::from(&id), &HSTRING::from(&args), &data)
        };
        if let Err(e) = go() {
            log(format!("notification of {id}: {e}"));
            crate::event("unanswered", json!(id)); // Nimbus opens the app instead
        }
    });
    Ok(())
}
// Apps whose buttons only Windows can press (they listen from inside themselves): their banners stay with Windows
const LEFT: &str = "Software\\Nimbus\\LeftToWindows";
pub fn left_to_windows() -> Vec<String> {
    let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey(LEFT);
    k.map(|k| k.enum_values().flatten().map(|v| v.0).collect()).unwrap_or_default()
}
/// does it have buttons that the app itself has to hear of?
fn has_buttons(xml: &str) -> bool {
    xml.split("<action ").skip(1).any(|a| {
        let a = a.split('>').next().unwrap_or("");
        !a.contains("activationType=\"protocol\"") && !a.contains("activationType=\"system\"")
    })
}
/// looked at with every new notification
pub fn learn(id: &str, xml: &str) -> bool {
    let left = left_to_windows();
    if left.iter().any(|l| l == id) {
        return true;
    }
    if has_buttons(xml) && !can_answer(id) {
        if let Ok((k, _)) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(LEFT) {
            let _ = k.set_value(id, &1u32);
            log(format!("notifications of {id}: left to Windows, only it can press their buttons"));
        }
    }
    false // this one had no banner of Windows yet
}

// ---------------------------------------------------------------- tasks of an app
/// names files after an app as Windows does
fn crc(id: &str) -> u64 {
    let mut c = u64::MAX;
    for b in id.to_uppercase().encode_utf16().flat_map(u16::to_le_bytes) {
        c ^= b as u64;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0x92C6_4265_D321_39A4 } else { c >> 1 };
        }
    }
    c
}
fn of_window(h: i64) -> Option<String> {
    unsafe {
        let hwnd = windows::Win32::Foundation::HWND(h as _);
        let named = SHGetPropertyStoreForWindow::<IPropertyStore>(hwnd).and_then(|s| s.GetValue(&APP_ID)).map(|v| v.to_string()).unwrap_or_default();
        if !named.is_empty() {
            return Some(named);
        }
        let p = windows::Win32::System::Threading::OpenProcess(windows::Win32::System::Threading::PROCESS_QUERY_LIMITED_INFORMATION, false, win::pid_of(win::hwnd(h))).ok()?;
        let (mut buf, mut n) = ([0u16; 512], 512u32);
        let ok = GetApplicationUserModelId(p, &mut n, Some(PWSTR(buf.as_mut_ptr()))).is_ok();
        let _ = windows::Win32::Foundation::CloseHandle(p);
        ok.then(|| win::text(&buf))
    }
}
/// a program without a name of its own goes by its path, with the well known folders as numbers
fn by_path(exe: &str) -> Vec<String> {
    let mut v = vec![exe.to_string()];
    for (var, id) in [("ProgramW6432", "6D809377-6AF0-444B-8957-A3773F02200E"), ("ProgramFiles(x86)", "7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E"), ("SystemRoot", "F38BF404-1D43-42F2-9305-67DE0B28FC23")] {
        let Ok(d) = std::env::var(var) else { continue };
        if exe.len() > d.len() && exe.is_char_boundary(d.len()) && win::same_text(&exe[..d.len()], &d) {
            v.push(format!("{{{id}}}{}", &exe[d.len()..]));
        }
    }
    v
}
/// what the app itself puts in the menu of its icon
pub fn tasks(path: &str, exe: &str, hwnd: i64) -> Value {
    let mut ids: Vec<String> = Vec::new();
    ids.extend(if hwnd != 0 { of_window(hwnd) } else { None });
    if let Some(id) = path.strip_prefix("shell:AppsFolder\\") {
        ids.push(id.into());
    } else {
        ids.extend(shell_item(path).and_then(|i| unsafe { i.GetString(&APP_ID).ok().map(|p| audio::take(p)) }).filter(|s| !s.is_empty()));
    }
    ids.extend(by_path(exe));
    let Some(dir) = std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("Microsoft\\Windows\\Recent\\CustomDestinations")) else { return json!([]) };
    for id in ids {
        if let Ok(b) = std::fs::read(dir.join(format!("{:x}.customDestinations-ms", crc(&id)))) {
            return Value::Array(read_tasks(&b, &id));
        }
    }
    json!([])
}
fn read_tasks(b: &[u8], id: &str) -> Vec<Value> {
    let mut out = Vec::new();
    let int = |at: usize| b.get(at..at + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()));
    let mut at = 12;
    for _ in 0..int(4).unwrap_or(0).min(32) {
        let Some(kind) = int(at) else { break };
        at += 4;
        let mut group = String::new();
        if kind == 0 {
            let Some(n) = b.get(at..at + 2).map(|x| u16::from_le_bytes(x.try_into().unwrap()) as usize) else { break };
            let Some(s) = b.get(at + 2..at + 2 + n * 2) else { break };
            group = plain(&String::from_utf16_lossy(&s.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()));
            at += 2 + n * 2;
        }
        if kind == 1 {
            at += 4; // "recent" and "frequent": Nimbus has its own
        } else {
            let n = int(at).unwrap_or(0);
            at += 4;
            for _ in 0..n.min(200) {
                let Some((v, used)) = b.get(at..).and_then(|r| link(r, id)) else { return out };
                at += used;
                if let Some((name, path, args, dir)) = v {
                    out.push(json!({ "name": name, "group": group, "path": path, "args": args, "dir": dir }));
                }
            }
        }
        if int(at) != Some(0xBABF_FBAB) {
            break;
        }
        at += 4;
    }
    out
}
/// names may be written as "the text number n of that file"
fn plain(s: &str) -> String {
    let s = s.trim_matches('\0');
    if !s.starts_with('@') {
        return s.to_string();
    }
    let mut buf = [0u16; 260];
    unsafe { SHLoadIndirectString(&HSTRING::from(s), &mut buf, None) }.map(|_| win::text(&buf)).unwrap_or_default()
}
type Task = (String, String, String, String);
/// a shortcut written in the middle of a file, and how long it is
fn link(b: &[u8], id: &str) -> Option<(Option<Task>, usize)> {
    const LINK: [u8; 16] = [1, 0x14, 2, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
    if b.get(..16)? != LINK {
        return None;
    }
    unsafe {
        let s = SHCreateMemStream(Some(&b[16..]))?;
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistStream>().ok()?.Load(&s).ok()?;
        let mut pos = 0u64;
        s.Seek(0, STREAM_SEEK_CUR, Some(&mut pos)).ok()?;
        let text = |f: &dyn Fn(&mut [u16]) -> windows::core::Result<()>| {
            let mut buf = vec![0u16; 2048];
            f(&mut buf).map(|_| win::text(&buf)).unwrap_or_default()
        };
        let mut path = text(&|x| l.GetPath(x, std::ptr::null_mut(), 0));
        let (args, dir) = (text(&|x| l.GetArguments(x)), text(&|x| l.GetWorkingDirectory(x)));
        let title = l.cast::<IPropertyStore>().and_then(|p| p.GetValue(&TITLE)).map(|v| plain(&v.to_string())).unwrap_or_default();
        let name = if title.is_empty() { plain(&text(&|x| l.GetDescription(x))) } else { title };
        if path.is_empty() && id.contains('!') {
            path = format!("app:{id}");
        }
        Some(((!name.is_empty() && !path.is_empty()).then_some((name, path, args, dir)), 16 + pos as usize))
    }
}
pub fn run_task(path: &str, args: &str, dir: &str) -> Res<()> {
    unsafe {
        if let Some(id) = path.strip_prefix("app:") {
            let m: IApplicationActivationManager = CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER).map_err(err)?;
            let _ = CoAllowSetForegroundWindow(&m, None);
            return m.ActivateApplication(&HSTRING::from(id), &HSTRING::from(args), AO_NONE).map(|_| ()).map_err(err);
        }
        let (p, a, d) = (HSTRING::from(path), HSTRING::from(args), HSTRING::from(dir));
        let r = ShellExecuteW(None, None, &p, &a, &d, windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL);
        if r.0 as isize > 32 { Ok(()) } else { Err(format!("not opened ({})", r.0 as isize)) }
    }
}

// ---------------------------------------------------------------- microphone and camera
/// the programs using it now, as Windows' own privacy page counts them
fn using(what: &str) -> Vec<(String, String)> {
    let mut v = Vec::new();
    let Ok(root) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(format!("Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\{what}")) else { return v };
    let now = |k: &RegKey| k.get_value::<u64, _>("LastUsedTimeStop").is_ok_and(|t| t == 0) && k.get_value::<u64, _>("LastUsedTimeStart").is_ok_and(|t| t != 0);
    for n in root.enum_keys().flatten() {
        if n != "NonPackaged" && root.open_subkey(&n).is_ok_and(|k| now(&k)) {
            v.push((n.split('_').next().unwrap_or(&n).rsplit('.').next().unwrap_or(&n).to_string(), String::new()));
        }
    }
    let Ok(root) = root.open_subkey("NonPackaged") else { return v };
    for n in root.enum_keys().flatten() {
        if root.open_subkey(&n).is_ok_and(|k| now(&k)) {
            let exe = n.replace('#', "\\");
            // one that crashed never says it has stopped
            if win::running(&exe) {
                v.push((audio::app_name(&exe), exe));
            }
        }
    }
    v
}
pub fn listening() -> Value {
    let say = |v: Vec<(String, String)>| v.into_iter().map(|(n, e)| json!({ "name": n, "exe": e })).collect::<Vec<_>>();
    let mic = using("microphone");
    let mute = if mic.is_empty() { None } else { audio::mic_muted().ok() };
    json!({ "mic": say(mic), "cam": say(using("webcam")), "mute": mute })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn files_are_named_as_windows_does() {
        assert_eq!(crc("Microsoft.Windows.Explorer"), 0xf01b4d95cf55d32a);
    }
    #[test]
    fn buttons_only_the_app_can_hear() {
        assert!(has_buttons(r#"<actions><action content="Reply" arguments="r"/></actions>"#));
        assert!(!has_buttons(r#"<actions><action activationType="protocol" content="Open" arguments="x:"/><action activationType="system" arguments="dismiss"/></actions>"#));
        assert!(!has_buttons("<toast/>"));
    }
    /// what this PC has: names and numbers, never what the notifications say
    #[test]
    #[ignore]
    fn on_this_pc() {
        crate::com::init_sta();
        let all = crate::sys::notifs(200);
        let mut seen: Vec<String> = Vec::new();
        for n in all.as_array().unwrap() {
            let (id, x) = (n["app"].as_str().unwrap(), n["xml"].as_str().unwrap());
            let l = format!("{id}: answers={} buttons={} launch={} actions={}", can_answer(id), has_buttons(x), x.contains("launch="), x.matches("<action ").count());
            if !seen.contains(&l) {
                println!("{l}");
                seen.push(l);
            }
        }
        let dir = PathBuf::from(std::env::var_os("APPDATA").unwrap()).join("Microsoft\\Windows\\Recent\\CustomDestinations");
        for f in std::fs::read_dir(dir).unwrap().flatten() {
            let b = std::fs::read(f.path()).unwrap();
            let t = read_tasks(&b, "x!x");
            println!("{:?} {} bytes, {} tasks, first in {:?}", f.file_name(), b.len(), t.len(), t.first().map(|t| t["path"].as_str().unwrap().rsplit('\\').next().unwrap().to_string()));
        }
        println!("in use: {}", listening());
        println!("bluetooth: {}", audio::bt_devices().unwrap());
        println!("updates waiting: {}", crate::com::updates_waiting());
    }
}

#[cfg(test)]
mod programs {
    /// for looking, on this PC: NIMBUS_APP names the app
    #[test]
    #[ignore]
    fn which_program() {
        crate::com::init_mta();
        for id in std::env::var("NIMBUS_APP").unwrap_or_default().split(',') {
            println!("{id} -> {}", super::program(id));
        }
    }
}
