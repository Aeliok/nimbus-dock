//! Audio: master volume, outputs, per-app volume, level meter
use crate::{err, lock, win, Res};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::null;
use std::sync::Mutex;
use windows::core::{IUnknown, Interface, GUID, HRESULT, HSTRING, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::*;
use windows::Win32::System::Com::*;
use windows_sys::Win32::Storage::FileSystem::*;

fn enumerator() -> Res<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(err) }
}
fn default() -> Res<IMMDevice> {
    unsafe { enumerator()?.GetDefaultAudioEndpoint(eRender, eMultimedia).map_err(err) }
}
fn on_default<T: Interface>() -> Res<T> {
    unsafe { default()?.Activate(CLSCTX_ALL, None).map_err(err) }
}
pub unsafe fn take(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0 as _));
    s
}

/// volume 0..1 and mute
pub fn state() -> Res<(f32, bool)> {
    let v: IAudioEndpointVolume = on_default()?;
    unsafe { Ok((v.GetMasterVolumeLevelScalar().map_err(err)?, v.GetMute().map_err(err)?.as_bool())) }
}
pub fn set_volume(x: f32) -> Res<()> {
    unsafe { on_default::<IAudioEndpointVolume>()?.SetMasterVolumeLevelScalar(x.clamp(0.0, 1.0), null()).map_err(err) }
}
pub fn set_mute(m: bool) -> Res<()> {
    unsafe { on_default::<IAudioEndpointVolume>()?.SetMute(m, null()).map_err(err) }
}
// ---------------------------------------------------------------- microphone
/// the one in use for calls and the one in use for everything else: often the same
fn mics() -> Res<Vec<IAudioEndpointVolume>> {
    let e = enumerator()?;
    let all = unsafe { [eCommunications, eConsole].iter().filter_map(|r| e.GetDefaultAudioEndpoint(eCapture, *r).and_then(|d| d.Activate(CLSCTX_ALL, None)).ok()).collect::<Vec<_>>() };
    if all.is_empty() { Err("no microphone".into()) } else { Ok(all) }
}
pub fn mic_muted() -> Res<bool> {
    unsafe { mics()?[0].GetMute().map(|m| m.as_bool()).map_err(err) }
}
pub fn mute_mic(m: bool) -> Res<()> {
    mics()?.iter().try_for_each(|v| unsafe { v.SetMute(m, null()).map_err(err) })
}

// ---------------------------------------------------------------- Bluetooth headphones and speakers
/// every Bluetooth sound device paired with the PC: its name, whether it is connected, the parts that can connect it
fn bluetooth() -> Res<Vec<(String, bool, Vec<IKsControl>)>> {
    const NAME: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x026e516e_b814_414b_83cd_856d6fef4822), pid: 2 };
    let mut out: Vec<(String, bool, Vec<IKsControl>)> = Vec::new();
    unsafe {
        let e = enumerator()?;
        let all = e.EnumAudioEndpoints(eAll, DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0)).map_err(err)?;
        for i in 0..all.GetCount().map_err(err)? {
            let one = || -> windows::core::Result<Option<(String, bool, IKsControl)>> {
                let d = all.Item(i)?;
                let t: IDeviceTopology = d.Activate(CLSCTX_ALL, None)?;
                let id = take(t.GetConnector(0)?.GetDeviceIdConnectedTo()?);
                if !id.to_lowercase().contains("bth") {
                    return Ok(None);
                }
                let k: IKsControl = e.GetDevice(&HSTRING::from(id))?.Activate(CLSCTX_ALL, None)?;
                let name = d.OpenPropertyStore(STGM_READ)?.GetValue(&NAME)?.to_string();
                Ok(Some((name, d.GetState()? == DEVICE_STATE_ACTIVE, k)))
            };
            let Ok(Some((name, on, k))) = one() else { continue };
            match out.iter_mut().find(|o| o.0 == name) {
                Some(o) => {
                    o.1 |= on;
                    o.2.push(k);
                }
                None => out.push((name, on, vec![k])),
            }
        }
    }
    Ok(out)
}
pub fn bt_devices() -> Res<Value> {
    Ok(bluetooth()?.into_iter().map(|(n, on, _)| json!({ "name": n, "on": on })).collect())
}
/// asks the headphones to come, or lets them go
pub fn bt_connect(name: &str, on: bool) -> Res<()> {
    let (_, _, all) = bluetooth()?.into_iter().find(|d| d.0 == name).ok_or("no such device")?;
    let mut last = Err("nothing to connect".to_string());
    for k in all {
        // KSPROPSETID_BtAudio: 0 connects, 1 lets go
        let p = KSIDENTIFIER { Anonymous: KSIDENTIFIER_0 { Anonymous: KSIDENTIFIER_0_0 { Set: GUID::from_u128(0x7fa06c40_b8f6_4c7e_8556_e8c33a12e54d), Id: if on { 0 } else { 1 }, Flags: 1 } } };
        let mut n = 0;
        let r = unsafe { k.KsProperty(&p, size_of::<KSIDENTIFIER>() as u32, std::ptr::null_mut(), 0, &mut n) }.map_err(err);
        if last.is_err() {
            last = r;
        }
    }
    last
}

pub fn meter() -> Res<IAudioMeterInformation> {
    on_default()
}
pub fn peak(m: &IAudioMeterInformation) -> Res<f32> {
    unsafe { m.GetPeakValue().map_err(err) }
}

pub fn outputs() -> Res<Value> {
    unsafe {
        let def = take(default()?.GetId().map_err(err)?);
        let all = enumerator()?.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).map_err(err)?;
        let mut out = Vec::new();
        for i in 0..all.GetCount().map_err(err)? {
            let d = all.Item(i).map_err(err)?;
            let id = take(d.GetId().map_err(err)?);
            let name = d.OpenPropertyStore(STGM_READ).and_then(|p| p.GetValue(&PKEY_Device_FriendlyName)).map(|v| v.to_string()).unwrap_or_default();
            out.push(json!({ "id": id, "name": name, "def": id == def }));
        }
        Ok(Value::Array(out))
    }
}
/// Windows has no public call for this: every audio switcher uses IPolicyConfig::SetDefaultEndpoint
pub fn set_default(id: &str) -> Res<()> {
    const CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const IID: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
    const SET_DEFAULT_ENDPOINT: usize = 13; // place in the interface's function table
    type SetDefault = unsafe extern "system" fn(*mut c_void, *const u16, i32) -> HRESULT;
    let id = HSTRING::from(id);
    unsafe {
        let c: IUnknown = CoCreateInstance(&CLIENT, None, CLSCTX_ALL).map_err(err)?;
        let mut p: *mut c_void = std::ptr::null_mut();
        c.query(&IID, &mut p).ok().map_err(err)?;
        let policy = IUnknown::from_raw(p); // released when done
        let table = *(policy.as_raw() as *const *const *const c_void);
        let set: SetDefault = std::mem::transmute(*table.add(SET_DEFAULT_ENDPOINT));
        for role in 0..3 {
            set(policy.as_raw(), id.as_ptr(), role).ok().map_err(err)?;
        }
    }
    Ok(())
}

fn each_session(mut f: impl FnMut(u32, &IAudioSessionControl2, &ISimpleAudioVolume) -> Res<()>) -> Res<()> {
    unsafe {
        let all = on_default::<IAudioSessionManager2>()?.GetSessionEnumerator().map_err(err)?;
        for i in 0..all.GetCount().map_err(err)? {
            let Ok(c) = all.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            let pid = c.GetProcessId().unwrap_or(0);
            if pid != 0 {
                f(pid, &c, &c.cast().map_err(err)?)?;
            }
        }
    }
    Ok(())
}
pub fn sessions() -> Res<Value> {
    let mut out: Vec<(u32, Value)> = Vec::new();
    each_session(|pid, c, v| unsafe {
        if out.iter().any(|x| x.0 == pid) {
            return Ok(());
        }
        let exe = win::exe_path(pid);
        let mut name = c.GetDisplayName().map(|p| take(p)).unwrap_or_default();
        if name.is_empty() || name.starts_with('@') {
            name = app_name(&exe);
        }
        let vol = (v.GetMasterVolume().map_err(err)? * 100.0).round_ties_even() as i64;
        out.push((pid, json!({ "pid": pid, "name": name, "exe": exe, "vol": vol, "mute": v.GetMute().map_err(err)?.as_bool() })));
        Ok(())
    })?;
    Ok(out.into_iter().map(|x| x.1).collect())
}
pub fn session_volume(pid: u32, x: f32) -> Res<()> {
    each_session(|p, _, v| if p == pid { unsafe { v.SetMasterVolume(x.clamp(0.0, 1.0), null()).map_err(err) } } else { Ok(()) })
}
pub fn session_mute(pid: u32, m: bool) -> Res<()> {
    each_session(|p, _, v| if p == pid { unsafe { v.SetMute(m, null()).map_err(err) } } else { Ok(()) })
}

/// the name an app shows ("Firefox", "Steam"), not its file name; read once per program
pub fn app_name(exe: &str) -> String {
    static NAMES: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    if exe.is_empty() {
        return String::new();
    }
    lock(&NAMES).get_or_insert_with(HashMap::new).entry(exe.to_lowercase()).or_insert_with(|| {
        let d = unsafe { description(exe) }.map(|s| s.trim().to_string()).filter(|s| !s.is_empty() && s.encode_utf16().count() <= 40);
        d.unwrap_or_else(|| std::path::Path::new(exe).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default())
    }).clone()
}
unsafe fn description(exe: &str) -> Option<String> {
    let path = win::wide(exe);
    let size = GetFileVersionInfoSizeW(path.as_ptr(), std::ptr::null_mut());
    if size == 0 {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    if GetFileVersionInfoW(path.as_ptr(), 0, size, buf.as_mut_ptr() as _) == 0 {
        return None;
    }
    let ask = |key: &str| {
        let (mut p, mut n) = (std::ptr::null_mut::<c_void>(), 0u32);
        (VerQueryValueW(buf.as_ptr() as _, win::wide(key).as_ptr(), &mut p, &mut n) != 0 && !p.is_null() && n > 0).then_some((p, n))
    };
    let mut langs = Vec::new();
    if let Some((p, _)) = ask("\\VarFileInfo\\Translation").filter(|x| x.1 >= 4) {
        let t = p as *const u16;
        langs.push(format!("{:04X}{:04X}", t.read_unaligned(), t.add(1).read_unaligned()));
    }
    langs.extend(["040904B0", "040904E4", "04090000"].map(String::from));
    langs.iter().find_map(|l| ask(&format!("\\StringFileInfo\\{l}\\FileDescription"))).map(|(p, n)| win::text(std::slice::from_raw_parts(p as *const u16, n as usize)))
}
