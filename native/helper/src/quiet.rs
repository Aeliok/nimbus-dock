//! "Do not disturb" and Night light, switched from the dock
use crate::{err, Res};
use std::ffi::c_void;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::{IUnknown, IUnknown_Vtbl, Interface, GUID, HRESULT, PCWSTR, PWSTR};
use windows::Win32::System::Com::*;
use winreg::enums::*;
use winreg::{RegKey, RegValue};

// Windows' own "quiet hours" object, the one behind the bell of its notification centre
const QUIET_CLSID: GUID = GUID::from_u128(0xf53321fa_34f8_4b7f_b9a3_361877cb94cf);
const QUIET_IID: GUID = GUID::from_u128(0x6bff4732_81ec_4ffb_ae67_b6c1bc29631f);
const OFF: &str = "Microsoft.QuietHoursProfile.Unrestricted";
const ON: &str = "Microsoft.QuietHoursProfile.PriorityOnly";
#[repr(C)]
struct QuietVtbl {
    base: IUnknown_Vtbl,
    get_profile: unsafe extern "system" fn(*mut c_void, *mut PWSTR) -> HRESULT,
    set_profile: unsafe extern "system" fn(*mut c_void, PCWSTR) -> HRESULT,
}
fn quiet<T>(f: impl FnOnce(*mut c_void, &QuietVtbl) -> Res<T>) -> Res<T> {
    unsafe {
        let unk: IUnknown = CoCreateInstance(&QUIET_CLSID, None, CLSCTX_INPROC_SERVER | CLSCTX_LOCAL_SERVER).map_err(err)?;
        let mut p: *mut c_void = std::ptr::null_mut();
        unk.query(&QUIET_IID, &mut p).ok().map_err(err)?;
        let held = IUnknown::from_raw(p); // released when it goes out of scope
        let vt = &**(p as *mut *const QuietVtbl);
        let r = f(p, vt);
        drop(held);
        r
    }
}
pub fn dnd() -> Res<bool> {
    quiet(|p, vt| unsafe {
        let mut s = PWSTR::null();
        (vt.get_profile)(p, &mut s).ok().map_err(err)?;
        if s.is_null() {
            return Ok(false);
        }
        let name = s.to_string().map_err(err);
        CoTaskMemFree(Some(s.0 as *const c_void));
        Ok(name? != OFF)
    })
}
pub fn set_dnd(on: bool) -> Res<()> {
    let id = crate::win::wide(if on { ON } else { OFF });
    quiet(|p, vt| unsafe { (vt.set_profile)(p, PCWSTR(id.as_ptr())).ok().map_err(err) })
}

// Night light has no public function: its state is a small record in the registry that Windows watches. The record says
// when it was changed (in seconds) and holds an inner one, where "10 00" is there only while the light is on.
const NIGHT: &str = r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate";
const MAGIC: [u8; 4] = [0x43, 0x42, 0x01, 0x00];
fn varint(mut v: u64) -> Vec<u8> {
    let mut out = Vec::new();
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
    out
}
fn night_record(on: bool, secs: u64) -> Vec<u8> {
    let filetime = (secs + 11_644_473_600) * 10_000_000;
    let mut inner = MAGIC.to_vec();
    if on {
        inner.extend([0x10, 0x00]);
    }
    inner.extend([0xD0, 0x0A, 0x02, 0xC6, 0x14]);
    inner.extend(varint(filetime));
    inner.push(0);
    let mut out = MAGIC.to_vec();
    out.extend([0x0A, 0x02, 0x01, 0x00, 0x2A, 0x06]);
    out.extend(varint(secs));
    out.extend([0x2A, 0x2B, 0x0E, inner.len() as u8]);
    out.extend(inner);
    out.extend([0; 4]);
    out
}
fn night_on(rec: &[u8]) -> bool {
    let at = rec.windows(4).skip(4).position(|w| w == MAGIC).map(|i| i + 4);
    at.is_some_and(|i| rec.get(i + 4..i + 6) == Some(&[0x10, 0x00]))
}
fn night_key(rights: u32) -> Res<RegKey> {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(NIGHT, rights).map_err(err)
}
pub fn night() -> Res<bool> {
    Ok(night_on(&night_key(KEY_READ)?.get_raw_value("Data").map_err(err)?.bytes))
}
pub fn set_night(on: bool) -> Res<()> {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_err(err)?.as_secs();
    let bytes = night_record(on, secs);
    night_key(KEY_READ | KEY_SET_VALUE)?.set_raw_value("Data", &RegValue { bytes: bytes.into(), vtype: REG_BINARY }).map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn night_light_record_reads_back() {
        for on in [true, false] {
            let r = night_record(on, 1_798_325_725);
            assert_eq!(night_on(&r), on);
            assert_eq!(r[18], if on { 0x15 } else { 0x13 });
        }
        assert!(!night_on(&[0x43, 0x42, 1, 0, 0x0a, 2, 1, 0, 0x2a, 0x2a, 0, 0, 0]));
    }
}

#[cfg(test)]
mod live {
    // changes Windows for real, by hand only: cargo test live_ -- --ignored
    use super::*;
    #[test]
    #[ignore]
    fn live_dnd_and_night() {
        crate::com::init_sta();
        let (d, n) = (dnd().unwrap(), night().unwrap());
        println!("before: dnd {d} night {n}");
        set_dnd(!d).unwrap();
        set_night(!n).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(13));
        println!("switched: dnd {} night {}", dnd().unwrap(), night().unwrap());
        set_dnd(d).unwrap();
        set_night(n).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(1));
        println!("after: dnd {} night {}", dnd().unwrap(), night().unwrap());
    }
}