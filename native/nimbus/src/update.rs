//! Nimbus brings itself up to date: the file of the last release is downloaded, compared with the fingerprint GitHub gives for
//! it, and its own installer puts it in the place of the one in use
use crate::app::App;
use crate::sys::log;
use crate::*;
use serde_json::Value;
use std::path::{Path, PathBuf};
use windows::Win32::Security::Cryptography::*;

const FROM: &str = "https://github.com/Aeliok/nimbus-dock/releases/download/";

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    url: String,
    size: usize,
    sha: String,
}
/// the file to download, if the release has one that can be checked
pub fn file(release: &Value) -> Option<File> {
    let f = release["assets"].as_array()?.iter().find(|x| x["name"] == "Nimbus.zip")?;
    let url = f["browser_download_url"].as_str().filter(|u| u.starts_with(FROM))?;
    let sha = f["digest"].as_str()?.strip_prefix("sha256:").filter(|s| s.len() == 64)?;
    Some(File { url: url.into(), size: f["size"].as_u64()? as usize, sha: sha.to_lowercase() })
}
fn sha256(b: &[u8]) -> Option<String> {
    let mut out = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, b, &mut out) }.is_ok().then(|| out.iter().map(|x| format!("{x:02x}")).collect())
}
/// downloaded, checked, taken out of its archive into a folder made for it: the installer inside
fn fetch(f: &File) -> Result<PathBuf, String> {
    let b = online::bytes(&f.url)?;
    if b.len() != f.size || sha256(&b).as_ref() != Some(&f.sha) {
        return Err("the file is not the one that was published".into());
    }
    let e = |e: std::io::Error| e.to_string();
    let dir = std::env::temp_dir().join(format!("nimbus-update-{:.0}", sys::now_ms()));
    std::fs::create_dir(&dir).map_err(e)?;
    let zip = dir.join("Nimbus.zip");
    std::fs::write(&zip, b).map_err(e)?;
    let to = dir.join("new");
    std::fs::create_dir(&to).map_err(e)?;
    let tar = format!("{}\\System32\\tar.exe", sys::env("SystemRoot"));
    sys::run(&tar, &["-xf", &zip.to_string_lossy(), "-C", &to.to_string_lossy()]).ok_or("the archive could not be opened")?;
    installer(&to, 0).ok_or("no installer inside".into())
}
/// beside Nimbus.exe, at the top or one folder in
fn installer(d: &Path, deep: u32) -> Option<PathBuf> {
    let all: Vec<PathBuf> = std::fs::read_dir(d).ok()?.flatten().map(|f| f.path()).collect();
    if d.join("Nimbus.exe").exists() {
        return all.into_iter().find(|p| sys::base_low(&p.to_string_lossy()).starts_with("install") && sys::ext(&p.to_string_lossy()) == "ps1");
    }
    all.iter().filter(|p| p.is_dir() && deep == 0).find_map(|p| installer(p, 1))
}
/// the installer closes this Nimbus by itself; whatever happens to it, there is one running at the end
fn script(ps1: &Path) -> String {
    let q = |p: &str| p.replace('\'', "''");
    let dir = ps1.ancestors().find(|d| d.file_name().is_some_and(|n| n.to_string_lossy().starts_with("nimbus-update-"))).unwrap_or(ps1);
    format!("try {{ & '{}' }} catch {{ }}; Start-Process (Join-Path $env:LOCALAPPDATA 'Programs\\Nimbus\\Nimbus.exe'); Remove-Item -LiteralPath '{}' -Recurse -Force", q(&ps1.to_string_lossy()), q(&dir.to_string_lossy()))
}
pub fn go(a: &mut App, f: File) {
    if a.bench {
        return a.did(&format!("update {}", f.url));
    }
    a.set.updating = Some("Downloading\u{2026}");
    a.dirty();
    a.job(move || fetch(&f), |a, r| {
        a.set.updating = Some(match r {
            Ok(ps1) => {
                log("updating");
                sys::hidden("powershell.exe", &["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-Command", &script(&ps1)]);
                "Installing: Nimbus starts again by itself"
            }
            Err(e) => {
                log(&format!("update: {e}"));
                "Not updated: nothing has changed"
            }
        });
        a.dirty();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_a_file_that_can_be_checked() {
        let r = |url: &str, digest: Value| json!({ "assets": [{ "name": "Nimbus.zip", "size": 3, "browser_download_url": url, "digest": digest }] });
        let sha = format!("sha256:{}", sha256(b"abc").unwrap());
        assert_eq!(sha, "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert!(file(&r(&format!("{FROM}v1/Nimbus.zip"), json!(sha))).is_some());
        assert!(file(&r("https://example.com/Nimbus.zip", json!(sha))).is_none());
        assert!(file(&r(&format!("{FROM}v1/Nimbus.zip"), Value::Null)).is_none());
    }
    /// the real one, up to the installer, which isn't started
    #[test]
    #[ignore]
    fn the_last_release() {
        let r = online::json("https://api.github.com/repos/Aeliok/nimbus-dock/releases/latest").unwrap();
        let f = file(&r).unwrap();
        let p = fetch(&f).unwrap();
        println!("{} bytes, checked; {}\n{}", f.size, p.display(), script(&p));
        std::fs::remove_dir_all(p.ancestors().find(|d| d.file_name().unwrap().to_string_lossy().starts_with("nimbus-update-")).unwrap()).unwrap();
    }
}