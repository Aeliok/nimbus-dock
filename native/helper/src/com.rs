//! COM: apartments, command lanes, and the automation objects behind Start's app list, screen brightness and file search
use crate::{err, log, win, Res};
use serde_json::{json, Value};
use std::sync::mpsc::{channel, Sender};
use windows::core::{BSTR, GUID, HSTRING, PCWSTR};
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Globalization::{CompareStringEx, NORM_IGNORECASE};
use windows_sys::Win32::System::Threading::{CreateEventW, GetCurrentThread, SetEvent, SetThreadPriority, INFINITE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub fn init_mta() {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
}
pub fn init_sta() {
    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
}

type Job = Box<dyn FnOnce() + Send>;
/// Runs commands in order on an STA thread (required by the shell COM APIs). It keeps answering window messages while
/// it waits, so a hidden window COM made there never holds up a system-wide broadcast.
pub struct StaQueue {
    tx: Sender<Job>,
    wake: isize,
}
impl StaQueue {
    pub fn new(priority: i32) -> Self {
        let (tx, rx) = channel::<Job>();
        let wake = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) } as isize;
        std::thread::spawn(move || unsafe {
            SetThreadPriority(GetCurrentThread(), priority);
            init_sta();
            loop {
                while let Ok(job) = rx.try_recv() {
                    job();
                }
                MsgWaitForMultipleObjectsEx(1, &(wake as HANDLE), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                let mut m: MSG = std::mem::zeroed();
                while PeekMessageW(&mut m, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
        });
        Self { tx, wake }
    }
    pub fn post(&self, job: impl FnOnce() + Send + 'static) {
        let _ = self.tx.send(Box::new(job));
        unsafe { SetEvent(self.wake as HANDLE) };
    }
}

// ---------------------------------------------------------------- automation objects (late bound)
struct Obj(IDispatch);
impl Obj {
    fn create(prog_id: &str) -> Res<Obj> {
        unsafe {
            let clsid = CLSIDFromProgID(&HSTRING::from(prog_id)).map_err(err)?;
            CoCreateInstance(&clsid, None, CLSCTX_INPROC_SERVER | CLSCTX_LOCAL_SERVER).map(Obj).map_err(err)
        }
    }
    /// calls a method or reads a property
    fn call(&self, name: &str, args: Vec<VARIANT>) -> Res<VARIANT> {
        unsafe {
            let n = HSTRING::from(name);
            let mut id = 0;
            self.0.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(n.as_ptr()), 1, 0x400, &mut id).map_err(err)?;
            let mut args: Vec<VARIANT> = args.into_iter().rev().collect(); // last argument first
            let p = DISPPARAMS { rgvarg: args.as_mut_ptr(), cArgs: args.len() as u32, ..Default::default() };
            let mut out = VARIANT::default();
            let mut info = EXCEPINFO::default();
            self.0.Invoke(id, &GUID::zeroed(), 0x400, DISPATCH_METHOD | DISPATCH_PROPERTYGET, &p, Some(&mut out), Some(&mut info), None).map_err(|e| {
                let d = info.bstrDescription.to_string();
                format!("{name}: {}", if d.is_empty() { e.to_string() } else { d })
            })?;
            Ok(out)
        }
    }
    fn obj(&self, name: &str, args: Vec<VARIANT>) -> Res<Obj> {
        IDispatch::try_from(&self.call(name, args)?).map(Obj).map_err(err)
    }
    fn int(&self, name: &str) -> Res<i32> {
        i32::try_from(&self.call(name, vec![])?).map_err(err)
    }
    /// empty when the value isn't set
    fn text(&self, name: &str) -> Res<String> {
        Ok(BSTR::try_from(&self.call(name, vec![])?).map(|b| b.to_string()).unwrap_or_default())
    }
}
fn text(s: &str) -> VARIANT {
    VARIANT::from(BSTR::from(s))
}

/// Start's apps, Store ones included
pub fn start_apps() -> Res<Value> {
    let items = Obj::create("Shell.Application")?.obj("NameSpace", vec![text("shell:AppsFolder")])?.obj("Items", vec![])?;
    let mut apps = Vec::new();
    for i in 0..items.int("Count")? {
        let Ok(it) = items.obj("Item", vec![VARIANT::from(i)]) else { continue };
        let (name, id) = (it.text("Name")?, it.text("Path")?);
        if !name.is_empty() && !id.is_empty() {
            apps.push((win::wide(&name), name, id));
        }
    }
    // in the user's own language order
    apps.sort_by(|a, b| unsafe { CompareStringEx(std::ptr::null(), NORM_IGNORECASE, a.0.as_ptr(), -1, b.0.as_ptr(), -1, std::ptr::null(), std::ptr::null(), 0) }.cmp(&2));
    Ok(apps.into_iter().map(|(_, name, id)| json!({ "name": name, "id": id })).collect())
}

// brightness via WMI (only screens that support it, e.g. laptops); null if unavailable
fn wmi(query: &str) -> Res<Option<Obj>> {
    let set = Obj::create("WbemScripting.SWbemLocator")?.obj("ConnectServer", vec![text("."), text("root\\WMI")])?.obj("ExecQuery", vec![text(query)])?;
    if set.int("Count")? == 0 {
        return Ok(None);
    }
    set.obj("ItemIndex", vec![VARIANT::from(0i32)]).map(Some)
}
pub fn brightness() -> Value {
    match wmi("SELECT CurrentBrightness FROM WmiMonitorBrightness") {
        Ok(Some(o)) => o.int("CurrentBrightness").map_or(Value::Null, |v| json!(v)),
        _ => Value::Null,
    }
}
pub fn set_brightness(v: i64) -> Res<()> {
    if let Some(o) = wmi("SELECT * FROM WmiMonitorBrightnessMethods")? {
        o.call("WmiSetBrightness", vec![VARIANT::from(1i32), VARIANT::from(v.clamp(0, 100) as u8)])?;
    }
    Ok(())
}

/// updates of Windows that are ready and wait for the PC to turn off or restart
pub fn updates_waiting() -> bool {
    use windows::Win32::System::UpdateAgent::{ISystemInformation, SystemInformation};
    unsafe { CoCreateInstance::<_, ISystemInformation>(&SystemInformation, None, CLSCTX_INPROC_SERVER).and_then(|i| i.RebootRequired()) }.is_ok_and(|b| b.as_bool())
}

/// files and folders from the Windows Search index (fast, like Start menu search)
pub fn find_files(q: &str) -> Value {
    let q = q.replace('\'', "''").replace('"', "");
    let q = q.trim();
    if q.chars().count() < 2 {
        return json!([]);
    }
    let mut out = Vec::new();
    if let Err(e) = search(q, &mut out) {
        log(format!("file search: {e}"));
    }
    Value::Array(out)
}
fn search(q: &str, out: &mut Vec<Value>) -> Res<()> {
    let home = std::env::var("USERPROFILE").map_err(err)?.replace('\\', "/").replace('\'', "''");
    let sql = format!(
        "SELECT TOP 8 System.ItemPathDisplay, System.ItemNameDisplay, System.ItemType FROM SystemIndex \
         WHERE SCOPE='file:{home}' AND CONTAINS(System.FileName, '\"{q}*\"') AND NOT System.ItemPathDisplay LIKE '%\\AppData\\%' \
         ORDER BY System.Search.Rank DESC, System.DateModified DESC"
    );
    let db = Obj::create("ADODB.Connection")?;
    db.call("Open", vec![text("Provider=Search.CollatorDSO;Extended Properties='Application=Windows';")])?;
    let rows = db.obj("Execute", vec![text(&sql)])?;
    while !bool::try_from(&rows.call("EOF", vec![])?).map_err(err)? {
        let fields = rows.obj("Fields", vec![])?;
        let col = |i: i32| fields.obj("Item", vec![VARIANT::from(i)])?.text("Value");
        out.push(json!({ "path": col(0)?, "name": col(1)?, "folder": col(2)? == "Directory" }));
        rows.call("MoveNext", vec![])?;
    }
    let _ = rows.call("Close", vec![]);
    let _ = db.call("Close", vec![]);
    Ok(())
}
