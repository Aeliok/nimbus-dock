//! Nimbus — a dock for Windows
#![windows_subsystem = "windows"]
#![allow(clippy::too_many_arguments)]
#![recursion_limit = "256"] // the list of settings in config.rs is one long json!

mod app;
mod bar;
mod bench;
mod calc;
mod calendar;
mod card;
mod cats;
mod clips;
mod color;
mod config;
mod covers;
mod controls;
mod dock;
mod drop;
mod fade;
mod gfx;
mod hdr;
mod home;
mod icons;
mod icons_circum;
mod icons_data;
mod images;
mod island;
mod kit;
mod liquid;
mod look;
mod media;
mod monitor;
mod notes;
mod online;
mod osd;
mod panel;
mod pop;
mod power;
mod samples;
mod settings;
mod shell;
mod start;
mod startup;
mod svg;
mod switch;
mod sys;
mod sysctl;
mod theme;
mod toast;
mod ui;
mod uia;
mod update;
mod walls;
mod weather;
mod work;

use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let after = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = OleInitialize(None);
    }
    let bench = after("--bench");
    // on screen next to the dock already in use, on settings of its own and without touching Windows: to try it out
    let beside = after("--beside");
    let dir = bench.clone().or(beside.clone()).map_or_else(|| std::path::PathBuf::from(sys::env("APPDATA")).join("Nimbus"), Into::into);
    if bench.is_none() && beside.is_none() {
        unsafe {
            // one Nimbus at a time
            let has = |k: &str| args.iter().any(|a| a == k);
            let mut tries = if has("--wait") { 100 } else { 0 }; // started again by itself: the old one is still closing
            loop {
                let m = CreateMutexW(None, false, w!("Local\\NimbusDockNative"));
                if GetLastError() != ERROR_ALREADY_EXISTS {
                    break;
                }
                if tries == 0 {
                    return startup::tell_other(has("--quit"));
                }
                tries -= 1;
                if let Ok(m) = m {
                    let _ = CloseHandle(m);
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            if has("--quit") {
                return;
            }
        }
    }
    sys::log_to(&dir);
    sys::log(&format!("Nimbus {} started", env!("CARGO_PKG_VERSION")));
    if args.iter().any(|a| a == "--restarted") {
        sys::log("started again after it stopped working");
    }
    // at sign-in the graphics driver may still be loading
    let mut tries = 0;
    let mut a = loop {
        match app::App::new(dir.clone(), bench.is_some()) {
            Ok(a) => break a,
            Err(e) if tries < 20 => {
                sys::log(&format!("could not start yet: {e}"));
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(1000));
            }
            Err(e) => return sys::log(&format!("could not start: {e}")),
        }
    };
    a.work.helper_exe = after("--helper").map_or_else(|| std::env::current_exe().unwrap_or_default().with_file_name("NimbusHelper.exe"), Into::into);
    a.lift = after("--lift").and_then(|v| v.parse().ok()).unwrap_or(0);
    if bench.is_some() || beside.is_some() {
        a.work.helper_args = vec!["--beside".into()];
        if bench.is_some() || args.iter().any(|a| a == "--listen") {
            bench::listen(a.work.post.clone());
        }
    }
    dock::start(&mut a);
    a.run();
    a.work.stop_helper();
    sys::log("closed");
}
