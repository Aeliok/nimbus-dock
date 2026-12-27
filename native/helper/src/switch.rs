//! Alt+Tab: the keys are caught here and Nimbus is told at once; the windows and the choice are Nimbus's.
use crate::{event, lock, win};
use serde_json::json;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

pub static ON: AtomicBool = AtomicBool::new(false);
static OPEN: Mutex<Keys> = Mutex::new(Keys { open: false });
static SAY: OnceLock<Sender<&'static str>> = OnceLock::new();

#[derive(Debug, PartialEq, Clone, Copy)]
enum Act {
    /// not ours
    Pass,
    Swallow,
    Say(&'static str),
    /// Windows gets the key as well: Alt going back up
    End,
}
/// what is held besides the key itself
#[derive(Clone, Copy, Default)]
struct Mods {
    alt: bool,
    shift: bool,
    /// Ctrl or the Windows key: those combinations are Windows' own
    other: bool,
}
struct Keys {
    open: bool,
}
impl Keys {
    fn press(&mut self, vk: u32, down: bool, m: Mods) -> Act {
        if !self.open {
            if vk == 0x09 && down && m.alt && !m.other {
                self.open = true;
                return Act::Say(if m.shift { "prev" } else { "next" });
            }
            return Act::Pass;
        }
        let alt = matches!(vk, 0x12 | 0xA4 | 0xA5);
        if alt && !down {
            self.open = false;
            return Act::End;
        }
        // keys going up always reach the app: one held since before would stay down for it. The other modifiers too
        if !down || alt || matches!(vk, 0x10 | 0x11 | 0x5B | 0x5C | 0xA0..=0xA3 | 0xE8) {
            return Act::Pass;
        }
        match vk {
            0x09 => Act::Say(if m.shift { "prev" } else { "next" }),
            0x25 => Act::Say("left"),
            0x26 => Act::Say("up"),
            0x27 => Act::Say("right"),
            0x28 => Act::Say("down"),
            0x2E => Act::Say("close"),
            0x0D | 0x20 => {
                self.open = false;
                Act::Say("end")
            }
            0x1B => {
                self.open = false;
                Act::Say("cancel")
            }
            _ => Act::Swallow,
        }
    }
}
fn held(vk: i32) -> bool {
    unsafe { GetAsyncKeyState(vk) as u16 & 0x8000 != 0 }
}
fn say(what: &'static str) {
    if let Some(tx) = SAY.get() {
        let _ = tx.send(what);
    }
}
/// from the keyboard hook, which must answer at once. true: Windows doesn't get the key
pub fn key(vk: u32, down: bool, alt: bool) -> bool {
    let m = Mods { alt, shift: held(0x10), other: held(0x11) || held(0x5B) || held(0x5C) };
    let (fresh, act) = {
        let mut k = lock(&OPEN);
        let was = k.open;
        let act = k.press(vk, down, m);
        (!was && k.open, act)
    };
    if fresh {
        win::tap(0xE8); // Alt wasn't pressed alone: the app in front doesn't open its menus
    }
    match act {
        Act::Pass => return false,
        Act::Swallow => {}
        Act::Say(w) => say(w),
        Act::End => {
            say("end");
            return false;
        }
    }
    true
}
/// the choice was made with the mouse, or can't be made any more
pub fn done() {
    lock(&OPEN).open = false;
}
/// the screen was locked, or Windows asked for permission
pub fn give_up() {
    if std::mem::take(&mut lock(&OPEN).open) {
        say("cancel");
    }
}
pub fn start() {
    let (tx, rx) = channel();
    let _ = SAY.set(tx);
    std::thread::spawn(move || {
        let mut open = false;
        loop {
            // Alt can go up where the hook doesn't see it: in a program running as administrator
            let wait = if open { Duration::from_millis(60) } else { Duration::from_secs(3600) };
            match rx.recv_timeout(wait) {
                Ok(w) => {
                    if !open {
                        if matches!(w, "end" | "cancel") {
                            continue;
                        }
                        // the windows as they are right now
                        win::track();
                        event("windows", win::list());
                    }
                    open = !matches!(w, "end" | "cancel");
                    event("switch", json!(w));
                }
                Err(RecvTimeoutError::Timeout) => {
                    if open && !held(0x12) {
                        done();
                        open = false;
                        event("switch", json!("end"));
                    } else if open && !lock(&OPEN).open {
                        open = false;
                    }
                }
                Err(_) => return,
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    const ALT: Mods = Mods { alt: true, shift: false, other: false };
    fn play(keys: &[(u32, bool, Mods)]) -> Vec<Act> {
        let mut k = Keys { open: false };
        keys.iter().map(|&(vk, down, m)| k.press(vk, down, m)).collect()
    }
    #[test]
    fn alt_tab_goes_on_and_ends_with_alt() {
        let back = Mods { shift: true, ..ALT };
        let v = play(&[(0xA4, true, ALT), (0x09, true, ALT), (0x09, false, ALT), (0x09, true, ALT), (0xA0, true, back), (0x09, true, back), (0xA4, false, back), (0x09, true, Mods::default())]);
        assert_eq!(v, [Act::Pass, Act::Say("next"), Act::Pass, Act::Say("next"), Act::Pass, Act::Say("prev"), Act::End, Act::Pass]);
    }
    #[test]
    fn typing_and_windows_own_combinations_are_left_alone() {
        let ctrl = Mods { other: true, ..ALT };
        assert_eq!(play(&[(0x09, true, Mods::default()), (0x09, true, ctrl), (0x1B, true, ALT), (0x25, true, ALT), (0xA4, false, ALT)]), [Act::Pass; 5]);
    }
    #[test]
    fn escape_leaves_everything_as_it_was() {
        let v = play(&[(0x09, true, ALT), (0x27, true, ALT), (0x41, true, ALT), (0x1B, true, ALT), (0x1B, false, ALT), (0xA4, false, ALT)]);
        assert_eq!(v, [Act::Say("next"), Act::Say("right"), Act::Swallow, Act::Say("cancel"), Act::Pass, Act::Pass]);
    }
}