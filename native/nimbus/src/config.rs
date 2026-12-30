//! The settings: the same file and the same names as always, checked when they're read
use crate::sys::{folder, log};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    pub name: String,
    pub path: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Reminder {
    pub id: f64,
    pub text: String,
    pub at: f64,
    pub all_day: bool,
    pub done: bool,
}

macro_rules! config {
    (text { $($t:ident $tk:literal,)* } flag { $($b:ident $bk:literal,)* } list { $($l:ident $lk:literal,)* }) => {
        #[derive(Clone, Default, Debug, PartialEq)]
        pub struct Config {
            pub raw: Map<String, Value>,
            pub scale: f32,
            /// 0 to 1, for black and white and for the blurred one: each keeps its own
            pub transparency: f32,
            pub glass_transparency: f32,
            pub notif_seen: i64,
            pub pinned: Vec<Pin>,
            pub reminders: Vec<Reminder>,
            pub dismissed: Vec<i64>,
            $(pub $t: String,)* $(pub $b: bool,)* $(pub $l: Vec<String>,)*
        }
        impl Config {
            fn fill(&mut self) {
                let r = &self.raw;
                $(self.$t = r[$tk].as_str().unwrap_or("").into();)*
                $(self.$b = r[$bk].as_bool().unwrap_or(false);)*
                $(self.$l = strings(&r[$lk]);)*
            }
        }
    };
}
config! {
    text {
        layout "layout", theme "theme", blur "blur", visibility "visibility", top_visibility "topVisibility", bar_size "barSize", corners "corners", accent "accent", accent_color "accentColor",
        icon_theme "iconTheme", controls "controls", start_view "startView", wall_scroll "wallScroll", city "city", wall_folder "wallFolder",
    }
    flag {
        hide_taskbar "hideTaskbar", snap_edge "snapEdge", reserve_space "reserveSpace", island "island", osd "osd", autostart "autostart",
        nimbus_banners "nimbusBanners", multi_monitor "multiMonitor", win_keys "winKeys", alt_tab "altTab", safe_mode "safeMode", kb_hook "kbHook",
        explorer_hook "explorerHook", click_rescue "clickRescue", hdr "hdr", bar_float "barFloat", start_center "startCenter", big_covers "bigCovers",
        bar_islands "barIslands", bar_cpu "barCpu", bar_ram "barRam", bar_weather "barWeather", bar_vol "barVol", bar_title "barTitle",
    }
    list { stacks "stacks", start_pins "startPins", ics_urls "icsUrls", clip_pins "clipPins", emoji_recent "emojiRecent", }
}
fn strings(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

const CHOICES: &[(&str, &[&str])] = &[
    ("layout", &["floating", "notch", "top", "bottom"]),
    ("theme", &["nimbus", "white", "glass"]),
    ("blur", &["mica", "clear", "frost"]),
    ("visibility", &["smart", "always", "hover"]),
    ("topVisibility", &["smart", "always", "hover"]),
    ("barSize", &["thin", "normal", "tall"]),
    ("corners", &["default", "rounded", "square"]),
    ("accent", &["blue", "wallpaper", "own"]),
    ("iconTheme", &["original", "themed", "glyph", "outline"]),
    ("controls", &["icons", "original", "themed", "glyph", "outline"]),
    ("startView", &["category", "az"]),
    ("wallScroll", &["vertical", "horizontal"]),
];

fn defaults() -> Map<String, Value> {
    let env = |k: &str, or: &str| std::env::var(k).unwrap_or(or.into());
    let (la, ad) = (env("LOCALAPPDATA", ""), env("APPDATA", ""));
    let (pf, pf86) = (env("ProgramFiles", r"C:\Program Files"), env("ProgramFiles(x86)", r"C:\Program Files (x86)"));
    let pinned: Vec<Value> = [
        ("File Explorer", r"C:\Windows\explorer.exe".to_string()),
        ("Chrome", pf + r"\Google\Chrome\Application\chrome.exe"),
        ("Edge", pf86 + r"\Microsoft\Edge\Application\msedge.exe"),
        ("Spotify", ad + r"\Spotify\Spotify.exe"),
        ("VS Code", la + r"\Programs\Microsoft VS Code\Code.exe"),
    ]
    .into_iter()
    .filter(|(_, p)| Path::new(p).exists())
    .map(|(n, p)| json!({ "name": n, "path": p }))
    .collect();
    let v = json!({
        "layout": "floating", "theme": "nimbus", "blur": "mica", "transparency": 0.0, "glassTransparency": 0.5, "visibility": "smart", "topVisibility": "always", "barSize": "normal", "barFloat": false, "barIslands": false, "barCpu": false, "barRam": false, "barWeather": false, "barVol": false, "barTitle": false, "startCenter": false, "bigCovers": false, "corners": "default", "scale": 1, "accent": "blue", "accentColor": "#8b6cff", "accentPicked": false,
        "iconTheme": "original", "controls": "icons", "startView": "category", "wallScroll": "vertical",
        "hideTaskbar": true, "snapEdge": false, "reserveSpace": false, "island": true, "osd": true, "autostart": true, "nimbusBanners": true, "multiMonitor": true,
        "winKeys": true, "altTab": true, "safeMode": false, "kbHook": true, "explorerHook": true, "clickRescue": true, "hdr": true,
        "city": "", "wallFolder": folder("Pictures"), "notifSeen": 0, "startUsage": {}, "startCats": {},
        "pinned": pinned, "stacks": [], "reminders": [], "dismissedNotifs": [], "startPins": [], "icsUrls": [], "clipPins": [], "emojiRecent": [],
    });
    match v {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}

impl Config {
    /// whatever the file holds (edited by hand, an old backup, another program's), the rest of Nimbus finds every setting
    /// there and of the right kind: it never has to check
    pub fn checked(saved: Map<String, Value>) -> Config {
        let def = defaults();
        let mut raw = saved;
        // the looks of before 0.9.1 that are gone become the nearest of those there are
        if raw.get("theme").is_some_and(|t| t == "glasslight") {
            raw.insert("theme".into(), json!("white"));
        }
        if raw.remove("material").is_some_and(|m| m == "smoked") && !raw.contains_key("transparency") {
            raw.insert("transparency".into(), json!(0.4));
        }
        for (k, d) in &def {
            if raw.get(k).is_none_or(|v| std::mem::discriminant(v) != std::mem::discriminant(d)) {
                raw.insert(k.clone(), d.clone());
            }
        }
        for (k, all) in CHOICES {
            if !raw[*k].as_str().is_some_and(|v| all.contains(&v)) {
                raw.insert(k.to_string(), def[*k].clone());
            }
        }
        // buttons that followed the icons: now each has its own choice
        if raw["controls"] == "icons" {
            raw.insert("controls".into(), raw["iconTheme"].clone());
        }
        raw.remove("barColor");
        raw.remove("tintGround");
        if !raw["accentColor"].as_str().is_some_and(|c| crate::color::C::hex(c).is_some()) {
            raw.insert("accentColor".into(), def["accentColor"].clone());
        }
        if !raw["scale"].as_f64().is_some_and(|s| (0.75..=2.0).contains(&s)) {
            raw.insert("scale".into(), json!(1));
        }
        for k in ["transparency", "glassTransparency"] {
            let v = raw[k].as_f64().unwrap_or(0.0).clamp(0.0, 1.0);
            raw.insert(k.into(), json!(v));
        }
        let mut c = Config { raw, ..Default::default() };
        c.fill();
        let list = |k: &str| c.raw[k].as_array().cloned().unwrap_or_default();
        c.pinned = list("pinned")
            .iter()
            .filter_map(|p| {
                let path = p["path"].as_str()?.to_string();
                let name = p["name"].as_str().filter(|n| !n.is_empty()).map_or_else(|| crate::sys::base(&path).to_string(), String::from);
                Some(Pin { name, path })
            })
            .collect();
        c.reminders = list("reminders")
            .iter()
            .filter_map(|r| {
                Some(Reminder {
                    id: r["id"].as_f64().unwrap_or(0.0),
                    text: r["text"].as_str().unwrap_or("").into(),
                    at: r["at"].as_f64()?,
                    all_day: r["allDay"].as_bool().unwrap_or(false),
                    done: r["done"].as_bool().unwrap_or(false),
                })
            })
            .collect();
        c.dismissed = list("dismissedNotifs").iter().filter_map(|v| v.as_f64().map(|x| x as i64)).collect();
        let num = |k: &str| c.raw[k].as_f64().unwrap_or(1.0) as f32;
        (c.scale, c.transparency, c.glass_transparency) = (num("scale"), num("transparency"), num("glassTransparency"));
        c.notif_seen = c.raw["notifSeen"].as_f64().unwrap_or(0.0) as i64;
        c
    }
    pub fn uses(&self, on: bool) -> bool {
        on && !self.safe_mode
    }
    pub fn notch(&self) -> bool {
        self.layout == "notch"
    }
    /// the bar as wide as the screen, at its top or at its bottom
    pub fn full(&self) -> bool {
        self.top() || self.layout == "bottom"
    }
    /// the wide bar: its height, and that of the apps in it
    pub fn thick(&self) -> (f32, f32) {
        match self.bar_size.as_str() {
            "thin" => (28.0, 18.0),
            "tall" => (48.0, 32.0),
            _ => (38.0, 24.0),
        }
    }
    /// everything opens downwards
    pub fn top(&self) -> bool {
        self.layout == "top"
    }
    /// when the dock is in sight. The bar as wide as the screen has its own choice: always there, unless told otherwise
    pub fn shows(&self) -> &str {
        if self.full() { &self.top_visibility } else { &self.visibility }
    }
    /// a band of the screen kept free for it: without one the bar at the top would lie on the titles of maximized windows
    pub fn reserves(&self) -> bool {
        self.shows() == "always" && (self.top() || ((self.full() || (self.reserve_space && !self.notch())) && self.uses(self.hide_taskbar)))
    }
    /// how many times an app was opened from Start
    pub fn usage(&self, id: &str) -> f64 {
        self.raw["startUsage"][id]["n"].as_f64().unwrap_or(0.0)
    }
    pub fn category(&self, id: &str) -> Option<&str> {
        self.raw["startCats"][id].as_str()
    }

    pub fn load(dir: &Path) -> Config {
        let (file, bak) = (dir.join("config.json"), dir.join("config.bak.json"));
        // an editor may have put its mark at the beginning
        let plain = |b: Vec<u8>| b.strip_prefix(b"\xEF\xBB\xBF").map(<[u8]>::to_vec).unwrap_or(b);
        let read = |p: &PathBuf| match serde_json::from_slice::<Value>(&plain(std::fs::read(p).map_err(|e| e.to_string())?)) {
            Ok(Value::Object(m)) => Ok(m),
            Ok(_) => Err("not a settings file".to_string()),
            Err(e) => Err(e.to_string()),
        };
        if !file.exists() {
            return Config::checked(Map::new()); // first run
        }
        match read(&file) {
            Ok(m) => {
                let _ = std::fs::copy(&file, &bak);
                return Config::checked(m);
            }
            Err(e) => log(&format!("settings unreadable: {e}")),
        }
        let _ = std::fs::copy(&file, dir.join("config.damaged.json"));
        Config::checked(match read(&bak) {
            Ok(m) => {
                log("settings restored from the backup");
                m
            }
            Err(e) => {
                log(&format!("no usable settings backup: {e}"));
                Map::new()
            }
        })
    }
    /// written to a separate file, flushed to disk, then swapped in: an interrupted save never leaves half a settings file
    pub fn save(&self, dir: &Path) -> bool {
        let go = || -> std::io::Result<()> {
            use std::io::Write;
            std::fs::create_dir_all(dir)?;
            let (file, tmp) = (dir.join("config.json"), dir.join("config.json.tmp"));
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(serde_json::to_string_pretty(&self.raw)?.as_bytes())?;
            f.sync_all()?;
            drop(f);
            let mut n = 0;
            loop {
                match std::fs::rename(&tmp, &file) {
                    Err(_) if n < 4 => {
                        n += 1; // an antivirus may hold the file for an instant
                        std::thread::sleep(std::time::Duration::from_millis(15));
                    }
                    r => return r,
                }
            }
        };
        go().map_err(|e| log(&format!("settings not saved: {e}"))).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn whatever_the_file_holds() {
        let m = |v: Value| v.as_object().unwrap().clone();
        let c = Config::checked(m(json!({ "layout": "circle", "scale": 9, "stacks": ["a", 3], "pinned": [{ "path": "C:\\x\\y.exe" }, 5], "island": "yes", "mine": 1 })));
        assert_eq!((c.layout.as_str(), c.scale, c.stacks.len(), c.island), ("floating", 1.0, 1, true));
        assert_eq!(c.pinned, vec![Pin { name: "y.exe".into(), path: "C:\\x\\y.exe".into() }]);
        assert_eq!(c.raw["mine"], 1);
    }
    #[test]
    fn each_shape_has_its_own_way_to_show() {
        let c = |l: &str| Config::checked(json!({ "layout": l, "visibility": "smart", "reserveSpace": true }).as_object().unwrap().clone());
        assert!(c("top").reserves() && c("top").shows() == "always");
        assert!(c("bottom").reserves() && c("bottom").full() && !c("bottom").top());
        assert!(!c("floating").reserves() && c("floating").shows() == "smart" && !c("notch").reserves());
    }
    #[test]
    fn old_looks_become_the_new_ones() {
        let c = |v: Value| Config::checked(v.as_object().unwrap().clone());
        let old = c(json!({ "iconTheme": "themed", "controls": "icons", "tintGround": true, "barColor": true }));
        assert!(old.controls == "themed" && old.raw.get("tintGround").is_none() && old.raw.get("barColor").is_none());
        let light = c(json!({ "theme": "glasslight", "material": "album" }));
        assert_eq!((light.theme.as_str(), light.transparency, light.raw.get("material")), ("white", 0.0, None));
        assert_eq!(c(json!({ "theme": "nimbus", "material": "smoked" })).transparency, 0.4);
        assert_eq!(c(json!({ "transparency": 7, "blur": "x" })).transparency, 1.0);
        assert_eq!((c(json!({})).blur, c(json!({ "theme": "glass" })).theme), ("mica".into(), "glass".into()));
    }
    #[test]
    fn saved_and_read_again() {
        let d = std::env::temp_dir().join(format!("nimbus-cfg-{}", std::process::id()));
        let c = Config::checked(json!({ "scale": 1.25, "layout": "notch" }).as_object().unwrap().clone());
        assert!(c.save(&d));
        assert_eq!(Config::load(&d), c);
        std::fs::write(d.join("config.json"), "{ broken").unwrap();
        assert_eq!(Config::load(&d), c, "from the backup");
        std::fs::remove_dir_all(d).unwrap();
    }
}
