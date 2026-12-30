//! For screen readers and for the keyboard: what is on each window of Nimbus, by name. Windows asks for it while messages are
//! being handled, so it gets a copy made after each frame, and what it wants pressed is pressed by the loop.
#![allow(non_upper_case_globals)] // Windows' own names
use crate::app::{App, Kind};
use crate::gfx::*;
use crate::ui::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::*;
use windows::Win32::UI::Accessibility::*;

/// one thing with a name: a text, a button, a switch, a slider
#[derive(Clone, Debug)]
pub struct Node {
    pub id: u64,
    pub name: String,
    pub rect: R,
    pub on: Option<bool>,
    pub press: bool,
    slides: bool,
    /// the list it is in, which part of it is in sight, whether it goes up and down
    pub list: Option<(String, R, bool)>,
}
/// what a symbol means, for the buttons that have nothing else
fn says(icon: &str) -> &str {
    match icon {
        "x" => "Close",
        "left" => "Back",
        "right" => "More",
        "prev" => "Previous",
        "play" => "Play",
        "pause" => "Pause",
        "next" => "Next",
        "shuffle" => "Shuffle",
        "repeat" => "Repeat",
        "vol" => "Volume",
        "mute" => "Volume off",
        "sun" => "Brightness",
        "mic" => "Microphone",
        "micoff" => "Microphone off",
        "snapl" => "Left half",
        "snapr" => "Right half",
        "snapmax" => "Maximize",
        "snapnext" => "Next monitor",
        "plus" => "Add",
        "reset" => "Reset",
        "expand" => "Expand",
        "bell" => "Notifications",
        "search" => "Search",
        "wifi" => "Wi-Fi",
        "bt" => "Bluetooth",
        "moon" => "Dark mode",
        "sliders" => "Controls",
        "power" => "Power",
        "monitor" => "Display",
        "settings" => "Settings",
        "restart" => "Restart",
        "lock" => "Lock",
        "logout" => "Sign out",
        "up" => "Tray icons",
        "music" => "Music",
        k => k,
    }
}
fn first_icon(e: &El) -> Option<&str> {
    if let Body::Icon(n, _) = &e.body {
        return Some(n);
    }
    e.kids.iter().find_map(first_icon)
}
/// everything with a name, in the order it is drawn
pub fn nodes(tree: &El) -> Vec<Node> {
    fn walk(e: &El, id: u64, inside: bool, list: &Option<(String, R, bool)>, out: &mut Vec<Node>) {
        if e.off || e.inert || e.opacity <= 0.01 {
            return;
        }
        let mine = match (e.scroll, &e.key) {
            (Some(down), Some(k)) => Some((k.clone(), e.rect, down)),
            _ => list.clone(),
        };
        let press = e.click.is_some();
        let slides = e.drag.is_some() && !press;
        if press || slides {
            let words = e.words().join(" ");
            let name = e.label.clone().or((!words.trim().is_empty()).then_some(words)).or_else(|| first_icon(e).map(|i| says(i).to_string())).or_else(|| Some(says(e.key.as_deref()?.rsplit(':').next()?).to_string()));
            if let Some(name) = name {
                out.push(Node { id, name, rect: e.rect, on: e.on, press, slides, list: list.clone() });
            }
        } else if let (Body::Text(s, _), false) = (&e.body, inside) {
            if !s.trim().is_empty() {
                out.push(Node { id, name: s.clone(), rect: e.rect, on: None, press: false, slides: false, list: list.clone() });
            }
        }
        for (j, k) in e.kids.iter().enumerate() {
            walk(k, k.id(id, j), inside || press || slides, &mine, out);
        }
    }
    let mut v = Vec::new();
    walk(tree, 1, false, &None, &mut v);
    v
}
fn by_id(e: &El, id: u64, want: u64) -> Option<&El> {
    if id == want {
        return Some(e);
    }
    e.kids.iter().enumerate().find_map(|(j, k)| by_id(k, k.id(id, j), want))
}
pub fn rect_of(tree: &El, id: u64) -> Option<R> {
    by_id(tree, 1, id).map(|e| e.rect)
}

// ---------------------------------------------------------------- the keyboard
/// Tab goes from one button to the next, a list follows
pub fn tab(a: &mut App, i: usize, back: bool) {
    let Some(tree) = a.wins[i].tree.clone() else { return };
    let all: Vec<Node> = nodes(&tree).into_iter().filter(|n| n.press && n.rect.w > 0.0).collect();
    if all.is_empty() {
        return;
    }
    let n = all.len();
    let at = a.panel.tabbed.and_then(|id| all.iter().position(|x| x.id == id));
    let to = match (at, back) {
        (Some(p), false) => (p + 1) % n,
        (Some(p), true) => (p + n - 1) % n,
        (None, false) => 0,
        (None, true) => n - 1,
    };
    let x = &all[to];
    if let Some((k, r, down)) = &x.list {
        let (lo, hi) = if *down { (x.rect.y - r.y, x.rect.bottom() - r.bottom()) } else { (x.rect.x - r.x, x.rect.right() - r.right()) };
        if lo < 0.0 || hi > 0.0 {
            a.wins[i].ui.scroll_by(k, if lo < 0.0 { lo - 8.0 } else { hi + 8.0 });
        }
    }
    a.panel.tabbed = Some(x.id);
    let h = a.wins[i].inp.0 as isize;
    FOCUS.set((h, x.id));
    if ASKED.get() {
        keep(a, i);
        unsafe {
            let p: IRawElementProviderSimple = At { hwnd: h, id: x.id }.into();
            let _ = UiaRaiseAutomationEvent(&p, UIA_AutomationFocusChangedEventId);
        }
    }
    a.dirty_win(i);
}
/// presses it as the mouse would
pub fn press(a: &mut App, i: usize, id: u64) {
    let Some(tree) = a.wins[i].tree.clone() else { return };
    let Some((r, f)) = by_id(&tree, 1, id).and_then(|e| Some((e.rect, e.click.clone()?))) else { return };
    let (x, y) = r.mid();
    f(a, &Ev { win: i, rect: r, x, y, phase: Phase::Up, delta: 0.0, shift: false, ctrl: false });
    a.dirty_win(i);
}

// ---------------------------------------------------------------- what Windows sees
struct Seen {
    name: &'static str,
    all: Vec<(Node, UiaRect)>,
    at: f64,
}
thread_local! {
    static SEEN: RefCell<HashMap<isize, Seen>> = RefCell::new(HashMap::new());
    /// something reads the screen: until then none of this costs anything
    static ASKED: Cell<bool> = const { Cell::new(false) };
    static NEW: Cell<bool> = const { Cell::new(false) };
    static FOCUS: Cell<(isize, u64)> = const { Cell::new((0, 0)) };
}
/// asked for the first time since the last look?
pub fn just_asked() -> bool {
    NEW.replace(false)
}
/// after a frame
pub fn keep(a: &App, i: usize) {
    if !ASKED.get() {
        return;
    }
    let w = &a.wins[i];
    let (h, now) = (w.inp.0 as isize, a.now());
    let Some(tree) = &w.tree else { return };
    let old = SEEN.with_borrow(|s| s.get(&h).map(|s| s.at));
    if w.ui.moving.get() && old.is_some_and(|t| now - t < 300.0) {
        return;
    }
    let name = match w.kind {
        Kind::Dock => "Nimbus dock",
        Kind::Pop => "Nimbus menu",
        Kind::Toast => "Nimbus notifications",
        Kind::Switch => "Nimbus windows",
        Kind::Osd => "Nimbus volume",
    };
    let px = |r: R| UiaRect { left: w.at[0] as f64 + (r.x * w.z) as f64, top: w.at[1] as f64 + (r.y * w.z) as f64, width: (r.w * w.z) as f64, height: (r.h * w.z) as f64 };
    let all: Vec<_> = nodes(tree).into_iter().map(|n| { let r = px(n.rect); (n, r) }).collect();
    let ids = |v: &[(Node, UiaRect)]| v.iter().map(|n| n.0.id).collect::<Vec<_>>();
    let changed = SEEN.with_borrow_mut(|s| {
        let new = ids(&all);
        s.insert(h, Seen { name, all, at: now }).is_none_or(|o| ids(&o.all) != new)
    });
    if changed {
        unsafe {
            let p: IRawElementProviderSimple = At { hwnd: h, id: 0 }.into();
            let _ = UiaRaiseStructureChangedEvent(&p, StructureChangeType_ChildrenInvalidated, std::ptr::null_mut(), 0);
        }
    }
}
/// read aloud: the volume, a notification
pub fn say(a: &App, what: &str) {
    if !ASKED.get() {
        return;
    }
    unsafe {
        let p: IRawElementProviderSimple = At { hwnd: a.wins[a.main_win()].inp.0 as isize, id: 0 }.into();
        let _ = UiaRaiseNotificationEvent(&p, NotificationKind_Other, NotificationProcessing_MostRecent, &BSTR::from(what), &BSTR::from("nimbus"));
    }
}
/// the answer to WM_GETOBJECT
pub fn object(h: HWND, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if l.0 as i32 != UiaRootObjectId {
        return None;
    }
    if !ASKED.replace(true) {
        NEW.set(true);
    }
    let p: IRawElementProviderSimple = At { hwnd: h.0 as isize, id: 0 }.into();
    Some(unsafe { UiaReturnRawElementProvider(h, w, l, &p) })
}

/// one element of one window; 0 is the window itself
#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot, IInvokeProvider, IToggleProvider)]
struct At {
    hwnd: isize,
    id: u64,
}
fn none<T>() -> Result<T> {
    Err(Error::empty())
}
fn gone() -> Error {
    Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
}
impl At {
    fn node(&self) -> Result<(Node, UiaRect)> {
        SEEN.with_borrow(|s| s.get(&self.hwnd)?.all.iter().find(|n| n.0.id == self.id).cloned()).ok_or_else(gone)
    }
    fn to<T: From<At>>(&self, id: Option<u64>) -> Result<T> {
        match id {
            Some(id) => Ok(At { hwnd: self.hwnd, id }.into()),
            None => none(),
        }
    }
    fn go(&self) -> Result<()> {
        crate::app::press_later(self.hwnd, self.id);
        Ok(())
    }
}
impl IRawElementProviderSimple_Impl for At_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }
    fn GetPatternProvider(&self, p: UIA_PATTERN_ID) -> Result<IUnknown> {
        if self.id == 0 {
            return none();
        }
        let n = self.node()?.0;
        if (p == UIA_InvokePatternId && n.press && n.on.is_none()) || (p == UIA_TogglePatternId && n.on.is_some()) {
            return Ok(self.to_interface());
        }
        none()
    }
    fn GetPropertyValue(&self, p: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let text = |s: &str| VARIANT::from(BSTR::from(s));
        if self.id == 0 {
            return Ok(match p {
                UIA_NamePropertyId => text(SEEN.with_borrow(|s| s.get(&self.hwnd).map_or("Nimbus", |s| s.name))),
                UIA_ControlTypePropertyId => VARIANT::from(UIA_ToolBarControlTypeId.0),
                _ => VARIANT::default(),
            });
        }
        let (n, r) = self.node()?;
        let kind = if n.on.is_some() { UIA_CheckBoxControlTypeId } else if n.press { UIA_ButtonControlTypeId } else if n.slides { UIA_SliderControlTypeId } else { UIA_TextControlTypeId };
        Ok(match p {
            UIA_NamePropertyId => text(&n.name),
            UIA_ControlTypePropertyId => VARIANT::from(kind.0),
            UIA_IsEnabledPropertyId | UIA_IsContentElementPropertyId | UIA_IsControlElementPropertyId => VARIANT::from(true),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(n.press),
            UIA_HasKeyboardFocusPropertyId => VARIANT::from(FOCUS.get() == (self.hwnd, self.id)),
            UIA_IsOffscreenPropertyId => VARIANT::from(r.width <= 0.0 || n.list.as_ref().is_some_and(|(_, l, _)| n.rect.bottom() <= l.y || n.rect.y >= l.bottom() || n.rect.right() <= l.x || n.rect.x >= l.right())),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        if self.id == 0 { unsafe { UiaHostProviderFromHwnd(HWND(self.hwnd as _)) } } else { none() }
    }
}
impl IRawElementProviderFragment_Impl for At_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let ids: Vec<u64> = SEEN.with_borrow(|s| s.get(&self.hwnd).map(|s| s.all.iter().map(|n| n.0.id).collect()).unwrap_or_default());
        if self.id == 0 {
            return self.to(if d == NavigateDirection_FirstChild { ids.first().copied() } else if d == NavigateDirection_LastChild { ids.last().copied() } else { None });
        }
        let at = ids.iter().position(|x| *x == self.id).ok_or_else(gone)?;
        self.to(if d == NavigateDirection_Parent {
            Some(0)
        } else if d == NavigateDirection_NextSibling {
            ids.get(at + 1).copied()
        } else if d == NavigateDirection_PreviousSibling {
            at.checked_sub(1).map(|n| ids[n])
        } else {
            None
        })
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        if self.id == 0 {
            return none();
        }
        unsafe {
            let a = SafeArrayCreateVector(VT_I4, 0, 3);
            for (n, v) in [UiaAppendRuntimeId as i32, self.id as i32, (self.id >> 32) as i32].iter().enumerate() {
                SafeArrayPutElement(a, &(n as i32), (v as *const i32).cast())?;
            }
            Ok(a)
        }
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        if self.id == 0 { Ok(UiaRect::default()) } else { Ok(self.node()?.1) }
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        none()
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        self.to(Some(0))
    }
}
impl IRawElementProviderFragmentRoot_Impl for At_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let on = |r: &UiaRect| x >= r.left && x < r.left + r.width && y >= r.top && y < r.top + r.height;
        let id = SEEN.with_borrow(|s| s.get(&self.hwnd)?.all.iter().rev().find(|n| on(&n.1)).map(|n| n.0.id));
        self.to(Some(id.unwrap_or(0)))
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        let (h, id) = FOCUS.get();
        self.to(Some(id).filter(|_| h == self.hwnd && id != 0))
    }
}
impl IInvokeProvider_Impl for At_Impl {
    fn Invoke(&self) -> Result<()> {
        self.go()
    }
}
impl IToggleProvider_Impl for At_Impl {
    fn Toggle(&self) -> Result<()> {
        self.go()
    }
    fn ToggleState(&self) -> Result<ToggleState> {
        Ok(if self.node()?.0.on == Some(true) { ToggleState_On } else { ToggleState_Off })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_of_things() {
        let e = col(vec![
            text("Title"),
            row(vec![ico("wifi", 1.0), text("Wi-Fi"), text("On"), row(vec![ico("right", 1.0)]).key("more:wifi").click(|_, _| {})]).key("t").click(|_, _| {}),
            row(vec![ico("x", 1.0)]).click(|_, _| {}),
            row(vec![text("gone")]).inert(true),
            draw(|_, _, _, _| {}).named("Pages").click(|_, _| {}).state(true),
        ]);
        let v = nodes(&e);
        assert_eq!(v.iter().map(|n| (n.name.as_str(), n.press)).collect::<Vec<_>>(), [("Title", false), ("Wi-Fi On", true), ("More", true), ("Close", true), ("Pages", true)]);
        assert_eq!(v[4].on, Some(true));
        assert!(by_id(&e, 1, v[2].id).is_some_and(|e| e.key.as_deref() == Some("more:wifi")));
    }
}