//! The dock's state, its windows and the loop that keeps them going.
//! Each window is really two: one that draws and lets every click through, and an invisible one on top that follows the
//! visible shape and takes the mouse, the keyboard and what is dropped. Windows' messages only queue up: they are handled
//! one at a time by the loop, so nothing ever runs inside something else.
use crate::color::*;
use crate::config::Config;
use crate::gfx::*;
use crate::sys::log;
use crate::theme::Theme;
use crate::ui::*;
use crate::work::*;
use crate::*;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Dock,
    Pop,
    Toast,
    Switch,
}
type HoverAct = Rc<dyn Fn(&mut App, &Ev, bool)>;
/// what a pressed button is holding
struct Held {
    id: u64,
    rect: R,
    click: Option<Act>,
    drag: Option<Act>,
}
pub struct Win {
    pub kind: Kind,
    /// which screen it is on
    pub screen: usize,
    pub vis: HWND,
    pub inp: HWND,
    surf: Option<Surface>,
    pub ui: Rc<Ui>,
    pub tree: Option<Rc<El>>,
    /// place of the drawing window, in real pixels
    pub at: [i32; 4],
    pub z: f32,
    /// the part that takes the mouse, in layout units
    pub hot: R,
    /// a second place that takes the mouse
    pub band: R,
    hot_px: [i32; 8],
    cut: bool,
    pub shown: bool,
    dirty: bool,
    ready: bool,
    pub mouse: Option<(f32, f32)>,
    hovering: Vec<(u64, R, HoverAct)>,
    held: Option<Held>,
    /// the last frame, when it goes to memory instead of the screen
    pub last: Option<Pic>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub r: [i32; 4], // left, top, right, bottom
    pub scale: f32,
    /// frames a second
    pub hz: u32,
    pub primary: bool,
    /// HDR is on: how bright white is there (1: 80 nits)
    pub hdr: Option<f32>,
    name: String,
}

pub struct App {
    pub cfg: Config,
    pub dir: PathBuf,
    pub g: Rc<Gfx>,
    pub theme: Theme,
    pub ptheme: Theme,
    pub seed: C,
    pub base_l: Option<f32>,
    pub work: Work,
    pub sending: HashMap<String, Option<(String, Value)>>,
    pub wins: Vec<Win>,
    pub screens: Vec<Screen>,
    /// frames go to memory, commands come from standard input: for the checks
    pub bench: bool,
    /// what the checks would have done to the PC
    pub did: Vec<String>,
    /// how much higher than the bottom of the screen, to try it next to another dock
    pub lift: i32,
    /// frames drawn, the time they took and the slowest, in ms
    pub frames: (u32, f64, f64),
    pub quit: bool,
    pub d: dock::Dock,
    pub icons: icons::Icons,
    pub look: look::Look,
    pub island: island::Island,
    pub media: media::State,
    pub sys: sysctl::Sys,
    pub notes: notes::Notes,
    pub panel: panel::Panel,
    pub cal: calendar::Cal,
    pub wx: weather::Weather,
    pub walls: walls::Walls,
    pub clips: clips::Clips,
    pub start: start::Start,
    pub set: settings::Set,
    pub pop: pop::Pop,
    pub toast: toast::Toasts,
    pub switch: switch::Switch,
    pub drop: drop::Over,
}

// ---------------------------------------------------------------- what Windows says
struct In {
    hwnd: isize,
    msg: u32,
    w: usize,
    l: isize,
    x: i32,
    y: i32,
}
thread_local! {
    static QUEUE: RefCell<VecDeque<In>> = const { RefCell::new(VecDeque::new()) };
}
unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let mut p = POINT { x: (l.0 & 0xFFFF) as i16 as i32, y: (l.0 >> 16 & 0xFFFF) as i16 as i32 };
    let mut keep = false;
    match m {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = TrackMouseEvent(&mut t);
            let _ = ClientToScreen(h, &mut p);
            keep = true;
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_MBUTTONDOWN | WM_MBUTTONUP => {
            let _ = ClientToScreen(h, &mut p);
            keep = true;
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL | WM_MOUSELEAVE | WM_CAPTURECHANGED | WM_KEYDOWN | WM_SYSKEYDOWN | WM_CHAR | WM_KILLFOCUS | WM_SETFOCUS => keep = true,
        WM_WAKE | WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE | WM_POWERBROADCAST | WM_QUERYENDSESSION | WM_ENDSESSION | WM_CLIPBOARDUPDATE | WM_CLOSE | WM_TIMECHANGE | startup::WM_REVEAL => keep = true,
        _ => {}
    }
    if keep {
        QUEUE.with(|q| {
            let mut q = q.borrow_mut();
            let e = In { hwnd: h.0 as isize, msg: m, w: w.0, l: l.0, x: p.x, y: p.y };
            // only the newest of the moves waiting in line
            match q.back_mut() {
                Some(b) if m == WM_MOUSEMOVE && b.msg == m && b.hwnd == e.hwnd => *b = e,
                _ => q.push_back(e),
            }
        });
    }
    match m {
        WM_CLOSE | WM_WAKE => LRESULT(0),
        WM_QUERYENDSESSION => LRESULT(1),
        _ => DefWindowProcW(h, m, w, l),
    }
}
pub fn make_window(ex: WINDOW_EX_STYLE, name: PCWSTR) -> Result<HWND> {
    unsafe {
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("NimbusWindow");
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst, lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
        RegisterClassW(&wc); // only the first time does anything
        CreateWindowExW(ex, class, name, WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None)
    }
}
fn hertz(m: HMONITOR) -> u32 {
    let name = sys::wide(&hdr::name(m));
    let mut d = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    let ok = unsafe { EnumDisplaySettingsW(PCWSTR(name.as_ptr()), ENUM_CURRENT_SETTINGS, &mut d).as_bool() };
    if ok { d.dmDisplayFrequency } else { 60 }
}
unsafe extern "system" fn on_screen(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
    let v = &mut *(l.0 as *mut Vec<Screen>);
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if GetMonitorInfoW(m, &mut i).as_bool() {
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let r = i.rcMonitor;
        v.push(Screen { r: [r.left, r.top, r.right, r.bottom], scale: dx as f32 / 96.0, hz: hertz(m), primary: i.dwFlags & 1 != 0, hdr: None, name: hdr::name(m) });
    }
    true.into()
}
pub fn screens() -> Vec<Screen> {
    let mut v: Vec<Screen> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(on_screen), LPARAM(&mut v as *mut _ as isize));
    }
    let on = hdr::screens();
    for s in &mut v {
        s.hdr = on.iter().find(|x| x.0 == s.name).map(|x| x.1);
    }
    v.sort_by_key(|s| (!s.primary, s.r[0], s.r[1]));
    v
}

impl App {
    pub fn new(dir: PathBuf, bench: bool) -> Result<App> {
        let cfg = Config::load(&dir);
        let main = make_window(WS_EX_TOOLWINDOW, if bench { w!("Nimbus") } else { w!("NimbusMain") })?;
        let (seed, base_l) = (look::BLUE, None);
        let theme = Theme::new(&cfg, seed, base_l);
        Ok(App {
            ptheme: theme.panel(),
            theme,
            cfg,
            dir,
            g: Rc::new(Gfx::new()?),
            seed,
            base_l,
            work: Work::new(main),
            sending: HashMap::new(),
            wins: Vec::new(),
            screens: screens(),
            bench,
            did: Vec::new(),
            lift: 0,
            frames: (0, 0.0, 0.0),
            quit: false,
            d: Default::default(),
            icons: Default::default(),
            look: Default::default(),
            island: Default::default(),
            media: Default::default(),
            sys: Default::default(),
            notes: Default::default(),
            panel: Default::default(),
            cal: Default::default(),
            wx: Default::default(),
            walls: Default::default(),
            clips: Default::default(),
            start: Default::default(),
            set: Default::default(),
            pop: Default::default(),
            toast: Default::default(),
            switch: Default::default(),
            drop: Default::default(),
        })
    }
    pub fn now(&self) -> f64 {
        self.work.now()
    }

    // ------------------------------------------------------------ windows
    pub fn add_win(&mut self, kind: Kind, screen: usize) -> usize {
        let look = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let vis = make_window(look | WS_EX_LAYERED | WS_EX_TRANSPARENT, w!("Nimbus")).unwrap_or_default();
        let inp = make_window(look, w!("Nimbus")).unwrap_or_default();
        self.wins.push(Win {
            kind,
            screen,
            vis,
            inp,
            surf: None,
            ui: Rc::new(Ui::default()),
            tree: None,
            at: [0; 4],
            z: 1.0,
            hot: R::default(),
            band: R::default(),
            hot_px: [0; 8],
            cut: false,
            shown: false,
            dirty: true,
            ready: false,
            mouse: None,
            hovering: Vec::new(),
            held: None,
            last: None,
        });
        self.wins.len() - 1
    }
    /// left, top, width, height in real pixels
    pub fn place_win(&mut self, i: usize, at: [i32; 4], z: f32) {
        let bench = self.bench;
        let w = &mut self.wins[i];
        if (w.at, w.z) == (at, z) {
            return;
        }
        (w.at, w.z, w.dirty) = (at, z, true);
        w.hot_px = [0; 8];
        if !bench {
            unsafe {
                let _ = SetWindowPos(w.vis, Some(HWND_TOPMOST), at[0], at[1], at[2], at[3], SWP_NOACTIVATE);
            }
        }
    }
    pub fn show_win(&mut self, i: usize, on: bool) {
        let bench = self.bench;
        let w = &mut self.wins[i];
        if w.shown == on {
            return;
        }
        (w.shown, w.dirty) = (on, true);
        if !on {
            w.mouse = None;
            (w.hot, w.band) = (R::default(), R::default());
        }
        if !bench {
            unsafe {
                let _ = ShowWindow(w.vis, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
                if !on {
                    let _ = ShowWindow(w.inp, SW_HIDE);
                    w.hot_px = [0; 8];
                }
            }
        }
    }
    /// large and seldom used: its memory goes back while it is out of sight
    pub fn free_win(&mut self, i: usize) {
        self.wins[i].surf = None;
        self.wins[i].last = None;
    }
    pub fn dirty(&mut self) {
        self.wins.iter_mut().for_each(|w| w.dirty = true);
    }
    pub fn dirty_win(&mut self, i: usize) {
        self.wins[i].dirty = true;
    }
    /// the invisible window follows what is drawn
    fn follow(&mut self, i: usize) {
        let bench = self.bench;
        let w = &mut self.wins[i];
        let q = |v: f32| (v * w.z).round() as i32;
        let px = |r: R| if w.shown { [w.at[0] + q(r.x), w.at[1] + q(r.y), q(r.w), q(r.h)] } else { [0; 4] };
        let (h, b) = (px(w.hot), px(w.band));
        let key = [h[0], h[1], h[2], h[3], b[0], b[1], b[2], b[3]];
        if key == w.hot_px || bench {
            return;
        }
        let two = b[2] > 0;
        w.hot_px = key;
        // around both, and cut to the two of them: what is between belongs to the windows below
        let r = if two {
            let (x, y) = (h[0].min(b[0]), h[1].min(b[1]));
            [x, y, (h[0] + h[2]).max(b[0] + b[2]) - x, (h[1] + h[3]).max(b[1] + b[3]) - y]
        } else {
            h
        };
        unsafe {
            if two {
                let cut = |q: [i32; 4]| CreateRectRgn(q[0] - r[0], q[1] - r[1], q[0] - r[0] + q[2], q[1] - r[1] + q[3]);
                let (all, other) = (cut(h), cut(b));
                CombineRgn(Some(all), Some(all), Some(other), RGN_OR);
                let _ = DeleteObject(other.into());
                SetWindowRgn(w.inp, Some(all), false); // Windows owns it now
                w.cut = true;
            } else if std::mem::take(&mut w.cut) {
                SetWindowRgn(w.inp, None, false);
            }
            if r[2] <= 0 || r[3] <= 0 {
                let _ = ShowWindow(w.inp, SW_HIDE);
            } else {
                let _ = SetWindowPos(w.inp, Some(HWND_TOPMOST), r[0], r[1], r[2], r[3], SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOCOPYBITS);
            }
        }
    }

    // ------------------------------------------------------------ frames
    fn needs(&self, i: usize) -> bool {
        let w = &self.wins[i];
        w.shown && w.at[2] > 0 && (w.dirty || w.ui.moving.get() || w.ui.calm.get())
    }
    pub fn render(&mut self, i: usize) {
        let (now, g) = (self.now(), self.g.clone());
        // a slow wave alone goes on at some 50 frames a second, in step with the screen
        let every = {
            let w = &self.wins[i];
            let calm = w.ui.calm.get() && !w.ui.moving.get() && !w.dirty;
            if calm { self.screens.get(w.screen).map_or(1, |s| (s.hz / 50).clamp(1, 4)) } else { 1 }
        };
        let (ui, z, at) = {
            let w = &mut self.wins[i];
            w.dirty = false;
            w.ready = false;
            (w.ui.clone(), w.z, w.at)
        };
        ui.mouse.set(self.wins[i].mouse);
        ui.begin(now);
        let (mut tree, hot) = crate::dock::view(self, i, &ui);
        let all = rect(0.0, 0.0, at[2] as f32 / z, at[3] as f32 / z);
        tree.place(&Cx { g: &g, z, ui: &ui }, all);
        let tree = Rc::new(tree);
        self.wins[i].tree = Some(tree.clone());
        self.wins[i].hot = hot;
        self.wins[i].band = self.bar(i).map(|b| b.band.get()).unwrap_or_default();
        self.follow(i);
        // things move under a cursor that stays still
        if self.wins[i].held.is_none() {
            self.hover(i);
        }
        let ink = self.theme.fg;
        let paint = |p: &Painter| tree.paint(p, &ui, ink, 1, all, false);
        if self.bench {
            match g.snapshot(at[2] as u32, at[3] as u32, z, paint) {
                Ok(p) => self.wins[i].last = Some(p),
                Err(e) => log(&format!("drawing: {e}")),
            }
            return dock::drawn(self, i);
        }
        let mut s = self.wins[i].surf.take();
        let r = (|| {
            if s.is_none() {
                s = Some(g.surface(self.wins[i].vis, at[2] as u32, at[3] as u32)?);
            }
            let s = s.as_mut().unwrap();
            g.resize(s, at[2] as u32, at[3] as u32)?;
            g.draw(s, z, self.screens.get(self.wins[i].screen).and_then(|s| s.hdr).filter(|_| self.cfg.hdr), every, paint)
        })();
        match r {
            Ok(()) => self.wins[i].surf = s,
            Err(e) => {
                // the graphics card went away for a moment: start again from nothing, in a while
                log(&format!("drawing: {e}"));
                drop(s);
                self.wins.iter_mut().for_each(|w| w.surf = None);
                g.lost();
                self.after(500.0, |a| a.dirty());
            }
        }
        dock::drawn(self, i);
    }

    // ------------------------------------------------------------ mouse
    fn ev(&self, i: usize, r: R, phase: Phase) -> Ev {
        let (x, y) = self.wins[i].mouse.unwrap_or((-1e4, -1e4));
        let k = |v: VIRTUAL_KEY| !self.bench && unsafe { GetKeyState(v.0 as i32) } < 0;
        Ev { win: i, rect: r, x, y, phase, delta: 0.0, shift: k(VK_SHIFT) }
    }
    fn under<T>(&self, i: usize, f: impl FnOnce(&[(&El, u64)]) -> T) -> T {
        let w = &self.wins[i];
        let mut v = Vec::new();
        if let (Some(t), Some((x, y))) = (&w.tree, w.mouse) {
            t.hit(x, y, 1, &mut v);
        }
        f(&v)
    }
    fn hover(&mut self, i: usize) {
        let (ids, acts) = self.under(i, |v| {
            let ids: Vec<u64> = v.iter().map(|e| e.1).collect();
            let acts: Vec<(u64, R, HoverAct)> = v.iter().filter_map(|(e, id)| Some((*id, e.rect, e.hover.clone()?))).collect();
            (ids, acts)
        });
        let ui = self.wins[i].ui.clone();
        if *ui.over.borrow() == ids && self.wins[i].hovering.len() == acts.len() {
            return;
        }
        *ui.over.borrow_mut() = ids;
        self.wins[i].dirty = true;
        let old = std::mem::replace(&mut self.wins[i].hovering, acts.clone());
        for (id, r, f) in &old {
            if !acts.iter().any(|a| a.0 == *id) {
                f(self, &self.ev(i, *r, Phase::Move), false);
            }
        }
        for (id, r, f) in &acts {
            if !old.iter().any(|a| a.0 == *id) {
                f(self, &self.ev(i, *r, Phase::Move), true);
            }
        }
    }
    pub fn mouse_move(&mut self, i: usize, x: f32, y: f32) {
        let first = self.wins[i].mouse.is_none();
        self.wins[i].mouse = Some((x, y));
        if first {
            crate::dock::entered(self, i, true);
        }
        if let Some((r, f)) = self.wins[i].held.as_ref().and_then(|h| Some((h.rect, h.drag.clone()?))) {
            f(self, &self.ev(i, r, Phase::Move));
            self.dirty_win(i);
            return;
        }
        self.hover(i);
        self.wins[i].dirty |= self.wins[i].ui.lit.get();
        crate::dock::moved(self, i);
    }
    pub fn mouse_leave(&mut self, i: usize) {
        if self.wins[i].held.is_some() || self.wins[i].mouse.is_none() {
            return;
        }
        self.wins[i].mouse = None;
        self.hover(i);
        self.dirty_win(i);
        crate::dock::entered(self, i, false);
    }
    pub fn mouse_down(&mut self, i: usize) {
        self.hover(i);
        if !dock::pressed(self, i, true) {
            return;
        }
        let held = self.under(i, |v| {
            let held = v.iter().rev().find(|(e, _)| e.click.is_some() || e.drag.is_some());
            held.map(|(e, id)| Held { id: *id, rect: e.rect, click: e.click.clone(), drag: e.drag.clone() })
        });
        if let Some(h) = held {
            self.wins[i].ui.held.set(h.id);
            let drag = h.drag.clone().map(|f| (h.rect, f));
            self.wins[i].held = Some(h);
            if !self.bench {
                unsafe { SetCapture(self.wins[i].inp) };
            }
            if let Some((r, f)) = drag {
                f(self, &self.ev(i, r, Phase::Down));
            }
        }
        self.dirty_win(i);
    }
    pub fn mouse_up(&mut self, i: usize) {
        let Some(h) = self.wins[i].held.take() else { return };
        self.wins[i].ui.held.set(0);
        if !self.bench {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
        if let Some(f) = &h.drag {
            f(self, &self.ev(i, h.rect, Phase::Up));
        }
        self.hover(i);
        let over = self.wins[i].ui.over.borrow().contains(&h.id);
        if let (true, Some(f)) = (over, &h.click) {
            f(self, &self.ev(i, h.rect, Phase::Up));
        }
        self.dirty_win(i);
    }
    /// the press ended without a release (a menu, another window taking over)
    fn let_go(&mut self, i: usize) {
        if let Some(h) = self.wins[i].held.take() {
            self.wins[i].ui.held.set(0);
            if let Some(f) = h.drag {
                f(self, &self.ev(i, h.rect, Phase::Up));
            }
            self.dirty_win(i);
        }
    }
    pub fn mouse_other(&mut self, i: usize, middle: bool) {
        self.hover(i);
        dock::pressed(self, i, false);
        let act = self.under(i, |v| v.iter().rev().find_map(|(e, _)| Some((e.rect, if middle { e.middle.clone()? } else { e.right.clone()? }))));
        if let Some((r, f)) = act {
            f(self, &self.ev(i, r, Phase::Up));
        }
        self.dirty_win(i);
    }
    pub fn mouse_wheel(&mut self, i: usize, delta: f32) {
        enum To {
            Act(R, Act),
            Scroll(String),
        }
        // the innermost thing that can still move takes it
        let all = self.under(i, |v| {
            let all = v.iter().rev().filter_map(|(e, _)| match (&e.wheel, e.scroll, &e.key) {
                (Some(f), _, _) => Some(To::Act(e.rect, f.clone())),
                (_, Some(_), Some(k)) => Some(To::Scroll(k.clone())),
                _ => None,
            });
            all.collect::<Vec<_>>()
        });
        for t in all {
            match t {
                To::Act(r, f) => {
                    let e = Ev { delta, ..self.ev(i, r, Phase::Move) };
                    f(self, &e);
                    break;
                }
                To::Scroll(k) => {
                    if self.wins[i].ui.scroll_by(&k, -delta * 96.0) {
                        break;
                    }
                }
            }
        }
        self.dirty_win(i);
    }

    // ------------------------------------------------------------ the loop
    fn handle(&mut self, e: In) {
        let i = self.wins.iter().position(|w| w.inp.0 as isize == e.hwnd);
        if let Some(i) = i {
            let w = &self.wins[i];
            let (x, y) = ((e.x - w.at[0]) as f32 / w.z, (e.y - w.at[1]) as f32 / w.z);
            let delta = (e.w >> 16) as u16 as i16 as f32 / 120.0;
            match e.msg {
                WM_MOUSEMOVE => self.mouse_move(i, x, y),
                WM_MOUSELEAVE => self.mouse_leave(i),
                WM_LBUTTONDOWN => {
                    self.wins[i].mouse = Some((x, y));
                    self.mouse_down(i)
                }
                WM_LBUTTONUP => {
                    self.wins[i].mouse = Some((x, y));
                    self.mouse_up(i)
                }
                WM_RBUTTONUP | WM_MBUTTONUP => {
                    self.wins[i].mouse = Some((x, y));
                    self.mouse_other(i, e.msg == WM_MBUTTONUP)
                }
                WM_MOUSEWHEEL => self.mouse_wheel(i, delta),
                WM_MOUSEHWHEEL => self.mouse_wheel(i, -delta),
                WM_CAPTURECHANGED => self.let_go(i),
                WM_KEYDOWN | WM_SYSKEYDOWN => crate::dock::key(self, i, e.w as u16, e.l >> 30 & 1 == 1),
                WM_CHAR => crate::dock::typed(self, i, e.w as u16),
                WM_KILLFOCUS => crate::dock::focus(self, i, false),
                WM_SETFOCUS => crate::dock::focus(self, i, true),
                _ => {}
            }
            return;
        }
        match e.msg {
            WM_DISPLAYCHANGE | WM_DPICHANGED => self.screens_changed(),
            WM_QUERYENDSESSION => self.tell("sessionend", json!({})),
            WM_CLOSE | WM_ENDSESSION => self.quit |= e.msg == WM_CLOSE || e.w != 0,
            _ => crate::dock::system(self, e.msg, e.w),
        }
    }
    pub fn say_screens(&self) {
        for s in &self.screens {
            log(&format!("screen {}: {}", s.name, s.hdr.map_or("HDR off".into(), |w| format!("HDR on, white {:.0} nits", w * 80.0))));
        }
    }
    /// looked at now and then, away from the drawing: turning HDR on or off isn't always announced
    pub fn watch_screens(&mut self) {
        self.job(screens, |a, s| a.new_screens(s));
    }
    fn screens_changed(&mut self) {
        self.new_screens(screens());
    }
    fn new_screens(&mut self, s: Vec<Screen>) {
        if s.is_empty() || s == self.screens {
            return;
        }
        let place = |v: &[Screen]| v.iter().map(|s| (s.r, s.scale, s.primary)).collect::<Vec<_>>();
        let moved = place(&s) != place(&self.screens);
        self.screens = s;
        self.say_screens();
        crate::look::firefox(self);
        if moved { crate::dock::screens(self) } else { self.dirty() }
    }
    fn message(&mut self, m: Msg) {
        match m {
            Msg::Event(n, _) if self.bench && matches!(n.as_str(), "mousedown" | "cursor" | "media") => {} // the real mouse and music aren't the checks' ones
            Msg::Event(n, d) => crate::dock::event(self, &n, d),
            Msg::Reply(id, r) => {
                if let Some(f) = self.work.reply(id) {
                    f(self, r)
                }
            }
            Msg::Done(id, v) => {
                if let Some(f) = self.work.done(id) {
                    f(self, v)
                }
            }
            Msg::Gone(no, why) => {
                if let Some((waiting, wait)) = self.work.helper_gone(no, &why) {
                    for f in waiting {
                        f(self, Err("helper gone".into()));
                    }
                    self.after(wait, |a| {
                        a.work.start_helper();
                        crate::dock::helper_started(a);
                    });
                }
            }
            Msg::Line(l) => crate::bench::line(self, &l),
            Msg::Quit => self.quit = true,
        }
    }
    /// everything that is waiting, without waiting for more
    pub fn turn(&mut self) {
        unsafe {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    self.quit = true;
                }
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        while let Some(e) = QUEUE.with(|q| q.borrow_mut().pop_front()) {
            self.handle(e);
        }
        while let Ok(m) = self.work.rx.try_recv() {
            self.message(m);
        }
        self.run_timers();
    }
    pub fn run(&mut self) {
        while !self.quit {
            self.turn();
            for i in 0..self.wins.len() {
                // the first frame of a window has nothing to wait for
                if self.needs(i) && (self.wins[i].ready || self.wins[i].surf.is_none()) {
                    let t = self.now();
                    self.render(i);
                    let t = self.now() - t;
                    self.frames = (self.frames.0 + 1, self.frames.1 + t, self.frames.2.max(t));
                }
            }
            let wait: Vec<usize> = (0..self.wins.len()).filter(|&i| self.needs(i) && !self.wins[i].ready && self.wins[i].surf.is_some()).collect();
            let handles: Vec<HANDLE> = wait.iter().filter_map(|&i| self.wins[i].surf.as_ref().map(|s| s.wait)).collect();
            let mut ms = self.work.next_timer().ceil() as u32;
            if self.bench && (0..self.wins.len()).any(|i| self.needs(i)) {
                ms = ms.min(4);
            }
            let r = unsafe { MsgWaitForMultipleObjectsEx(if handles.is_empty() { None } else { Some(&handles) }, ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
            if let Some(&i) = wait.get(r.0 as usize) {
                self.wins[i].ready = true;
            }
        }
    }
}
