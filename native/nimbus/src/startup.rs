//! Ready when Windows starts, one Nimbus at a time
use crate::app::App;
use crate::sys::{env, log, run};
use windows::core::w;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// asks the running Nimbus to show its dock
pub const WM_REVEAL: u32 = WM_APP + 8;

fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
/// Start with Windows as early as possible: a task at sign-in starts right away and at normal priority, while "Run" entries wait
/// for Explorer's start-up delay. Windows starts the helper, tiny and immediate: it opens Nimbus and keeps the taskbar from
/// showing meanwhile (see taskbar.rs).
pub fn set(a: &mut App) {
    let exe = std::env::current_exe().unwrap_or_default();
    // only the installed copy: one that runs from where it was built must not take its place
    if a.bench || exe.components().any(|c| c.as_os_str() == "target") {
        return;
    }
    let (on, helper) = (a.cfg.autostart, a.work.helper_exe.display().to_string());
    a.job(
        move || {
            // the entry of older versions, or the fallback of this one
            let run_key = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
            unsafe {
                let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, run_key, w!("com.aeliok.nimbus"));
            }
            if !on {
                let _ = run("schtasks", &["/Delete", "/TN", "Nimbus", "/F"]);
                return;
            }
            let args = format!("--signin \"{}\"", exe.display());
            let user = xml(format!("{}\\{}", env("USERDOMAIN"), env("USERNAME")).trim_start_matches('\\'));
            let task = format!(
                r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Starts Nimbus when you sign in</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>4</Priority><AllowStartOnDemand>true</AllowStartOnDemand></Settings>
  <Actions Context="Author"><Exec><Command>{}</Command><Arguments>{}</Arguments></Exec></Actions>
</Task>"#,
                xml(&helper),
                xml(&args)
            );
            let file = std::env::temp_dir().join("nimbus-task.xml");
            let bytes: Vec<u8> = std::iter::once(0xFEFF).chain(task.encode_utf16()).flat_map(u16::to_le_bytes).collect();
            let ok = std::fs::write(&file, bytes).is_ok() && run("schtasks", &["/Create", "/TN", "Nimbus", "/XML", &file.to_string_lossy(), "/F"]).is_some();
            let _ = std::fs::remove_file(&file);
            if !ok {
                log("start-up task not created, using the Run entry");
                let v: Vec<u16> = format!("\"{helper}\" {args}\0").encode_utf16().collect();
                unsafe {
                    let _ = RegSetKeyValueW(HKEY_CURRENT_USER, run_key, w!("com.aeliok.nimbus"), REG_SZ.0, Some(v.as_ptr().cast()), v.len() as u32 * 2);
                }
            }
        },
        |_, _| {},
    );
}
/// the Nimbus already running is told to close, or to show itself
pub fn tell_other(quit: bool) {
    unsafe {
        if let Ok(h) = FindWindowW(w!("NimbusWindow"), w!("NimbusMain")) {
            let _ = PostMessageW(Some(h), if quit { WM_CLOSE } else { WM_REVEAL }, WPARAM(0), LPARAM(0));
        }
    }
}
