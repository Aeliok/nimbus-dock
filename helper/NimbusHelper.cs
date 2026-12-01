// NimbusHelper — Nimbus's native integration with Windows.
// Executable for .NET Framework 4 (included in Windows 10/11). Protocol: JSON lines over stdin/stdout.
//   command  {id, cmd, args}     reply {id, ok, data | error}
//   event    {event, data}       (media, windows, tray, fullscreen, covered, startkey, appkey, winkey, clip, desktops)
// When Nimbus exits (stdin closed) it always restores the Windows taskbar and notification banners.
#pragma warning disable 649, 169
using System;
using System.Collections;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.Win32;

static class Program {
  static readonly object outLock = new object();
  public static void Send(object o) {
    string s = Json.Write(o);
    lock (outLock) { Console.Out.Write(s + "\n"); Console.Out.Flush(); }
  }
  public static void Log(string s) { lock (outLock) { Console.Error.WriteLine(s); Console.Error.Flush(); } }

  [STAThread]
  static void Main() {
    Console.OutputEncoding = new UTF8Encoding(false);
    // a little ahead of ordinary programs: the dock keeps answering when a game takes every core
    try { System.Diagnostics.Process.GetCurrentProcess().PriorityClass = System.Diagnostics.ProcessPriorityClass.AboveNormal; } catch { }
    var input = new StreamReader(Console.OpenStandardInput(), new UTF8Encoding(false));
    Shell.Start();
    Watch.Start();
    Media.Start();
    // three lanes, each in order: what the user is waiting for right now (switching windows, keys) never queues behind
    // a slow job (listing Start's apps, reading notifications, Bluetooth batteries)
    var fast = new StaQueue(ThreadPriority.AboveNormal); var main = new StaQueue(ThreadPriority.Normal); var slow = new StaQueue(ThreadPriority.BelowNormal);
    string line;
    while ((line = input.ReadLine()) != null) {
      if (line.Trim().Length == 0) continue;
      if (line.Contains("\"cmd\":\"ping\"")) { Watchdog.Ping(); continue; } // answered here, never queued behind other commands
      var msg = Json.Parse(line) as Dictionary<string, object>;
      if (msg == null) continue;
      string cmd = msg.ContainsKey("cmd") ? msg["cmd"] as string : null;
      (Commands.Fast.Contains(cmd) ? fast : Commands.Slow.Contains(cmd) ? slow : main).Post(() => Commands.Run(msg));
    }
    // Nimbus closed (even after a crash): everything goes back to how it was
    try { Banners.Restore(); } catch { }
    try { Taskbar.Show(); } catch { }
    try { Shell.AppBarRemove(); } catch { }
    Watchdog.Relaunch();
  }
}

// Runs commands in order on an STA thread (required by the shell COM APIs)
class StaQueue {
  readonly BlockingCollection<Action> q = new BlockingCollection<Action>();
  public StaQueue(ThreadPriority prio) {
    var t = new Thread(() => { foreach (var a in q.GetConsumingEnumerable()) { try { a(); } catch (Exception e) { Program.Log("error: " + e.Message); } } });
    t.IsBackground = true; t.Priority = prio; t.SetApartmentState(ApartmentState.STA); t.Start();
  }
  public void Post(Action a) { q.Add(a); }
}

// ---------------------------------------------------------------- commands
static class Commands {
  public static void Run(Dictionary<string, object> msg) {
    object id = msg.ContainsKey("id") ? msg["id"] : null;
    var a = (msg.ContainsKey("args") ? msg["args"] as Dictionary<string, object> : null) ?? new Dictionary<string, object>();
    try { Program.Send(new Dictionary<string, object> { { "id", id }, { "ok", true }, { "data", Dispatch((string)msg["cmd"], a) } }); }
    catch (Exception e) {
      var inner = e is TargetInvocationException && e.InnerException != null ? e.InnerException : e;
      Program.Send(new Dictionary<string, object> { { "id", id }, { "ok", false }, { "error", inner.Message } });
    }
  }
  static string S(Dictionary<string, object> a, string k) { return a.ContainsKey(k) && a[k] != null ? Convert.ToString(a[k]) : ""; }
  static long L(Dictionary<string, object> a, string k) { return a.ContainsKey(k) && a[k] != null ? Convert.ToInt64(a[k]) : 0; }
  static bool B(Dictionary<string, object> a, string k) { return a.ContainsKey(k) && a[k] is bool && (bool)a[k]; }
  static long[] Arr(Dictionary<string, object> a, string k) {
    var l = a.ContainsKey(k) ? a[k] as List<object> : null;
    return l == null ? new long[0] : l.Select(x => Convert.ToInt64(x)).ToArray();
  }

  // lanes (see Main): window and keyboard actions that don't touch shared COM objects, and jobs that can take seconds
  public static readonly HashSet<string> Fast = new HashSet<string> { "clickwatch", "osd", "meter", "winsnap", "dockzone", "minrects", "keys", "winact", "winclose", "focus", "refocus", "hotkeys", "peek", "trayclick", "desktopnew", "safe" };
  public static readonly HashSet<string> Slow = new HashSet<string> { "startapps", "findfiles", "assoc", "icon", "notifs", "btbattery", "emptybin", "wallget", "wallset", "stats" };
  static object Dispatch(string cmd, Dictionary<string, object> a) {
    switch (cmd) {
      case "init": Shell.Self = L(a, "hwnd"); Win.SelfExe = S(a, "exe"); Watchdog.Start((int)L(a, "pid"), S(a, "exe")); return true;
      case "taskbar": if (B(a, "show")) Taskbar.Show(); else Taskbar.Hide(); return Taskbar.Report();
      case "sessionend": Taskbar.SessionEnding = true; return true;
      case "appbar": return Shell.AppBar((int)L(a, "left"), (int)L(a, "right"), (int)L(a, "bottom"), (int)L(a, "height"));
      case "appbarRemove": Shell.AppBarRemove(); return true;
      case "clickwatch": ClickWatch.On = B(a, "on"); return true;
      case "osd": Live.Osd = B(a, "on"); return true;
      case "meter": Live.MeterOn = B(a, "on"); return true;
      case "winsnap": Live.Snap(L(a, "hwnd"), S(a, "where")); return true;
      case "dockzone": Watch.Zone = new[] { (int)L(a, "top"), (int)L(a, "left"), (int)L(a, "right") }; return true;
      case "minrects": Shell.SetMinRects(Arr(a, "hw"), Arr(a, "r"), Arr(a, "d")); return true;
      case "keys": Win.Keys(Arr(a, "vks").Select(x => (byte)x).ToArray()); return true;
      case "winact": {
        // with Peek on, the window it shows comes to the front first and Peek ends after: the other windows fade back
        // in behind it instead of flashing up before the switch. If ending Peek took the focus away, it's given back.
        bool peeked = Extra.PeekOn;
        IntPtr target = new IntPtr(L(a, "hwnd"));
        Win.Activate(L(a, "hwnd"), B(a, "toggle"));
        if (peeked) { Extra.Peek(0, false, 0); Thread.Sleep(60); if (N.GetForegroundWindow() != target) Win.ForceForeground(target); }
        return true;
      }
      case "winclose": foreach (var h in Arr(a, "hwnds")) Win.Close(h); return true;
      case "focus": Win.ForceForeground(new IntPtr(L(a, "hwnd"))); return true;
      case "refocus": Win.Refocus(); return true;
      case "hotkeys": Shell.HotKeysOn = B(a, "on"); return true;
      case "safe": Shell.KbHookOn = B(a, "kb"); ExplorerHook.Enabled = B(a, "explorer"); return true; // applied by the shell thread within 2 s
      case "peek": Extra.Peek(L(a, "hwnd"), B(a, "on"), L(a, "keep")); return true;
      case "desktops": return Desktops.State();
      case "desktopgo": Desktops.Go((int)L(a, "index")); return true;
      case "desktopnew": Win.Keys(new byte[] { 0x11, 0x5B, 0x44 }); return true;
      case "btbattery": return Extra.BtBattery();
      case "findfiles": return Extra.FindFiles(S(a, "q"));
      case "assoc": return Extra.Assoc(S(a, "exts").Split(new[] { ',' }, StringSplitOptions.RemoveEmptyEntries));
      case "emptybin": Extra.EmptyBin(); return true;
      case "stats": return Sys.Stats();
      case "brightget": return Sys.Brightness;
      case "brightset": Sys.Brightness = (int)L(a, "v"); return true;
      case "wallget": return Sys.Wallpaper;
      case "wallset": Sys.Wallpaper = S(a, "path"); return true;
      case "icon": return Icons.Best(S(a, "path"), (int)L(a, "size"));
      case "startapps": return Start.List();
      case "trayclick": Tray.Click(S(a, "id"), S(a, "button")); return true;
      case "media": return Media.Action(S(a, "action"), a.ContainsKey("value") ? Convert.ToDouble(a["value"]) : 0);
      case "volget": return new Dictionary<string, object> { { "vol", (int)Math.Round(Audio.Volume * 100) }, { "mute", Audio.Mute } };
      case "volset": Audio.Volume = L(a, "v") / 100f; return true;
      case "mute": Audio.Mute = B(a, "m"); return true;
      case "outputs": return Mixer.Outputs();
      case "setoutput": Mixer.SetDefault(S(a, "id")); return true;
      case "sessions": return Mixer.Sessions();
      case "sessionvol": Mixer.SetVolume((uint)L(a, "pid"), (int)L(a, "v")); return true;
      case "sessionmute": Mixer.SetMute((uint)L(a, "pid"), B(a, "m")); return true;
      case "radios": return Radios.State();
      case "radioset": return Radios.Set(S(a, "kind"), B(a, "on"));
      case "themeget": return Theme.Dark;
      case "themeset": Theme.Dark = B(a, "dark"); return true;
      case "notifs": return Notifs.Read(60);
      case "banners": if (B(a, "off")) Banners.Off(); else Banners.Restore(); return true;
      default: throw new Exception("unknown command: " + cmd);
    }
  }
}

// ---------------------------------------------------------------- Win32
[StructLayout(LayoutKind.Sequential)] struct RECT { public int left, top, right, bottom; }
[StructLayout(LayoutKind.Sequential)] struct POINT { public int x, y; }

static class N {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr p, EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint cmd);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int idx);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder sb, int n);
  [DllImport("user32.dll")] public static extern int GetWindowTextLength(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder sb, int n);
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int attr, out int val, int size);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("kernel32.dll")] public static extern IntPtr OpenProcess(uint access, bool inherit, uint pid);
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] public static extern bool QueryFullProcessImageName(IntPtr h, int flags, StringBuilder sb, ref int size);
  [DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
  [DllImport("kernel32.dll")] public static extern uint GetCurrentProcessId();
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr h);
  [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a, uint b, bool attach);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, IntPtr l, uint flags, uint timeout, out IntPtr result);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint f);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr after, string cls, string name);
  [DllImport("user32.dll")] public static extern IntPtr MonitorFromWindow(IntPtr h, uint flags);
  [DllImport("user32.dll")] public static extern uint GetClipboardSequenceNumber();
  [DllImport("user32.dll")] public static extern bool GetMonitorInfo(IntPtr m, ref MONITORINFO mi);
  [DllImport("gdi32.dll")] public static extern IntPtr CreateRectRgn(int l, int t, int r, int b);
  [DllImport("user32.dll")] public static extern int SetWindowRgn(IntPtr h, IntPtr rgn, bool redraw);
  [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
  [DllImport("user32.dll")] public static extern bool AllowSetForegroundWindow(uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern uint RegisterWindowMessage(string s);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern uint PrivateExtractIcons(string file, int idx, int cx, int cy, IntPtr[] icons, uint[] ids, uint n, uint flags);
  [DllImport("user32.dll")] public static extern bool DestroyIcon(IntPtr h);

  [StructLayout(LayoutKind.Sequential)] public struct MONITORINFO { public int cbSize; public RECT rcMonitor; public RECT rcWork; public uint dwFlags; }

  public static string ClassOf(IntPtr h) { var sb = new StringBuilder(128); GetClassName(h, sb, 128); return sb.ToString(); }
  public static bool IsShellClass(string c) { return c == "Progman" || c == "WorkerW" || c == "Shell_TrayWnd" || c == "Shell_SecondaryTrayWnd"; }

  static readonly ConcurrentDictionary<uint, string> exeCache = new ConcurrentDictionary<uint, string>();
  public static string ExePath(uint pid) {
    string p;
    if (exeCache.TryGetValue(pid, out p)) return p;
    if (exeCache.Count > 500) exeCache.Clear();
    p = "";
    IntPtr ph = OpenProcess(0x1000, false, pid);
    if (ph != IntPtr.Zero) {
      var sb = new StringBuilder(1024); int n = sb.Capacity;
      if (QueryFullProcessImageName(ph, 0, sb, ref n)) p = sb.ToString();
      CloseHandle(ph);
    }
    exeCache[pid] = p;
    return p;
  }
}

// ---------------------------------------------------------------- windows
public class WinInfo { public long hwnd { get; set; } public string title { get; set; } public string exe { get; set; } public bool min { get; set; } public bool active { get; set; } public int mx { get; set; } public int my { get; set; } }

static class Win {
  public static long LastFg;
  public static string SelfExe = "";
  // Nimbus's own windows (docks, popups) are not user apps
  public static bool Ours(IntPtr h) {
    if (h.ToInt64() == Shell.Self) return true;
    if (SelfExe.Length == 0) return false;
    uint pid; N.GetWindowThreadProcessId(h, out pid);
    return string.Equals(N.ExePath(pid), SelfExe, StringComparison.OrdinalIgnoreCase);
  }
  public static void Track() {
    IntPtr h = N.GetForegroundWindow();
    if (h != IntPtr.Zero && !Ours(h)) LastFg = h.ToInt64();
  }
  // The same windows the Windows taskbar shows (Alt+Tab rules)
  public static List<WinInfo> List() {
    var list = new List<WinInfo>();
    N.EnumWindows((h, l) => {
      if (!N.IsWindowVisible(h) || N.GetWindow(h, 4) != IntPtr.Zero || Ours(h)) return true;
      int ex = N.GetWindowLong(h, -20);
      if ((ex & 0x80) != 0) return true;
      if ((ex & 0x08000000) != 0 && (ex & 0x40000) == 0) return true;
      int cloaked;
      if (N.DwmGetWindowAttribute(h, 14, out cloaked, 4) == 0 && cloaked != 0) return true;
      int len = N.GetWindowTextLength(h);
      if (len == 0 || N.IsShellClass(N.ClassOf(h))) return true;
      uint pid; N.GetWindowThreadProcessId(h, out pid);
      string exe = N.ExePath(pid);
      if (exe.EndsWith("ApplicationFrameHost.exe", StringComparison.OrdinalIgnoreCase)) {
        N.EnumChildWindows(h, (ch, l2) => {
          uint cp; N.GetWindowThreadProcessId(ch, out cp);
          if (cp != pid) { exe = N.ExePath(cp); return false; }
          return true;
        }, IntPtr.Zero);
      }
      var t = new StringBuilder(len + 1); N.GetWindowText(h, t, len + 1);
      // corner of the monitor the window is on (even when minimized): used by the multi-screen docks
      var mi = new N.MONITORINFO(); mi.cbSize = Marshal.SizeOf(mi);
      N.GetMonitorInfo(N.MonitorFromWindow(h, 2), ref mi);
      list.Add(new WinInfo { hwnd = h.ToInt64(), title = t.ToString(), exe = exe, min = N.IsIconic(h), active = h.ToInt64() == LastFg, mx = mi.rcMonitor.left, my = mi.rcMonitor.top });
      return true;
    }, IntPtr.Zero);
    return list;
  }
  public static void ForceForeground(IntPtr h) {
    if (h == IntPtr.Zero) return;
    uint dummy;
    uint ft = N.GetWindowThreadProcessId(N.GetForegroundWindow(), out dummy), ct = N.GetCurrentThreadId();
    N.AttachThreadInput(ct, ft, true);
    N.BringWindowToTop(h); N.SetForegroundWindow(h);
    N.AttachThreadInput(ct, ft, false);
    if (N.GetForegroundWindow() != h) {
      N.keybd_event(0x12, 0, 0, UIntPtr.Zero); N.keybd_event(0x12, 0, 2, UIntPtr.Zero);
      N.SetForegroundWindow(h);
    }
    if (N.GetForegroundWindow() != h) SwitchToThisWindow(h, true); // last resort, like Alt+Tab
  }
  [DllImport("user32.dll")] static extern void SwitchToThisWindow(IntPtr h, bool altTab);
  // panel closed: bring back the last used app (if focus stayed on Nimbus)
  public static void Refocus() {
    IntPtr fg = N.GetForegroundWindow();
    if ((fg == IntPtr.Zero || Ours(fg)) && LastFg != 0 && N.IsWindowVisible(new IntPtr(LastFg)) && !N.IsIconic(new IntPtr(LastFg))) ForceForeground(new IntPtr(LastFg));
  }
  // icon click: bring to front, restore if minimized, minimize if already active
  public static void Activate(long hw, bool toggle) {
    IntPtr h = new IntPtr(hw);
    if (N.IsIconic(h)) { N.ShowWindow(h, 9); ForceForeground(h); }
    else if (toggle && hw == LastFg) N.ShowWindow(h, 6);
    else ForceForeground(h);
    LastFg = hw;
  }
  public static void Close(long hw) { N.PostMessage(new IntPtr(hw), 0x10, IntPtr.Zero, IntPtr.Zero); }
  public static void Keys(byte[] ks) {
    if (ks.Length > 0 && (ks[0] == 0x5B || ks[0] == 0x5C)) { Shell.AllowStartUntil = DateTime.UtcNow.AddSeconds(3); ExplorerHook.Claim(false); } // Nimbus asked for Windows' Start
    foreach (var k in ks) N.keybd_event(k, 0, 0, UIntPtr.Zero);
    for (int i = ks.Length - 1; i >= 0; i--) N.keybd_event(ks[i], 0, 2, UIntPtr.Zero);
  }
  public static bool Fullscreen() {
    IntPtr h = N.GetForegroundWindow();
    if (h == IntPtr.Zero || Ours(h) || N.IsZoomed(h) || !N.IsWindowVisible(h)) return false;
    if ((N.GetWindowLong(h, -20) & 0x80) != 0 || N.IsShellClass(N.ClassOf(h))) return false;
    RECT r; N.GetWindowRect(h, out r);
    var mi = new N.MONITORINFO(); mi.cbSize = Marshal.SizeOf(mi);
    if (!N.GetMonitorInfo(N.MonitorFromWindow(h, 2), ref mi)) return false;
    return r.left <= mi.rcMonitor.left && r.top <= mi.rcMonitor.top && r.right >= mi.rcMonitor.right && r.bottom >= mi.rcMonitor.bottom;
  }
  // maximized foreground window covering the dock zone
  public static bool Covers(int[] zone) {
    IntPtr h = N.GetForegroundWindow();
    // any foreground app window reaching down into the dock area (the desktop and the shell don't count)
    if (zone == null || h == IntPtr.Zero || Ours(h) || !N.IsWindowVisible(h) || N.IsIconic(h) || N.IsShellClass(N.ClassOf(h))) return false;
    RECT r; N.GetWindowRect(h, out r);
    return r.bottom > zone[0] + 2 && r.top < zone[0] && r.right > zone[1] && r.left < zone[2];
  }
}

// ---------------------------------------------------------------- Windows taskbar
static class Taskbar {
  [StructLayout(LayoutKind.Sequential)] public struct APPBARDATA { public int cbSize; public IntPtr hWnd; public uint uCallbackMessage; public uint uEdge; public RECT rc; public IntPtr lParam; }
  [DllImport("shell32.dll")] public static extern UIntPtr SHAppBarMessage(uint msg, ref APPBARDATA d);
  [DllImport("user32.dll", EntryPoint = "SystemParametersInfoW")] static extern bool SpiRect(int action, int param, ref RECT r, int winIni);

  public static volatile bool Hidden;
  static int prevState = -1;

  // Explorer's real taskbar (Nimbus registers its own Shell_TrayWnd for the tray)
  public static IntPtr Primary() {
    IntPtr h = IntPtr.Zero; uint me = N.GetCurrentProcessId();
    while ((h = N.FindWindowEx(IntPtr.Zero, h, "Shell_TrayWnd", null)) != IntPtr.Zero) {
      uint pid; N.GetWindowThreadProcessId(h, out pid);
      if (pid != me) return h;
    }
    return IntPtr.Zero;
  }
  static List<IntPtr> All() {
    var l = new List<IntPtr>(); IntPtr h = IntPtr.Zero;
    while ((h = N.FindWindowEx(IntPtr.Zero, h, "Shell_SecondaryTrayWnd", null)) != IntPtr.Zero) l.Add(h);
    var p = Primary(); if (p != IntPtr.Zero) l.Add(p);
    return l;
  }
  static int State() {
    var d = new APPBARDATA(); d.cbSize = Marshal.SizeOf(d); d.hWnd = Primary();
    int r = 0; Shell.ToExplorer(() => { r = (int)SHAppBarMessage(4, ref d); });
    return r;
  }
  static void SetState(int s) {
    var d = new APPBARDATA(); d.cbSize = Marshal.SizeOf(d); d.hWnd = Primary(); d.lParam = new IntPtr(s);
    Shell.ToExplorer(() => SHAppBarMessage(10, ref d));
  }
  static void Visible(bool show) {
    foreach (var t in All()) {
      N.SetWindowRgn(t, show ? IntPtr.Zero : N.CreateRectRgn(0, 0, 0, 0), true);
      N.ShowWindow(t, show ? 5 : 0);
    }
  }
  // the user's own taskbar setting, saved once: auto-hide is left on across restarts (so Windows' taskbar
  // barely shows at sign-in) and only this value is put back when Nimbus is closed for good
  const string SaveKey = @"Software\Nimbus";
  static int SavedState {
    get { using (var k = Registry.CurrentUser.OpenSubKey(SaveKey)) { var v = k == null ? null : k.GetValue("TaskbarState"); return v == null ? -1 : Convert.ToInt32(v); } }
    set { using (var k = Registry.CurrentUser.CreateSubKey(SaveKey)) { if (value < 0) k.DeleteValue("TaskbarState", false); else k.SetValue("TaskbarState", value, RegistryValueKind.DWord); } }
  }
  public static void Hide() {
    if (!Hidden) {
      int cur = State();
      prevState = SavedState >= 0 ? SavedState : cur;
      if (SavedState < 0) SavedState = cur;
      // "auto-hide": the taskbar takes no space. Explorer only applies it while the taskbar is visible,
      // so it's shown for a moment only when it isn't auto-hiding already
      if ((cur & 1) == 0) { Visible(true); SetState(1); Thread.Sleep(600); }
    }
    Hidden = true;
    Visible(false);
  }
  public static volatile bool SessionEnding; // Windows is shutting down / signing out: leave things for the next start
  public static void Show() {
    if (!Hidden) return;
    Hidden = false;
    if (SessionEnding) return;
    if (prevState >= 0) SetState(prevState);
    SavedState = -1;
    Visible(true);
  }
  public static void KeepHidden() {
    if (!Hidden) return;
    foreach (var t in All()) if (N.IsWindowVisible(t)) { Visible(false); return; }
  }
  public static string Report() {
    var r = new RECT(); SpiRect(0x30, 0, ref r, 0);
    string s = "taskbar: state=" + State() + " work area=" + r.left + "," + r.top + "," + r.right + "," + r.bottom;
    Program.Log(s);
    return s;
  }
}

// ---------------------------------------------------------------- inside Explorer
// NimbusHook.dll is loaded into Explorer's desktop and taskbar threads with a message hook (as Open-Shell and StartAllBack
// do). There it catches the "open Start" command, which Explorer gets for the Windows key even when the key was pressed
// in a game or an app running as administrator, and hands it to Nimbus while Nimbus claims it. If Nimbus isn't running,
// or gives Start back to Windows, the command goes through untouched.
static class ExplorerHook {
  delegate IntPtr HookProc(int code, IntPtr w, IntPtr l);
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr LoadLibrary(string path);
  [DllImport("kernel32.dll", CharSet = CharSet.Ansi)] static extern IntPtr GetProcAddress(IntPtr mod, string name);
  [DllImport("user32.dll", SetLastError = true)] static extern IntPtr SetWindowsHookEx(int id, IntPtr fn, IntPtr mod, uint tid);
  [DllImport("user32.dll")] static extern bool UnhookWindowsHookEx(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr GetShellWindow();
  [DllImport("user32.dll")] static extern bool ChangeWindowMessageFilterEx(IntPtr h, uint msg, uint action, IntPtr info);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool SetProp(IntPtr h, string name, IntPtr data);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr RemoveProp(IntPtr h, string name);

  static IntPtr target, mod, proc, tray;
  static readonly List<IntPtr> hooks = new List<IntPtr>();
  static bool claimed, failed;
  public static volatile bool Enabled = true;

  public static void Init(IntPtr t) {
    target = t;
    if (t == IntPtr.Zero || !Environment.Is64BitProcess) return;
    ChangeWindowMessageFilterEx(t, 0x8001, 1, IntPtr.Zero); // Explorer may run with less rights than Nimbus
    try {
      string src = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "NimbusHook.dll");
      if (!File.Exists(src)) { Program.Log("explorer hook: NimbusHook.dll not found"); return; }
      // Explorer keeps the DLL loaded until it restarts: it gets a copy, so the installer can still replace the original
      byte[] bytes = File.ReadAllBytes(src);
      string hash;
      using (var md5 = System.Security.Cryptography.MD5.Create()) hash = BitConverter.ToString(md5.ComputeHash(bytes)).Replace("-", "").Substring(0, 12).ToLowerInvariant();
      string dir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Nimbus", "hook");
      Directory.CreateDirectory(dir);
      string dll = Path.Combine(dir, "NimbusHook-" + hash + ".dll");
      if (!File.Exists(dll)) File.WriteAllBytes(dll, bytes);
      mod = LoadLibrary(dll);
      if (mod != IntPtr.Zero) proc = GetProcAddress(mod, "GetMsgProc");
      if (proc == IntPtr.Zero) Program.Log("explorer hook: could not load " + dll + " (" + Marshal.GetLastWin32Error() + ")");
    } catch (Exception e) { Program.Log("explorer hook: " + e.Message); }
    Update();
  }

  // Nimbus claims Start while its dock replaces the taskbar, unless it just asked for Windows' own Start
  public static void Claim(bool on) {
    if (target == IntPtr.Zero || on == claimed) return;
    claimed = on;
    if (on) SetProp(target, "NimbusClaim", new IntPtr(1)); else RemoveProp(target, "NimbusClaim");
  }

  // every 2 s: keep the claim up to date and hook Explorer again after it restarted
  public static void Update() {
    Claim(Enabled && Taskbar.Hidden && DateTime.UtcNow >= Shell.AllowStartUntil);
    // off (safe mode): no new hooks; the DLL already inside Explorer stays loaded but lets everything through
    if (!Enabled) { if (hooks.Count > 0) { foreach (var h in hooks) UnhookWindowsHookEx(h); hooks.Clear(); tray = IntPtr.Zero; Program.Log("explorer hook: off"); } return; }
    if (proc == IntPtr.Zero || failed) return;
    IntPtr t = Taskbar.Primary();
    if (t == IntPtr.Zero || t == tray) return;
    foreach (var h in hooks) UnhookWindowsHookEx(h);
    hooks.Clear();
    var threads = new List<uint>();
    foreach (var w in new[] { t, GetShellWindow() }) {
      if (w == IntPtr.Zero) continue;
      uint pid, tid = N.GetWindowThreadProcessId(w, out pid);
      if (tid == 0 || threads.Contains(tid)) continue;
      IntPtr h = SetWindowsHookEx(3, proc, mod, tid); // WH_GETMESSAGE
      if (h == IntPtr.Zero) { Program.Log("explorer hook: SetWindowsHookEx failed (" + Marshal.GetLastWin32Error() + ")"); failed = true; return; }
      hooks.Add(h); threads.Add(tid);
      N.PostMessage(w, 0, IntPtr.Zero, IntPtr.Zero); // a message makes the thread load the DLL now
    }
    tray = t;
    Program.Log("explorer hook: in Explorer (" + threads.Count + " thread" + (threads.Count == 1 ? "" : "s") + ")");
  }
}

// ---------------------------------------------------------------- shell: tray host, appbar, keyboard hook, minimize
public class TrayIcon { public string id { get; set; } public string tip { get; set; } public string icon { get; set; } }

static class Shell {
  public static long Self;
  delegate IntPtr WndProcD(IntPtr h, uint m, IntPtr w, IntPtr l);
  delegate void WinEventD(IntPtr hook, uint ev, IntPtr hwnd, int obj, int child, uint thread, uint time);
  delegate IntPtr KbProcD(int code, IntPtr w, IntPtr l);
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  struct WNDCLASS { public uint style; public IntPtr lpfnWndProc; public int cbClsExtra, cbWndExtra; public IntPtr hInstance, hIcon, hCursor, hbrBackground; public string lpszMenuName; public string lpszClassName; }
  struct MSG { public IntPtr hwnd; public uint message; public IntPtr wParam, lParam; public uint time; public int x, y; }
  struct KBD { public uint vkCode, scanCode, flags, time; public IntPtr extra; }
  struct SHELLHOOKINFO { public IntPtr hwnd; public RECT rc; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern ushort RegisterClass(ref WNDCLASS wc);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr CreateWindowEx(int ex, string cls, string name, int style, int x, int y, int w, int h, IntPtr parent, IntPtr menu, IntPtr inst, IntPtr param);
  [DllImport("user32.dll")] static extern IntPtr DefWindowProc(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern int GetMessage(out MSG m, IntPtr h, uint a, uint b);
  [DllImport("user32.dll")] static extern bool TranslateMessage(ref MSG m);
  [DllImport("user32.dll")] static extern IntPtr DispatchMessage(ref MSG m);
  [DllImport("user32.dll")] static extern IntPtr SetTimer(IntPtr h, IntPtr id, uint ms, IntPtr fn);
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr GetModuleHandle(string n);
  [DllImport("user32.dll")] static extern IntPtr SetWinEventHook(uint min, uint max, IntPtr mod, WinEventD cb, uint pid, uint tid, uint flags);
  [DllImport("user32.dll")] static extern IntPtr SetWindowsHookEx(int id, KbProcD fn, IntPtr mod, uint tid);
  [DllImport("user32.dll")] static extern IntPtr CallNextHookEx(IntPtr h, int code, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern bool UnhookWindowsHookEx(IntPtr h);
  static IntPtr kbHook = IntPtr.Zero; static int timerTicks;
  [DllImport("user32.dll")] static extern bool RegisterShellHookWindow(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool SetProp(IntPtr h, string name, IntPtr data);
  [DllImport("user32.dll", EntryPoint = "ChangeWindowMessageFilterEx")] static extern bool AllowMsg(IntPtr h, uint msg, uint action, IntPtr info);
  static IntPtr band = IntPtr.Zero, hookTarget = IntPtr.Zero;

  static WndProcD wndProc; static WinEventD evProc; static KbProcD kbProc;
  static IntPtr me = IntPtr.Zero;
  static volatile bool lowered;
  static uint shellMsg;
  public static volatile int StartPresses, AppKeySeq, AppKey;
  public static volatile bool HotKeysOn = true, KbHookOn = true;
  public static readonly ConcurrentQueue<string> HotKeys = new ConcurrentQueue<string>();
  static readonly Dictionary<uint, string> hot = new Dictionary<uint, string> { { 0x41, "A" }, { 0x4E, "N" }, { 0x56, "V" }, { 0x53, "S" }, { 0x51, "S" } }; // Win+S and Win+Q: search
  [DllImport("user32.dll")] static extern short GetAsyncKeyState(int vk);
  static bool Mods() { return (GetAsyncKeyState(0x10) & 0x8000) != 0 || (GetAsyncKeyState(0x11) & 0x8000) != 0 || (GetAsyncKeyState(0x12) & 0x8000) != 0; }

  public static void Start() {
    var t = new Thread(Run); t.IsBackground = true; t.SetApartmentState(ApartmentState.STA); t.Start();
  }
  static void Run() {
    var inst = GetModuleHandle(null);
    wndProc = WndProc;
    var wc = new WNDCLASS { lpfnWndProc = Marshal.GetFunctionPointerForDelegate(wndProc), hInstance = inst, lpszClassName = "Shell_TrayWnd" };
    RegisterClass(ref wc);
    me = CreateWindowEx(0x8 | 0x80, "Shell_TrayWnd", "", unchecked((int)0x80000000), 0, 0, 0, 0, IntPtr.Zero, IntPtr.Zero, inst, IntPtr.Zero);
    KeepOnTop();
    SetTimer(me, new IntPtr(1), 2000, IntPtr.Zero);
    // ITaskbarList3 (progress on taskbar buttons) talks to the window named in the tray's "TaskbandHWND" property
    var wb = new WNDCLASS { lpfnWndProc = Marshal.GetFunctionPointerForDelegate(wndProc), hInstance = inst, lpszClassName = "MSTaskSwWClass" };
    RegisterClass(ref wb);
    band = CreateWindowEx(0x80, "MSTaskSwWClass", "", 0, 0, 0, 0, 0, IntPtr.Zero, IntPtr.Zero, inst, IntPtr.Zero);
    if (band != IntPtr.Zero) SetProp(me, "TaskbandHWND", band);
    // NimbusHook.dll, inside Explorer, sends the Windows key here (see ExplorerHook)
    var wt = new WNDCLASS { lpfnWndProc = Marshal.GetFunctionPointerForDelegate(wndProc), hInstance = inst, lpszClassName = "NimbusHookTarget" };
    RegisterClass(ref wt);
    hookTarget = CreateWindowEx(0x80, "NimbusHookTarget", "", 0, 0, 0, 0, 0, IntPtr.Zero, IntPtr.Zero, inst, IntPtr.Zero);
    ExplorerHook.Init(hookTarget);
    // when Nimbus runs with more rights than an app (started by the installer as administrator), Windows drops the app's
    // tray and taskbar-button messages unless they're allowed explicitly
    foreach (uint msg in new uint[] { 0x4A, 0x400 + 64, 0x400 + 65, 0x400 + 79, 0x400 + 85 }) { AllowMsg(me, msg, 1, IntPtr.Zero); AllowMsg(band, msg, 1, IntPtr.Zero); }
    shellMsg = N.RegisterWindowMessage("SHELLHOOK");
    RegisterShellHookWindow(me);
    evProc = OnWinEvent;
    SetWinEventHook(0x8002, 0x8002, IntPtr.Zero, evProc, 0, 0, 0x2); // window shown
    SetWinEventHook(0x0003, 0x0003, IntPtr.Zero, evProc, 0, 0, 0x2); // foreground change
    kbProc = KbHook;
    kbHook = SetWindowsHookEx(13, kbProc, inst, 0);
    // apps register their tray icons again: now we receive them (and forward them to Explorer)
    N.PostMessage(new IntPtr(0xffff), N.RegisterWindowMessage("TaskbarCreated"), IntPtr.Zero, IntPtr.Zero);
    MSG m;
    while (GetMessage(out m, IntPtr.Zero, 0, 0) > 0) { TranslateMessage(ref m); DispatchMessage(ref m); }
  }
  // Shell_NotifyIcon and SHAppBarMessage go to the first Shell_TrayWnd in Z order
  static void KeepOnTop() { N.SetWindowPos(me, new IntPtr(-1), 0, 0, 0, 0, 0x1 | 0x2 | 0x10); }
  public static void ToExplorer(Action a) {
    if (me != IntPtr.Zero) { lowered = true; N.SetWindowPos(me, new IntPtr(1), 0, 0, 0, 0, 0x1 | 0x2 | 0x10); }
    try { a(); } finally { if (me != IntPtr.Zero) { lowered = false; KeepOnTop(); } }
  }

  static IntPtr WndProc(IntPtr h, uint m, IntPtr w, IntPtr l) {
    if (m == 0x113) {
      if (!lowered) KeepOnTop(); Tray.Cleanup(); ExplorerHook.Update();
      timerTicks++;
      // apps that were still starting when Nimbus asked for their tray icons get asked once more
      if (timerTicks == 6) N.PostMessage(new IntPtr(0xffff), N.RegisterWindowMessage("TaskbarCreated"), IntPtr.Zero, IntPtr.Zero);
      // Windows quietly drops a keyboard hook that was slow to answer (often while a game is running): put it back every
      // 20 s; in safe mode it's removed
      if (!KbHookOn && kbHook != IntPtr.Zero) { UnhookWindowsHookEx(kbHook); kbHook = IntPtr.Zero; Program.Log("keyboard hook off"); }
      else if (KbHookOn && (kbHook == IntPtr.Zero || timerTicks % 10 == 0)) { var old = kbHook; kbHook = SetWindowsHookEx(13, kbProc, Marshal.GetHINSTANCE(typeof(Shell).Module), 0); if (old != IntPtr.Zero) UnhookWindowsHookEx(old); }
      return IntPtr.Zero;
    }
    if (shellMsg != 0 && m == shellMsg) {
      long code = w.ToInt64() & 0xFFFF;
      if (code == 0x8006) Live.Attention(l.ToInt64(), true);                  // HSHELL_FLASH: the app wants attention
      else if (code == 4 || code == 0x8004) Live.Attention(l.ToInt64(), false); // activated
      return MinRect(w, l);
    }
    if (h == hookTarget && h != IntPtr.Zero) {
      if (m == 0x8001 && Taskbar.Hidden) StartPresses++; // Windows key or Ctrl+Esc, caught inside Explorer
      return DefWindowProc(h, m, w, l);
    }
    if (h == band && h != IntPtr.Zero) {
      if (m == 0x400 + 64) Live.SetProgress(w.ToInt64(), -1, l.ToInt64()); // SetProgressValue
      else if (m == 0x400 + 65) Live.SetProgress(w.ToInt64(), l.ToInt32(), -1); // SetProgressState
      else if (m == 0x400 + 79) Live.SetOverlay(w.ToInt64(), l); // SetOverlayIcon (icon; +85 brings its description): Discord's unread badge, etc.
      else if (m >= 0x400) Live.Note(m);
      return IntPtr.Zero;
    }
    if (m == 0x4A) {
      Tray.FromCopyData(l);
      IntPtr ex = Taskbar.Primary(), res;
      if (ex != IntPtr.Zero && N.SendMessageTimeout(ex, m, w, l, 2, 2000, out res) != IntPtr.Zero) return res;
      return new IntPtr(1);
    }
    return DefWindowProc(h, m, w, l);
  }

  // Windows' own Start or Search opened anyway (the key went to an app running as administrator, which the keyboard
  // hook can't see): close it and open Nimbus instead. Not when Nimbus itself asked for Windows' Start.
  public static DateTime AllowStartUntil;
  static void StartFallback(IntPtr hwnd) {
    if (!KbHookOn) return; // the Windows key belongs to Windows again (safe mode)
    if (DateTime.UtcNow < AllowStartUntil) return;
    uint pid; N.GetWindowThreadProcessId(hwnd, out pid);
    string exe = System.IO.Path.GetFileName(N.ExePath(pid)).ToLowerInvariant();
    bool start = exe == "startmenuexperiencehost.exe", search = exe == "searchhost.exe" || exe == "searchapp.exe";
    if (!start && !(search && HotKeysOn)) return;
    N.keybd_event(0x1B, 0, 0, UIntPtr.Zero); N.keybd_event(0x1B, 0, 2, UIntPtr.Zero); // Esc closes it
    Program.Log("Windows " + (start ? "Start" : "Search") + " opened behind Nimbus's back: showing Nimbus instead");
    if (start) StartPresses++; else HotKeys.Enqueue("S");
  }
  static void OnWinEvent(IntPtr hook, uint ev, IntPtr hwnd, int obj, int child, uint thread, uint time) {
    if (!Taskbar.Hidden || obj != 0) return;
    if (ev == 0x0003) { try { StartFallback(hwnd); } catch { } }
    if (ev == 0x8002) { string c = N.ClassOf(hwnd); if (c != "Shell_TrayWnd" && c != "Shell_SecondaryTrayWnd") return; }
    Taskbar.KeepHidden();
  }

  // Windows key alone → Nimbus Start; Win+1…9 → dock apps; Win+A/N/V → panels. Other combinations go to Windows.
  static bool winDown, winAlone;
  static IntPtr KbHook(int code, IntPtr w, IntPtr l) {
    if (code >= 0 && Taskbar.Hidden) {
      var k = (KBD)Marshal.PtrToStructure(l, typeof(KBD));
      int msg = w.ToInt32();
      bool down = msg == 0x100 || msg == 0x104, up = msg == 0x101 || msg == 0x105;
      bool isWin = k.vkCode == 0x5B || k.vkCode == 0x5C, digit = k.vkCode >= 0x31 && k.vkCode <= 0x39;
      if (Live.Osd && k.vkCode >= 0xAD && k.vkCode <= 0xAF) {
        // volume keys: Nimbus changes the volume and shows it, Windows' own pop-up doesn't appear.
        // Injected ones too: keyboard software (Logitech G Hub, Razer…) sends the volume keys that way
        if (down) { uint vk = k.vkCode; ThreadPool.QueueUserWorkItem((_) => Live.VolumeKey(vk)); }
        return new IntPtr(1);
      }
      if ((k.flags & 0x10) == 0) {
        if (isWin && down) { if (!winDown) { winDown = true; winAlone = true; } }
        else if (winDown && digit) {
          winAlone = false;
          if (down) { Mask(); AppKey = (int)k.vkCode - 0x30; AppKeySeq++; }
          return new IntPtr(1);
        }
        else if (winDown && HotKeysOn && hot.ContainsKey(k.vkCode) && !Mods()) {
          // Win+A, Win+N, Win+V, Win+S open Nimbus panels (Controls, Notifications, Clipboard, Start search)
          winAlone = false;
          if (down) { Mask(); HotKeys.Enqueue(hot[k.vkCode]); }
          return new IntPtr(1);
        }
        else if (down) winAlone = false;
        else if (isWin && up && winDown) {
          winDown = false;
          if (winAlone) { Mask(); N.keybd_event((byte)k.vkCode, 0, 2, UIntPtr.Zero); StartPresses++; return new IntPtr(1); }
        }
      }
    }
    return CallNextHookEx(IntPtr.Zero, code, w, l);
  }
  // a neutral key: Windows sees a combination and doesn't open its own Start
  static void Mask() { N.keybd_event(0xE8, 0, 0, UIntPtr.Zero); N.keybd_event(0xE8, 0, 2, UIntPtr.Zero); }

  // minimize animation towards the app's icon in the dock
  static readonly Dictionary<long, RECT> minRects = new Dictionary<long, RECT>();
  static RECT defRect; static bool hasDef;
  public static void SetMinRects(long[] hws, long[] r, long[] d) {
    lock (minRects) {
      minRects.Clear();
      for (int i = 0; i < hws.Length && i * 4 + 3 < r.Length; i++)
        minRects[hws[i]] = new RECT { left = (int)r[i * 4], top = (int)r[i * 4 + 1], right = (int)r[i * 4 + 2], bottom = (int)r[i * 4 + 3] };
      hasDef = d.Length == 4;
      if (hasDef) defRect = new RECT { left = (int)d[0], top = (int)d[1], right = (int)d[2], bottom = (int)d[3] };
    }
  }
  static IntPtr MinRect(IntPtr w, IntPtr l) {
    if ((w.ToInt64() & 0x7FFF) != 5 || l == IntPtr.Zero) return IntPtr.Zero; // HSHELL_GETMINRECT
    var info = (SHELLHOOKINFO)Marshal.PtrToStructure(l, typeof(SHELLHOOKINFO));
    RECT r; bool found;
    lock (minRects) { found = minRects.TryGetValue(info.hwnd.ToInt64(), out r); if (!found && hasDef) { r = defRect; found = true; } }
    if (!found) return IntPtr.Zero;
    info.rc = r;
    Marshal.StructureToPtr(info, l, false);
    return new IntPtr(1);
  }

  // reserved band at the bottom (like the taskbar): maximized windows stop above the dock
  static bool appbar;
  public static object AppBar(int left, int right, int bottom, int height) {
    var d = new Taskbar.APPBARDATA(); d.cbSize = Marshal.SizeOf(d); d.hWnd = new IntPtr(Self); d.uCallbackMessage = 0x8000 + 77;
    ToExplorer(() => {
      if (!appbar) { Taskbar.SHAppBarMessage(0, ref d); appbar = true; }
      d.uEdge = 3; d.rc.left = left; d.rc.right = right; d.rc.bottom = bottom; d.rc.top = bottom - height;
      Taskbar.SHAppBarMessage(2, ref d);
      d.rc.top = d.rc.bottom - height;
      Taskbar.SHAppBarMessage(3, ref d);
    });
    return new Dictionary<string, object> { { "top", d.rc.top }, { "bottom", d.rc.bottom } };
  }
  public static void AppBarRemove() {
    if (!appbar || Self == 0) return;
    var d = new Taskbar.APPBARDATA(); d.cbSize = Marshal.SizeOf(d); d.hWnd = new IntPtr(Self);
    ToExplorer(() => Taskbar.SHAppBarMessage(1, ref d));
    appbar = false;
  }
}

// ---------------------------------------------------------------- tray (notification area)
static class Tray {
  struct COPYDATASTRUCT { public IntPtr dwData; public int cbData; public IntPtr lpData; }
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  struct NOTIFYICONDATA {
    public int cbSize; public uint hWnd; public uint uID; public uint uFlags; public uint uCallbackMessage; public uint hIcon;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string szTip;
    public uint dwState; public uint dwStateMask;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)] public string szInfo;
    public uint uVersion;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)] public string szInfoTitle;
    public uint dwInfoFlags; public Guid guidItem; public uint hBalloonIcon;
  }
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  struct SHELLTRAYDATA { public int dwSignature; public uint dwMessage; public NOTIFYICONDATA nid; }
  class Item { public uint hwnd, uid, cb, version, pid; public string tip = "", icon; public bool hidden; }

  static readonly Dictionary<string, Item> items = new Dictionary<string, Item>();
  public static volatile int Version;

  public static void FromCopyData(IntPtr l) {
    try {
      var cds = (COPYDATASTRUCT)Marshal.PtrToStructure(l, typeof(COPYDATASTRUCT));
      if (cds.dwData.ToInt64() != 1 || cds.cbData < Marshal.SizeOf(typeof(SHELLTRAYDATA))) return;
      var d = (SHELLTRAYDATA)Marshal.PtrToStructure(cds.lpData, typeof(SHELLTRAYDATA));
      Handle(d);
    } catch { }
  }
  static void Handle(SHELLTRAYDATA d) {
    var n = d.nid;
    string k = (n.uFlags & 0x20) != 0 ? n.guidItem.ToString() : n.hWnd + ":" + n.uID;
    lock (items) {
      Item it; items.TryGetValue(k, out it);
      if (d.dwMessage == 2) { if (items.Remove(k)) Version++; return; }
      if (d.dwMessage == 4) { if (it != null) it.version = n.uVersion; return; }
      if (d.dwMessage != 0 && d.dwMessage != 1) return;
      if (it == null) {
        // an icon added before Nimbus started that only gets updated now: it counts as new (if it brings its picture)
        if (d.dwMessage == 1 && ((n.uFlags & 0x2) == 0 || n.hIcon == 0)) return;
        it = new Item { hwnd = n.hWnd, uid = n.uID };
        uint pid; N.GetWindowThreadProcessId(new IntPtr(n.hWnd), out pid); it.pid = pid;
        items[k] = it;
        try { Program.Log("tray: + " + Path.GetFileName(N.ExePath(pid))); } catch { }
      }
      it.hwnd = n.hWnd; it.uid = n.uID;
      if ((n.uFlags & 0x1) != 0) it.cb = n.uCallbackMessage;
      if ((n.uFlags & 0x2) != 0 && n.hIcon != 0) it.icon = Icons.FromHandle(new IntPtr(n.hIcon));
      if ((n.uFlags & 0x4) != 0) it.tip = n.szTip ?? "";
      if ((n.uFlags & 0x8) != 0 && (n.dwStateMask & 1) != 0) it.hidden = (n.dwState & 1) != 0;
      Version++;
    }
  }
  public static void Cleanup() {
    lock (items) {
      var dead = items.Where(kv => !N.IsWindow(new IntPtr(kv.Value.hwnd))).Select(kv => kv.Key).ToList();
      foreach (var k in dead) items.Remove(k);
      if (dead.Count > 0) Version++;
    }
  }
  public static List<TrayIcon> List() {
    List<KeyValuePair<string, Item>> snap;
    lock (items) snap = items.Where(kv => !kv.Value.hidden && kv.Value.icon != null).ToList();
    // sharp executable icon when available (the tray one is usually 16 px); not for system processes
    return snap.Select(kv => new TrayIcon { id = kv.Key, tip = kv.Value.tip, icon = Icons.ForProcess(kv.Value.pid) ?? kv.Value.icon }).ToList();
  }
  public static void Click(string id, string button) {
    Item it;
    lock (items) { if (!items.TryGetValue(id, out it)) return; }
    IntPtr hw = new IntPtr(it.hwnd);
    N.AllowSetForegroundWindow(it.pid);
    Win.ForceForeground(hw);
    POINT p; N.GetCursorPos(out p);
    uint[] msgs = button == "right" ? new uint[] { 0x204, 0x205, 0x7B } : button == "double" ? new uint[] { 0x203, 0x202 } : new uint[] { 0x201, 0x202, 0x400 };
    foreach (uint msg in msgs) {
      if (it.version >= 4) N.PostMessage(hw, it.cb, new IntPtr((p.x & 0xFFFF) | (p.y << 16)), new IntPtr((int)((msg & 0xFFFF) | (it.uid << 16))));
      else if (msg != 0x7B && msg != 0x400) N.PostMessage(hw, it.cb, new IntPtr(it.uid), new IntPtr(msg));
    }
  }
}

// ---------------------------------------------------------------- watcher (windows, full screen, tray, keys)
// ---------------------------------------------------------------- live state: attention, progress, volume, audio meter, snapping
[Guid("C02216F6-8C67-4B5B-9D00-D008E73E0064"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioMeterInformation { int GetPeakValue(out float peak); }
static class Live {
  public static volatile bool Osd, MeterOn;
  static readonly HashSet<long> attn = new HashSet<long>();
  static readonly Dictionary<long, int[]> progress = new Dictionary<long, int[]>(); // hwnd → {state, value 0..1000}
  static volatile int attnVer, progVer;
  static int sentAttn = -1, sentProg = -1, lastVol = -1; static bool lastMute;

  public static void Attention(long hw, bool on) {
    lock (attn) { if (on ? attn.Add(hw) : attn.Remove(hw)) attnVer++; }
  }
  public static void SetProgress(long hw, int state, long value) {
    lock (progress) {
      int[] p; if (!progress.TryGetValue(hw, out p)) { p = new[] { 2, 0 }; progress[hw] = p; }
      if (state >= 0) p[0] = state;
      if (value >= 0) p[1] = (int)Math.Min(1000, value * 1000 / 0xFFFE);
      if (p[0] == 0) progress.Remove(hw);
      progVer++;
    }
  }
  // badge icons apps put on their taskbar button (ITaskbarList3::SetOverlayIcon)
  static readonly Dictionary<long, string> overlays = new Dictionary<long, string>();
  static volatile int ovlVer; static int sentOvl = -1;
  public static void SetOverlay(long hw, IntPtr icon) {
    string png = icon == IntPtr.Zero ? null : Icons.FromHandle(icon);
    lock (overlays) { if (png == null) overlays.Remove(hw); else overlays[hw] = png; ovlVer++; }
  }
  static readonly HashSet<uint> noted = new HashSet<uint>();
  public static void Note(uint m) { lock (noted) if (noted.Add(m)) Program.Log("taskbar message " + (m - 0x400) + " (WM_USER+n)"); }
  public static void VolumeKey(uint vk) {
    try {
      if (vk == 0xAD) Audio.Mute = !Audio.Mute;
      else { float v = Audio.Volume + (vk == 0xAF ? .02f : -.02f); Audio.Volume = (float)Math.Round(Math.Max(0, Math.Min(1, v)) * 50) / 50; if (Audio.Mute) Audio.Mute = false; }
    } catch (Exception e) { Program.Log("volume key: " + e.Message); }
  }

  // called by the watcher every 120 ms
  public static void Tick(int tick) {
    var fg = N.GetForegroundWindow().ToInt64();
    lock (attn) { if (attn.RemoveWhere(h => h == fg || !N.IsWindow(new IntPtr(h))) > 0) attnVer++; }
    if (attnVer != sentAttn) { sentAttn = attnVer; long[] a; lock (attn) a = attn.ToArray(); Program.Send(Watch.Ev("attention", a)); }
    if (tick % 8 == 0) lock (progress) { foreach (var h in progress.Keys.Where(h => !N.IsWindow(new IntPtr(h))).ToList()) { progress.Remove(h); progVer++; } }
    if (progVer != sentProg) {
      sentProg = progVer; var list = new List<object>();
      lock (progress) foreach (var kv in progress) list.Add(new Dictionary<string, object> { { "hwnd", kv.Key }, { "state", kv.Value[0] }, { "value", kv.Value[1] } });
      Program.Send(Watch.Ev("progress", list));
    }
    if (ovlVer != sentOvl) {
      sentOvl = ovlVer; var list = new List<object>();
      lock (overlays) foreach (var kv in overlays.ToList()) { if (!N.IsWindow(new IntPtr(kv.Key))) { overlays.Remove(kv.Key); continue; } list.Add(new Dictionary<string, object> { { "hwnd", kv.Key }, { "icon", kv.Value } }); }
      Program.Send(Watch.Ev("overlays", list));
    }
    if (tick % 2 == 0) {
      try {
        int v = (int)Math.Round(Audio.Volume * 100); bool m = Audio.Mute;
        if (v != lastVol || m != lastMute) { bool first = lastVol < 0; lastVol = v; lastMute = m; if (!first) Program.Send(Watch.Ev("volume", new Dictionary<string, object> { { "vol", v }, { "mute", m } })); }
      } catch { }
    }
  }

  // level of what's playing, ~20 times a second while the dock shows a visualizer
  public static void StartMeter() { var t = new Thread(MeterLoop); t.IsBackground = true; t.Start(); }
  static void MeterLoop() {
    IAudioMeterInformation meter = null; int fails = 0;
    while (true) {
      if (!MeterOn) { meter = null; Thread.Sleep(250); continue; }
      try {
        if (meter == null) { var iid = typeof(IAudioMeterInformation).GUID; object o; Marshal.ThrowExceptionForHR(Audio.Default().Activate(ref iid, 23, IntPtr.Zero, out o)); meter = (IAudioMeterInformation)o; }
        float p; meter.GetPeakValue(out p);
        Program.Send(Watch.Ev("peak", Math.Round(p, 3)));
        fails = 0;
      } catch { meter = null; if (++fails > 5) Thread.Sleep(2000); }
      Thread.Sleep(50);
    }
  }

  // snap a window: left / right half, maximize, or move it to the next screen
  public static void Snap(long hw, string where) {
    IntPtr h = new IntPtr(hw);
    if (!N.IsWindow(h)) return;
    bool wasMax = N.IsZoomed(h);
    var mi = new N.MONITORINFO(); mi.cbSize = Marshal.SizeOf(mi);
    N.GetMonitorInfo(N.MonitorFromWindow(h, 2), ref mi);
    if (where == "max") { N.ShowWindow(h, 3); Win.ForceForeground(h); return; }
    if (where == "next") {
      var mons = new List<N.MONITORINFO>();
      EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, (IntPtr m, IntPtr dc, ref RECT r, IntPtr d) => { var x = new N.MONITORINFO(); x.cbSize = Marshal.SizeOf(x); N.GetMonitorInfo(m, ref x); mons.Add(x); return true; }, IntPtr.Zero);
      if (mons.Count < 2) return;
      int i = mons.FindIndex(x => x.rcMonitor.left == mi.rcMonitor.left && x.rcMonitor.top == mi.rcMonitor.top);
      var to = mons[(i + 1) % mons.Count];
      N.ShowWindow(h, 9);
      RECT wr; N.GetWindowRect(h, out wr);
      int w = Math.Min(wr.right - wr.left, to.rcWork.right - to.rcWork.left), ht = Math.Min(wr.bottom - wr.top, to.rcWork.bottom - to.rcWork.top);
      int x0 = to.rcWork.left + (wr.left - mi.rcWork.left) * (to.rcWork.right - to.rcWork.left - w) / Math.Max(1, mi.rcWork.right - mi.rcWork.left - w);
      int y0 = to.rcWork.top + (wr.top - mi.rcWork.top) * (to.rcWork.bottom - to.rcWork.top - ht) / Math.Max(1, mi.rcWork.bottom - mi.rcWork.top - ht);
      N.SetWindowPos(h, IntPtr.Zero, Math.Max(to.rcWork.left, x0), Math.Max(to.rcWork.top, y0), w, ht, 0x4 | 0x10);
      if (wasMax) N.ShowWindow(h, 3);
      Win.ForceForeground(h);
      return;
    }
    var a = mi.rcWork; int half = (a.right - a.left) / 2;
    N.ShowWindow(h, 9);
    int left = where == "left" ? a.left : a.left + half;
    N.SetWindowPos(h, IntPtr.Zero, left, a.top, half, a.bottom - a.top, 0x4 | 0x10);
    Win.ForceForeground(h);
  }
  delegate bool MonEnum(IntPtr m, IntPtr dc, ref RECT r, IntPtr d);
  [DllImport("user32.dll")] static extern bool EnumDisplayMonitors(IntPtr dc, IntPtr clip, MonEnum cb, IntPtr d);
}

// If Nimbus stops answering (its main process frozen: the dock no longer reacts to clicks), restart it.
// Nimbus pings every few seconds; a sleep/hibernate pause is not counted as a freeze.
static class Watchdog {
  static DateTime last = DateTime.UtcNow; static int pid; static string exe; static bool started;
  [DllImport("kernel32.dll")] static extern bool GetSystemTimes(out long idle, out long kernel, out long user);
  public static volatile bool Restarting;
  public static void Relaunch() {
    if (!Restarting) return;
    Thread.Sleep(1500);
    try { System.Diagnostics.Process.Start(exe, "--restarted"); } catch (Exception ex) { Program.Log("watchdog: " + ex.Message); }
  }
  public static void Ping() { last = DateTime.UtcNow; }
  public static void Start(int p, string e) {
    if (started || p <= 0 || string.IsNullOrEmpty(e)) return;
    started = true; pid = p; exe = e; last = DateTime.UtcNow;
    var t = new Thread(() => {
      var tick = DateTime.UtcNow;
      long i0, k0, u0; GetSystemTimes(out i0, out k0, out u0);
      while (true) {
        Thread.Sleep(5000);
        var now = DateTime.UtcNow;
        // a starved system (a game compiling shaders, everything at 100%) isn't Nimbus being stuck: the silence only
        // counts while the processor has room to spare and this thread itself woke up on time
        long i1, k1, u1; GetSystemTimes(out i1, out k1, out u1);
        long busy = (k1 - k0) + (u1 - u0), idle = i1 - i0; i0 = i1; k0 = k1; u0 = u1;
        bool saturated = busy > 0 && idle * 100 / busy < 8;
        double late = (now - tick).TotalSeconds;
        if (late > 30) last = now; // the PC was asleep
        else if (late > 8 || saturated) last = last.AddSeconds(Math.Min(5, (now - last).TotalSeconds)); // overloaded: wait longer
        tick = now;
        if ((now - last).TotalSeconds < 45) continue;
        // killed first, logged after: the log shares the pipe to Nimbus, which may be full while Nimbus is stuck
        Restarting = true; // the helper's exit path starts Nimbus again once the old one is gone
        string err = null;
        try { System.Diagnostics.Process.GetProcessById(pid).Kill(); } catch (Exception ex) { err = ex.Message; }
        Program.Log("watchdog: Nimbus stopped responding, restarted it" + (err != null ? " (" + err + ")" : ""));
        return;
      }
    });
    t.IsBackground = true; t.Start();
  }
}

// mouse buttons pressed anywhere while a Nimbus panel is open, so a click outside closes it
// (polled, not hooked: a low-level mouse hook can make the cursor stutter)
static class ClickWatch {
  public static volatile bool On;
  [DllImport("user32.dll")] static extern short GetAsyncKeyState(int vk);
  public static void Start() { var t = new Thread(Loop); t.IsBackground = true; t.Start(); }
  static void Loop() {
    int was = 0;
    while (true) {
      Thread.Sleep(On ? 10 : 150);
      // 1 = left, 2 = right, 4 = middle
      int down = ((GetAsyncKeyState(0x01) & 0x8000) != 0 ? 1 : 0) | ((GetAsyncKeyState(0x02) & 0x8000) != 0 ? 2 : 0) | ((GetAsyncKeyState(0x04) & 0x8000) != 0 ? 4 : 0);
      int pressed = down & ~was;
      if (On && pressed != 0) { POINT p; N.GetCursorPos(out p); Program.Send(Watch.Ev("mousedown", new Dictionary<string, object> { { "x", p.x }, { "y", p.y }, { "b", pressed } })); }
      was = down;
    }
  }
}

// the cursor moved: Nimbus's main process checks where it is only then, instead of polling all the time
static class CursorWatch {
  public static void Start() { var t = new Thread(Loop); t.IsBackground = true; t.Priority = ThreadPriority.AboveNormal; t.Start(); }
  static void Loop() {
    int lx = int.MinValue, ly = 0;
    while (true) {
      Thread.Sleep(16);
      POINT p; if (!N.GetCursorPos(out p) || (p.x == lx && p.y == ly)) continue;
      lx = p.x; ly = p.y;
      Program.Send(Watch.Ev("cursor", null));
    }
  }
}

static class Watch {
  public static int[] Zone;
  public static void Start() {
    ClickWatch.Start();
    CursorWatch.Start();
    Live.StartMeter();
    var t = new Thread(Loop); t.IsBackground = true; t.Start();
  }
  static void Loop() {
    string lastWins = ""; int trayVer = -1, startVer = 0, appVer = 0, tick = 0; bool fs = false, cov = false;
    uint clipSeq = N.GetClipboardSequenceNumber(); string desk = "";
    while (true) {
      try {
        Taskbar.KeepHidden();
        Win.Track();
        bool f = Win.Fullscreen(); if (f != fs) { fs = f; Program.Send(Ev("fullscreen", f)); }
        bool c = Win.Covers(Zone); if (c != cov) { cov = c; Program.Send(Ev("covered", c)); }
        string w = Json.Write(Win.List()); if (w != lastWins) { lastWins = w; Program.Send(Ev("windows", new Json.Raw(w))); }
        if (Tray.Version != trayVer) { trayVer = Tray.Version; Program.Send(Ev("tray", Tray.List())); }
        if (Shell.StartPresses != startVer) { startVer = Shell.StartPresses; Program.Send(Ev("startkey", null)); }
        if (Shell.AppKeySeq != appVer) { appVer = Shell.AppKeySeq; Program.Send(Ev("appkey", Shell.AppKey)); }
        string hk; while (Shell.HotKeys.TryDequeue(out hk)) Program.Send(Ev("winkey", hk));
        uint cs = N.GetClipboardSequenceNumber(); if (cs != clipSeq) { clipSeq = cs; Program.Send(Ev("clip", null)); }
        Live.Tick(tick);
        if (++tick % 6 == 0) { string d = Json.Write(Desktops.State()); if (d != desk) { desk = d; Program.Send(Ev("desktops", new Json.Raw(d))); } }
      } catch (Exception e) { Program.Log("watch: " + e.Message); }
      Thread.Sleep(120);
    }
  }
  public static Dictionary<string, object> Ev(string name, object data) { return new Dictionary<string, object> { { "event", name }, { "data", data } }; }
}

// ---------------------------------------------------------------- icons
static class Icons {
  [StructLayout(LayoutKind.Sequential)] struct SIZE { public int cx, cy; }
  [StructLayout(LayoutKind.Sequential)] struct BITMAP { public int bmType, bmWidth, bmHeight, bmWidthBytes; public ushort bmPlanes, bmBitsPixel; public IntPtr bmBits; }
  [StructLayout(LayoutKind.Sequential)] struct DIB {
    public BITMAP bm; public int biSize, biWidth, biHeight; public ushort biPlanes, biBitCount;
    public uint biCompression, biSizeImage; public int biXPels, biYPels; public uint biClrUsed, biClrImportant;
    public uint bf0, bf1, bf2; public IntPtr dshSection; public uint dsOffset;
  }
  [ComImport, Guid("bcc18b79-ba16-442f-80c4-8a59c30c463b"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
  interface IShellItemImageFactory { [PreserveSig] int GetImage(SIZE size, int flags, out IntPtr phbm); }
  [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = false)]
  static extern void SHCreateItemFromParsingName(string path, IntPtr pbc, [MarshalAs(UnmanagedType.LPStruct)] Guid riid, [MarshalAs(UnmanagedType.Interface)] out IShellItemImageFactory ppv);
  [DllImport("gdi32.dll")] static extern int GetObject(IntPtr h, int size, out DIB dib);
  [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr h);

  static string Png(Bitmap b) {
    using (var ms = new MemoryStream()) { b.Save(ms, ImageFormat.Png); return "data:image/png;base64," + Convert.ToBase64String(ms.ToArray()); }
  }
  public static string FromHandle(IntPtr h) {
    try { using (var ic = Icon.FromHandle(h)) using (var b = ic.ToBitmap()) return Png(b); } catch { return null; }
  }
  // .exe: extracted from resources at the exact size (sharp); otherwise from the shell (shortcuts, Store apps)
  public static string Best(string path, int size) {
    if (path.EndsWith(".exe", StringComparison.OrdinalIgnoreCase) && File.Exists(path)) {
      var s = Extract(path, size); if (s != null) return s;
    }
    return Shell(path, size);
  }
  static string Extract(string path, int size) {
    var arr = new IntPtr[1]; var ids = new uint[1];
    uint got = N.PrivateExtractIcons(path, 0, size, size, arr, ids, 1, 0);
    if (got == 0 || got == 0xFFFFFFFF || arr[0] == IntPtr.Zero) return null;
    try { return FromHandle(arr[0]); } finally { N.DestroyIcon(arr[0]); }
  }
  static readonly ConcurrentDictionary<string, string> procIcons = new ConcurrentDictionary<string, string>();
  public static string ForProcess(uint pid) {
    string exe = N.ExePath(pid);
    if (string.IsNullOrEmpty(exe) || !File.Exists(exe)) return null;
    if (exe.StartsWith(Environment.GetFolderPath(Environment.SpecialFolder.Windows), StringComparison.OrdinalIgnoreCase)) return null;
    return procIcons.GetOrAdd(exe, e => Extract(e, 48));
  }
  static string Shell(string path, int size) {
    IShellItemImageFactory f;
    SHCreateItemFromParsingName(path, IntPtr.Zero, typeof(IShellItemImageFactory).GUID, out f);
    IntPtr hbm;
    if (f.GetImage(new SIZE { cx = size, cy = size }, 0x1 | 0x4, out hbm) != 0) return null;
    try {
      DIB dib; GetObject(hbm, Marshal.SizeOf(typeof(DIB)), out dib);
      int w = dib.bm.bmWidth, h = Math.Abs(dib.bm.bmHeight);
      var px = new byte[dib.bm.bmWidthBytes * h];
      Marshal.Copy(dib.bm.bmBits, px, 0, px.Length);
      using (var img = new Bitmap(w, h, PixelFormat.Format32bppPArgb)) {
        var data = img.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.WriteOnly, PixelFormat.Format32bppPArgb);
        for (int y = 0; y < h; y++) Marshal.Copy(px, (dib.biHeight > 0 ? h - 1 - y : y) * dib.bm.bmWidthBytes, data.Scan0 + y * data.Stride, w * 4);
        img.UnlockBits(data);
        return Png(img);
      }
    } finally { DeleteObject(hbm); }
  }
}

// ---------------------------------------------------------------- Start (shell apps, Store included)
public class StartApp { public string name { get; set; } public string id { get; set; } }
static class Start {
  public static List<StartApp> List() {
    var shellType = Type.GetTypeFromProgID("Shell.Application");
    object shell = Activator.CreateInstance(shellType);
    object folder = shellType.InvokeMember("NameSpace", BindingFlags.InvokeMethod, null, shell, new object[] { "shell:AppsFolder" });
    object items = folder.GetType().InvokeMember("Items", BindingFlags.InvokeMethod, null, folder, null);
    var r = new List<StartApp>();
    foreach (object it in (IEnumerable)items) {
      string name = Convert.ToString(it.GetType().InvokeMember("Name", BindingFlags.GetProperty, null, it, null));
      string path = Convert.ToString(it.GetType().InvokeMember("Path", BindingFlags.GetProperty, null, it, null));
      if (name.Length > 0 && path.Length > 0) r.Add(new StartApp { name = name, id = path });
    }
    return r.OrderBy(x => x.name, StringComparer.CurrentCultureIgnoreCase).ToList();
  }
}

// ---------------------------------------------------------------- WinRT without references (reflection)
static class WinRT {
  static readonly MethodInfo asTaskOp = Type.GetType("System.WindowsRuntimeSystemExtensions, System.Runtime.WindowsRuntime, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089")
    .GetMethods().First(m => m.Name == "AsTask" && m.GetParameters().Length == 1 && m.GetParameters()[0].ParameterType.Name == "IAsyncOperation`1");
  public static Type T(string name, string asm) { return Type.GetType(name + ", " + asm + ", ContentType=WindowsRuntime", true); }
  public static object Await(object op, Type result) {
    var t = (Task)asTaskOp.MakeGenericMethod(result).Invoke(null, new[] { op });
    if (!t.Wait(8000)) throw new TimeoutException("WinRT");
    return t.GetType().GetProperty("Result").GetValue(t, null);
  }
  public static object Call(object o, string name, params object[] args) {
    return o.GetType().GetMethod(name, args.Select(a => a.GetType()).ToArray() ?? Type.EmptyTypes).Invoke(o, args);
  }
  public static object CallStatic(Type t, string name) { return t.GetMethod(name, Type.EmptyTypes).Invoke(null, null); }
  public static object Get(object o, string name) { return o.GetType().GetProperty(name).GetValue(o, null); }
}

// ---------------------------------------------------------------- media (Windows media controls)
static class Media {
  static Type mgrType, propsType, streamType;
  static object mgr;
  static string lastKey = "", thumb;
  static int thumbTries;
  public static void Start() {
    var t = new Thread(Loop); t.IsBackground = true; t.Start();
  }
  static void Init() {
    mgrType = WinRT.T("Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager", "Windows.Media.Control");
    propsType = WinRT.T("Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties", "Windows.Media.Control");
    streamType = WinRT.T("Windows.Storage.Streams.IRandomAccessStreamWithContentType", "Windows.Storage.Streams");
    mgr = WinRT.Await(WinRT.CallStatic(mgrType, "RequestAsync"), mgrType);
  }
  static object Session() {
    if (mgr == null) Init();
    foreach (object s in (IEnumerable)WinRT.Call(mgr, "GetSessions")) {
      var pi = WinRT.Call(s, "GetPlaybackInfo");
      if (WinRT.Get(pi, "PlaybackStatus").ToString() == "Playing") return s;
    }
    return WinRT.Call(mgr, "GetCurrentSession");
  }
  static void Loop() {
    while (true) {
      try { Program.Send(Watch.Ev("media", Poll())); }
      catch (Exception e) { mgr = null; Program.Log("media: " + e.Message); Program.Send(Watch.Ev("media", null)); Thread.Sleep(4000); }
      Thread.Sleep(1000);
    }
  }
  static object Poll() {
    object s = Session();
    if (s == null) { lastKey = ""; thumb = null; return null; }
    object p = WinRT.Await(WinRT.Call(s, "TryGetMediaPropertiesAsync"), propsType);
    object pi = WinRT.Call(s, "GetPlaybackInfo");
    object tl = WinRT.Call(s, "GetTimelineProperties");
    bool playing = WinRT.Get(pi, "PlaybackStatus").ToString() == "Playing";
    double pos = ((TimeSpan)WinRT.Get(tl, "Position")).TotalSeconds, dur = ((TimeSpan)WinRT.Get(tl, "EndTime")).TotalSeconds;
    var upd = (DateTimeOffset)WinRT.Get(tl, "LastUpdatedTime");
    if (playing && upd.Year > 2000) pos += (DateTimeOffset.UtcNow - upd).TotalSeconds;
    if (dur > 0 && pos > dur) pos = dur;
    string title = (string)WinRT.Get(p, "Title"), artist = (string)WinRT.Get(p, "Artist"), album = (string)WinRT.Get(p, "AlbumTitle");
    string key = title + "|" + artist + "|" + album;
    bool changed = false;
    if (key != lastKey) { lastKey = key; thumbTries = 0; thumb = Thumb(propsType.GetProperty("Thumbnail").GetValue(p, null)); changed = true; }
    else if (thumb == null && thumbTries < 5) { thumbTries++; thumb = Thumb(propsType.GetProperty("Thumbnail").GetValue(p, null)); changed = thumb != null; }
    var d = new Dictionary<string, object> {
      { "key", key }, { "title", title }, { "artist", artist }, { "album", album },
      { "app", (string)WinRT.Get(s, "SourceAppUserModelId") }, { "playing", playing },
      { "position", Math.Round(pos, 2) }, { "duration", Math.Round(dur, 2) },
      { "shuffle", Convert.ToBoolean(WinRT.Get(pi, "IsShuffleActive") ?? false) }, { "repeat", Convert.ToString(WinRT.Get(pi, "AutoRepeatMode")) },
    };
    if (changed) d["thumb"] = thumb;
    return d;
  }
  // cover art: the WinRT stream read as a .NET stream
  static string Thumb(object reference) {
    if (reference == null) return null;
    try {
      // call through the interface: the reference may come back as a plain COM object without its class metadata
      var refType = WinRT.T("Windows.Storage.Streams.IRandomAccessStreamReference", "Windows.Storage.Streams");
      object st = WinRT.Await(refType.GetMethod("OpenReadAsync").Invoke(reference, null), streamType);
      var ext = Type.GetType("System.IO.WindowsRuntimeStreamExtensions, System.Runtime.WindowsRuntime, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089");
      var asStream = ext.GetMethods().First(m => m.Name == "AsStreamForRead" && m.GetParameters().Length == 1);
      using (var net = (Stream)asStream.Invoke(null, new[] { st }))
      using (var ms = new MemoryStream()) {
        net.CopyTo(ms);
        if (ms.Length == 0) return null;
        // the image type comes from the file signature: ContentType isn't reachable through reflection on a WinRT COM object
        var b = ms.ToArray();
        string ct = b.Length > 4 && b[0] == 0x89 && b[1] == 0x50 ? "image/png" : b.Length > 4 && b[0] == 0x47 && b[1] == 0x49 ? "image/gif" : b.Length > 12 && b[8] == 0x57 && b[9] == 0x45 ? "image/webp" : b.Length > 2 && b[0] == 0x42 && b[1] == 0x4D ? "image/bmp" : "image/jpeg";
        return "data:" + ct + ";base64," + Convert.ToBase64String(b);
      }
    } catch (Exception e) { if (thumbTries == 0) Program.Log("cover art not read: " + e.Message); return null; }
  }
  public static bool Action(string action, double value) {
    object s = Session();
    if (s == null) return false;
    object op;
    switch (action) {
      case "toggle": op = WinRT.Call(s, "TryTogglePlayPauseAsync"); break;
      case "next": op = WinRT.Call(s, "TrySkipNextAsync"); break;
      case "prev": op = WinRT.Call(s, "TrySkipPreviousAsync"); break;
      case "seek": op = WinRT.Call(s, "TryChangePlaybackPositionAsync", (long)(value * 10000000)); break;
      case "shuffle": {
        object pi = WinRT.Call(s, "GetPlaybackInfo");
        op = WinRT.Call(s, "TryChangeShuffleActiveAsync", !Convert.ToBoolean(WinRT.Get(pi, "IsShuffleActive") ?? false));
        break;
      }
      case "repeat": {
        // None → List → Track → None
        object pi = WinRT.Call(s, "GetPlaybackInfo");
        string cur = Convert.ToString(WinRT.Get(pi, "AutoRepeatMode"));
        Type mode = WinRT.T("Windows.Media.MediaPlaybackAutoRepeatMode", "Windows.Media");
        op = WinRT.Call(s, "TryChangeAutoRepeatModeAsync", Enum.Parse(mode, cur == "List" ? "Track" : cur == "Track" ? "None" : "List"));
        break;
      }
      default: return false;
    }
    return (bool)WinRT.Await(op, typeof(bool));
  }
}

// ---------------------------------------------------------------- radio (Wi-Fi / Bluetooth)
static class Radios {
  static Type radioType, accessType, stateType;
  static IEnumerable All() {
    if (radioType == null) {
      radioType = WinRT.T("Windows.Devices.Radios.Radio", "Windows.System.Devices");
      accessType = WinRT.T("Windows.Devices.Radios.RadioAccessStatus", "Windows.System.Devices");
      stateType = WinRT.T("Windows.Devices.Radios.RadioState", "Windows.System.Devices");
    }
    WinRT.Await(WinRT.CallStatic(radioType, "RequestAccessAsync"), accessType);
    return (IEnumerable)WinRT.Await(WinRT.CallStatic(radioType, "GetRadiosAsync"), typeof(IReadOnlyList<>).MakeGenericType(radioType));
  }
  public static object State() {
    var r = new Dictionary<string, object> { { "wifi", null }, { "bt", null } };
    foreach (object x in All()) {
      string kind = WinRT.Get(x, "Kind").ToString(); bool on = WinRT.Get(x, "State").ToString() == "On";
      if (kind == "WiFi") r["wifi"] = on;
      if (kind == "Bluetooth") r["bt"] = on;
    }
    return r;
  }
  public static object Set(string kind, bool on) {
    string k = kind == "bt" ? "Bluetooth" : "WiFi";
    foreach (object x in All())
      if (WinRT.Get(x, "Kind").ToString() == k)
        WinRT.Await(x.GetType().GetMethod("SetStateAsync").Invoke(x, new[] { Enum.Parse(stateType, on ? "On" : "Off") }), accessType);
    return State();
  }
}

// ---------------------------------------------------------------- audio: volume, outputs, per-app volume
[Guid("5CDF2C82-841E-4546-9722-0CF74078229A"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioEndpointVolume {
  int f(); int g(); int h(); int i();
  int SetMasterVolumeLevelScalar(float level, ref Guid ctx);
  int j();
  int GetMasterVolumeLevelScalar(out float level);
  int k(); int l(); int m(); int n();
  int SetMute([MarshalAs(UnmanagedType.Bool)] bool mute, ref Guid ctx);
  int GetMute([MarshalAs(UnmanagedType.Bool)] out bool mute);
}
[Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDeviceEnumerator {
  int EnumAudioEndpoints(int dataFlow, int stateMask, out IMMDeviceCollection devices);
  int GetDefaultAudioEndpoint(int dataFlow, int role, out IMMDevice endpoint);
}
[Guid("0BD7A1BE-7A1A-44DB-8397-CC5392387B5E"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDeviceCollection { int GetCount(out int n); int Item(int i, out IMMDevice dev); }
[Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDevice {
  int Activate(ref Guid iid, int ctx, IntPtr p, [MarshalAs(UnmanagedType.IUnknown)] out object o);
  int OpenPropertyStore(int access, out IPropertyStore props);
  int GetId([MarshalAs(UnmanagedType.LPWStr)] out string id);
}
[StructLayout(LayoutKind.Sequential)] struct PropKey { public Guid fmtid; public int pid; }
[StructLayout(LayoutKind.Sequential)] struct PropVar { public ushort vt; public ushort r1, r2, r3; public IntPtr p; public IntPtr p2; }
[Guid("886d8eeb-8cf2-4446-8d02-cdba1dbdcf99"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IPropertyStore { int GetCount(out int c); int GetAt(int i, out PropKey k); int GetValue(ref PropKey k, out PropVar v); }
[Guid("f8679f50-850a-41cf-9c72-430f290290c8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IPolicyConfig { int a(); int b(); int c(); int d(); int e(); int f(); int g(); int h(); int i(); int j(); int SetDefaultEndpoint([MarshalAs(UnmanagedType.LPWStr)] string id, int role); }
[ComImport, Guid("870af99c-171d-4f9e-af0d-e63df40c2bc9")] class PolicyConfigClient { }
[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class MMDeviceEnumeratorCom { }
[Guid("77AA99A0-1BD6-484F-8BC7-2C654C9A9B6F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioSessionManager2 { int a(); int b(); int GetSessionEnumerator(out IAudioSessionEnumerator e); }
[Guid("E2F5BB11-0570-40CA-ACDD-3AA01277DEE8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioSessionEnumerator { int GetCount(out int n); int GetSession(int i, out IAudioSessionControl2 s); }
[Guid("bfb7ff88-7239-4fc9-8fa2-07c950be9c6d"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioSessionControl2 {
  int GetState(out int state);
  int GetDisplayName([MarshalAs(UnmanagedType.LPWStr)] out string name);
  int a(); int b(); int c(); int d(); int e(); int f(); int g();
  int GetSessionIdentifier([MarshalAs(UnmanagedType.LPWStr)] out string id);
  int GetSessionInstanceIdentifier([MarshalAs(UnmanagedType.LPWStr)] out string id);
  int GetProcessId(out uint pid);
}
[Guid("87CE5498-68D6-44E5-9215-6DA47EF883D8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface ISimpleAudioVolume {
  int SetMasterVolume(float level, ref Guid ctx);
  int GetMasterVolume(out float level);
  int SetMute([MarshalAs(UnmanagedType.Bool)] bool mute, ref Guid ctx);
  int GetMute([MarshalAs(UnmanagedType.Bool)] out bool mute);
}

static class Audio {
  public static IMMDeviceEnumerator En() { return (IMMDeviceEnumerator)new MMDeviceEnumeratorCom(); }
  public static IMMDevice Default() { IMMDevice d; Marshal.ThrowExceptionForHR(En().GetDefaultAudioEndpoint(0, 1, out d)); return d; }
  static IAudioEndpointVolume Vol() {
    var iid = typeof(IAudioEndpointVolume).GUID; object o;
    Marshal.ThrowExceptionForHR(Default().Activate(ref iid, 23, IntPtr.Zero, out o));
    return (IAudioEndpointVolume)o;
  }
  public static float Volume {
    get { float v; Vol().GetMasterVolumeLevelScalar(out v); return v; }
    set { var g = Guid.Empty; Vol().SetMasterVolumeLevelScalar(Math.Max(0, Math.Min(1, value)), ref g); }
  }
  public static bool Mute {
    get { bool m; Vol().GetMute(out m); return m; }
    set { var g = Guid.Empty; Vol().SetMute(value, ref g); }
  }
}
public class AudioOut { public string id { get; set; } public string name { get; set; } public bool def { get; set; } }
public class AudioSession { public uint pid { get; set; } public string name { get; set; } public string exe { get; set; } public int vol { get; set; } public bool mute { get; set; } }
static class Mixer {
  [DllImport("ole32.dll")] static extern int PropVariantClear(ref PropVar v);
  static string Name(IMMDevice d) {
    IPropertyStore ps; d.OpenPropertyStore(0, out ps);
    var key = new PropKey { fmtid = new Guid("a45c254e-df1c-4efd-8020-67d146a850e0"), pid = 14 };
    PropVar v; ps.GetValue(ref key, out v);
    string n = v.vt == 31 ? Marshal.PtrToStringUni(v.p) : "";
    PropVariantClear(ref v);
    return n;
  }
  public static List<AudioOut> Outputs() {
    var en = Audio.En();
    string defId; Audio.Default().GetId(out defId);
    IMMDeviceCollection col; en.EnumAudioEndpoints(0, 1, out col);
    int n; col.GetCount(out n);
    var r = new List<AudioOut>();
    for (int i = 0; i < n; i++) { IMMDevice d; col.Item(i, out d); string id; d.GetId(out id); r.Add(new AudioOut { id = id, name = Name(d), def = id == defId }); }
    return r;
  }
  public static void SetDefault(string id) {
    var pc = (IPolicyConfig)new PolicyConfigClient();
    for (int role = 0; role < 3; role++) pc.SetDefaultEndpoint(id, role);
  }
  static List<KeyValuePair<uint, ISimpleAudioVolume>> All(List<AudioSession> info) {
    var r = new List<KeyValuePair<uint, ISimpleAudioVolume>>();
    var iid = typeof(IAudioSessionManager2).GUID; object o;
    Audio.Default().Activate(ref iid, 23, IntPtr.Zero, out o);
    IAudioSessionEnumerator se; ((IAudioSessionManager2)o).GetSessionEnumerator(out se);
    int n; se.GetCount(out n);
    for (int i = 0; i < n; i++) {
      IAudioSessionControl2 s; se.GetSession(i, out s);
      uint p; s.GetProcessId(out p);
      if (p == 0) continue;
      var v = (ISimpleAudioVolume)s;
      r.Add(new KeyValuePair<uint, ISimpleAudioVolume>(p, v));
      if (info != null && !info.Any(x => x.pid == p)) {
        float lv; bool m; v.GetMasterVolume(out lv); v.GetMute(out m);
        string exe = N.ExePath(p), dn; s.GetDisplayName(out dn);
        if (string.IsNullOrEmpty(dn) || dn.StartsWith("@")) dn = AppName(exe);
        info.Add(new AudioSession { pid = p, name = dn, exe = exe, vol = (int)Math.Round(lv * 100), mute = m });
      }
    }
    return r;
  }
  // the name an app shows ("Firefox", "Steam"), not its file name; read once per program
  static readonly Dictionary<string, string> names = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
  static string AppName(string exe) {
    if (string.IsNullOrEmpty(exe)) return "";
    string n;
    if (names.TryGetValue(exe, out n)) return n;
    try { n = System.Diagnostics.FileVersionInfo.GetVersionInfo(exe).FileDescription; } catch { n = null; }
    if (string.IsNullOrWhiteSpace(n) || n.Length > 40) n = Path.GetFileNameWithoutExtension(exe);
    names[exe] = n.Trim();
    return names[exe];
  }
  public static List<AudioSession> Sessions() { var l = new List<AudioSession>(); All(l); return l; }
  public static void SetVolume(uint pid, int vol) { var g = Guid.Empty; foreach (var kv in All(null)) if (kv.Key == pid) kv.Value.SetMasterVolume(vol / 100f, ref g); }
  public static void SetMute(uint pid, bool m) { var g = Guid.Empty; foreach (var kv in All(null)) if (kv.Key == pid) kv.Value.SetMute(m, ref g); }
}

// ---------------------------------------------------------------- Windows light/dark theme
static class Theme {
  const string Key = @"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
  public static bool Dark {
    get { using (var k = Registry.CurrentUser.OpenSubKey(Key)) return k != null && Convert.ToInt32(k.GetValue("AppsUseLightTheme", 1)) == 0; }
    set {
      using (var k = Registry.CurrentUser.CreateSubKey(Key)) { k.SetValue("AppsUseLightTheme", value ? 0 : 1, RegistryValueKind.DWord); k.SetValue("SystemUsesLightTheme", value ? 0 : 1, RegistryValueKind.DWord); }
      Sys.Broadcast("ImmersiveColorSet"); // open apps switch theme right away
    }
  }
}

// ---------------------------------------------------------------- system: stats, brightness, wallpaper
static class Sys {
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageTimeout(IntPtr h, uint msg, IntPtr w, string l, uint flags, uint timeout, out IntPtr res);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool SystemParametersInfo(int action, int param, string value, int winIni);
  public static void Broadcast(string area) { IntPtr r; SendMessageTimeout(new IntPtr(0xFFFF), 0x1A, IntPtr.Zero, area, 2, 200, out r); }

  public static object Stats() {
    long rx = 0, tx = 0; bool eth = false;
    foreach (var n in System.Net.NetworkInformation.NetworkInterface.GetAllNetworkInterfaces()) {
      if (n.OperationalStatus != System.Net.NetworkInformation.OperationalStatus.Up || n.NetworkInterfaceType == System.Net.NetworkInformation.NetworkInterfaceType.Loopback) continue;
      try { var st = n.GetIPv4Statistics(); rx += st.BytesReceived; tx += st.BytesSent; } catch { }
      if (n.NetworkInterfaceType == System.Net.NetworkInformation.NetworkInterfaceType.Ethernet && !System.Text.RegularExpressions.Regex.IsMatch(n.Description, "Virtual|Hyper-V|VMware|VirtualBox|Loopback")) eth = true;
    }
    string drive = Path.GetPathRoot(Environment.SystemDirectory);
    var d = new DriveInfo(drive);
    Gpu.Ensure();
    return new Dictionary<string, object> { { "rx", rx }, { "tx", tx }, { "ethernet", eth }, { "drive", drive.TrimEnd(new[] { '\\' }) }, { "diskFree", d.AvailableFreeSpace }, { "diskTotal", d.TotalSize },
      { "gpu", Gpu.Usage }, { "vramUsed", Gpu.VramUsed }, { "vramTotal", Gpu.VramTotal } };
  }

  // brightness via WMI (only screens that support it, e.g. laptops); null if unavailable
  static object Wmi(string query) {
    object loc = Activator.CreateInstance(Type.GetTypeFromProgID("WbemScripting.SWbemLocator"));
    object svc = loc.GetType().InvokeMember("ConnectServer", BindingFlags.InvokeMethod, null, loc, new object[] { ".", @"root\WMI" });
    object set = svc.GetType().InvokeMember("ExecQuery", BindingFlags.InvokeMethod, null, svc, new object[] { query });
    if (Convert.ToInt32(set.GetType().InvokeMember("Count", BindingFlags.GetProperty, null, set, null)) == 0) return null;
    return set.GetType().InvokeMember("ItemIndex", BindingFlags.InvokeMethod, null, set, new object[] { 0 });
  }
  public static object Brightness {
    get {
      try { object o = Wmi("SELECT CurrentBrightness FROM WmiMonitorBrightness"); return o == null ? null : (object)Convert.ToInt32(o.GetType().InvokeMember("CurrentBrightness", BindingFlags.GetProperty, null, o, null)); }
      catch { return null; }
    }
    set {
      object o = Wmi("SELECT * FROM WmiMonitorBrightnessMethods");
      if (o != null) o.GetType().InvokeMember("WmiSetBrightness", BindingFlags.InvokeMethod, null, o, new object[] { 1, (byte)Math.Max(0, Math.Min(100, Convert.ToInt32(value))) });
    }
  }
  public static string Wallpaper {
    get { using (var k = Registry.CurrentUser.OpenSubKey(@"Control Panel\Desktop")) return k == null ? "" : Convert.ToString(k.GetValue("WallPaper", "")); }
    set { SystemParametersInfo(20, 0, value, 3); }
  }
}

// ---------------------------------------------------------------- notifications (read-only access to the notification center database)
public class Note { public long id { get; set; } public string app { get; set; } public long time { get; set; } public string xml { get; set; } }
static class Notifs {
  [DllImport("winsqlite3.dll")] static extern int sqlite3_open_v2(byte[] file, out IntPtr db, int flags, IntPtr vfs);
  [DllImport("winsqlite3.dll")] static extern int sqlite3_close(IntPtr db);
  [DllImport("winsqlite3.dll")] static extern int sqlite3_prepare_v2(IntPtr db, byte[] sql, int n, out IntPtr stmt, IntPtr tail);
  [DllImport("winsqlite3.dll")] static extern int sqlite3_step(IntPtr stmt);
  [DllImport("winsqlite3.dll")] static extern int sqlite3_finalize(IntPtr stmt);
  [DllImport("winsqlite3.dll")] static extern long sqlite3_column_int64(IntPtr stmt, int col);
  [DllImport("winsqlite3.dll")] static extern IntPtr sqlite3_column_blob(IntPtr stmt, int col);
  [DllImport("winsqlite3.dll")] static extern int sqlite3_column_bytes(IntPtr stmt, int col);
  [DllImport("winsqlite3.dll")] static extern int sqlite3_busy_timeout(IntPtr db, int ms);
  static byte[] U8(string s) { return Encoding.UTF8.GetBytes(s + "\0"); }
  static string Col(IntPtr st, int c) {
    IntPtr p = sqlite3_column_blob(st, c); int n = sqlite3_column_bytes(st, c);
    if (p == IntPtr.Zero || n == 0) return "";
    var b = new byte[n]; Marshal.Copy(p, b, 0, n);
    return Encoding.UTF8.GetString(b);
  }
  static bool Query(string path, int flags, int limit, List<Note> r) {
    IntPtr db;
    if (sqlite3_open_v2(U8(path), out db, flags, IntPtr.Zero) != 0) { sqlite3_close(db); return false; }
    try {
      sqlite3_busy_timeout(db, 1500);
      IntPtr st;
      string q = "SELECT n.Id, h.PrimaryId, n.ArrivalTime, n.Payload FROM Notification n JOIN NotificationHandler h ON h.RecordId = n.HandlerId WHERE n.Type = 'toast' ORDER BY n.ArrivalTime DESC LIMIT " + limit;
      if (sqlite3_prepare_v2(db, U8(q), -1, out st, IntPtr.Zero) != 0) return false;
      int rc;
      while ((rc = sqlite3_step(st)) == 100) {
        long ft = sqlite3_column_int64(st, 2);
        r.Add(new Note { id = sqlite3_column_int64(st, 0), app = Col(st, 1), time = ft > 0 ? (ft - 116444736000000000L) / 10000 : 0, xml = Col(st, 3) });
      }
      sqlite3_finalize(st);
      return rc == 101;
    } finally { sqlite3_close(db); }
  }
  public static List<Note> Read(int limit) {
    var r = new List<Note>();
    string path = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), @"Microsoft\Windows\Notifications\wpndatabase.db");
    if (!File.Exists(path)) return r;
    if (Query(path, 0x1 | 0x8000, limit, r)) return r;
    // file locked by Windows: read a copy (with its WAL log)
    r.Clear();
    string tmp = Path.Combine(Path.GetTempPath(), "nimbus-wpn");
    Directory.CreateDirectory(tmp);
    File.Copy(path, Path.Combine(tmp, "wpn.db"), true);
    string wal = path + "-wal", tw = Path.Combine(tmp, "wpn.db-wal");
    if (File.Exists(wal)) File.Copy(wal, tw, true); else if (File.Exists(tw)) File.Delete(tw);
    Query(Path.Combine(tmp, "wpn.db"), 0x2 | 0x8000, limit, r);
    return r;
  }
}

// Windows banners turned off app by app (notifications still reach the notification center): Nimbus shows them
static class Banners {
  const string Key = @"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
  static readonly Dictionary<string, object> backup = new Dictionary<string, object>();
  static Timer timer;
  public static void Off() {
    Apply();
    if (timer == null) timer = new Timer(_ => { try { Apply(); } catch { } }, null, 20000, 20000); // new apps
  }
  static void Apply() {
    lock (backup) using (var root = Registry.CurrentUser.OpenSubKey(Key)) {
      if (root == null) return;
      foreach (var name in root.GetSubKeyNames()) using (var k = Registry.CurrentUser.OpenSubKey(Key + "\\" + name, true)) {
        if (k == null) continue;
        object cur = k.GetValue("ShowBanner");
        if (cur is int && (int)cur == 0) continue;
        if (!backup.ContainsKey(name)) backup[name] = cur;
        k.SetValue("ShowBanner", 0, RegistryValueKind.DWord);
      }
    }
  }
  public static void Restore() {
    if (timer != null) { timer.Dispose(); timer = null; }
    lock (backup) {
      foreach (var kv in backup) using (var k = Registry.CurrentUser.OpenSubKey(Key + "\\" + kv.Key, true)) {
        if (k == null) continue;
        if (kv.Value == null) k.DeleteValue("ShowBanner", false); else k.SetValue("ShowBanner", kv.Value, RegistryValueKind.DWord);
      }
      backup.Clear();
    }
  }
}

// ---------------------------------------------------------------- GPU (Windows performance counters, no admin rights needed)
static class Gpu {
  public static volatile int Usage = -1;
  public static long VramUsed, VramTotal;
  static Thread thread;
  public static void Ensure() {
    if (thread != null) return;
    thread = new Thread(Loop); thread.IsBackground = true; thread.Start();
    VramTotal = Total();
  }
  static void Loop() {
    var counters = new Dictionary<string, System.Diagnostics.PerformanceCounter>();
    var mem = new Dictionary<string, System.Diagnostics.PerformanceCounter>();
    int round = 0;
    while (true) {
      try {
        // instances change with processes: refresh them every now and then
        if (round++ % 10 == 0) {
          Refresh(counters, "GPU Engine", "Utilization Percentage", n => n.Contains("engtype_3D"));
          Refresh(mem, "GPU Adapter Memory", "Dedicated Usage", n => true);
        }
        float sum = 0; foreach (var c in counters.Values) try { sum += c.NextValue(); } catch { }
        long used = 0; foreach (var c in mem.Values) try { used = Math.Max(used, (long)c.NextValue()); } catch { }
        Usage = (int)Math.Min(100, Math.Round(sum)); VramUsed = used;
      } catch { Usage = -1; }
      Thread.Sleep(1500);
    }
  }
  static void Refresh(Dictionary<string, System.Diagnostics.PerformanceCounter> d, string cat, string counter, Func<string, bool> keep) {
    var names = new System.Diagnostics.PerformanceCounterCategory(cat).GetInstanceNames().Where(keep).ToList();
    foreach (var gone in d.Keys.Where(k => !names.Contains(k)).ToList()) { d[gone].Dispose(); d.Remove(gone); }
    foreach (var n in names) if (!d.ContainsKey(n)) { var c = new System.Diagnostics.PerformanceCounter(cat, counter, n, true); c.NextValue(); d[n] = c; }
  }
  // video memory of the main graphics card (from the driver registry)
  static long Total() {
    try {
      using (var k = Registry.LocalMachine.OpenSubKey(@"SYSTEM\ControlSet001\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}")) {
        long best = 0;
        foreach (var sub in k.GetSubKeyNames()) {
          if (!System.Text.RegularExpressions.Regex.IsMatch(sub, @"^\d{4}$")) continue;
          using (var g = k.OpenSubKey(sub)) {
            object v = g == null ? null : g.GetValue("HardwareInformation.qwMemorySize") ?? g.GetValue("HardwareInformation.MemorySize");
            long n = v is byte[] ? (((byte[])v).Length >= 8 ? BitConverter.ToInt64((byte[])v, 0) : BitConverter.ToInt32((byte[])v, 0)) : v == null ? 0 : Convert.ToInt64(v);
            best = Math.Max(best, n);
          }
        }
        return best;
      }
    } catch { return 0; }
  }
}

// ---------------------------------------------------------------- virtual desktops (from the registry; switched with Ctrl+Win+arrows)
static class Desktops {
  const string Key = @"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";
  static List<Guid> Ids() {
    var r = new List<Guid>();
    using (var k = Registry.CurrentUser.OpenSubKey(Key)) {
      var b = k == null ? null : k.GetValue("VirtualDesktopIDs") as byte[];
      if (b != null) for (int i = 0; i + 16 <= b.Length; i += 16) { var g = new byte[16]; Array.Copy(b, i, g, 0, 16); r.Add(new Guid(g)); }
    }
    return r;
  }
  static Guid Current() {
    byte[] b = null;
    using (var k = Registry.CurrentUser.OpenSubKey(Key)) b = k == null ? null : k.GetValue("CurrentVirtualDesktop") as byte[];
    if (b == null) { // Windows 10: per session
      int sid = System.Diagnostics.Process.GetCurrentProcess().SessionId;
      using (var k = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Explorer\SessionInfo\" + sid + @"\VirtualDesktops"))
        b = k == null ? null : k.GetValue("CurrentVirtualDesktop") as byte[];
    }
    return b != null && b.Length == 16 ? new Guid(b) : Guid.Empty;
  }
  public static object State() {
    var ids = Ids(); var cur = Current();
    var list = ids.Select((g, i) => {
      string name = null;
      using (var k = Registry.CurrentUser.OpenSubKey(Key + @"\Desktops\" + g.ToString("B"))) if (k != null) name = k.GetValue("Name") as string;
      return (object)(string.IsNullOrEmpty(name) ? "Desktop " + (i + 1) : name);
    }).ToList();
    return new Dictionary<string, object> { { "names", list }, { "cur", Math.Max(0, ids.IndexOf(cur)) } };
  }
  public static void Go(int index) {
    var ids = Ids(); int cur = ids.IndexOf(Current());
    if (cur < 0 || index < 0 || index >= ids.Count) return;
    byte arrow = (byte)(index > cur ? 0x27 : 0x25);
    for (int i = 0; i < Math.Abs(index - cur); i++) { Win.Keys(new byte[] { 0x11, 0x5B, arrow }); Thread.Sleep(90); }
  }
}

// ---------------------------------------------------------------- misc: Peek preview, Bluetooth batteries, file search, file associations, recycle bin
static class Extra {
  // window preview on the desktop (like hovering Windows taskbar thumbnails); undocumented DWM API
  [DllImport("dwmapi.dll", EntryPoint = "#113")] static extern int DwmpActivateLivePreview(int on, IntPtr hwnd, IntPtr topmost, uint type, IntPtr reserved);
  public static volatile bool PeekOn;
  public static void Peek(long hwnd, bool on, long keep) {
    PeekOn = on;
    try { DwmpActivateLivePreview(on ? 1 : 0, on ? new IntPtr(hwnd) : IntPtr.Zero, new IntPtr(keep), 3, IntPtr.Zero); } catch (Exception e) { Program.Log("peek: " + e.Message); }
  }

  [StructLayout(LayoutKind.Sequential)] struct DEVPROPKEY { public Guid fmtid; public uint pid; }
  [StructLayout(LayoutKind.Sequential)] struct SP_DEVINFO_DATA { public int cbSize; public Guid ClassGuid; public uint DevInst; public IntPtr Reserved; }
  [DllImport("setupapi.dll", CharSet = CharSet.Unicode)] static extern IntPtr SetupDiGetClassDevs(IntPtr cls, string enumerator, IntPtr hwnd, uint flags);
  [DllImport("setupapi.dll")] static extern bool SetupDiEnumDeviceInfo(IntPtr set, uint i, ref SP_DEVINFO_DATA d);
  [DllImport("setupapi.dll", CharSet = CharSet.Unicode)] static extern bool SetupDiGetDeviceProperty(IntPtr set, ref SP_DEVINFO_DATA d, ref DEVPROPKEY key, out uint type, byte[] buf, uint size, out uint req, uint flags);
  [DllImport("setupapi.dll")] static extern bool SetupDiDestroyDeviceInfoList(IntPtr set);
  static object btCache; static DateTime btAt;
  // battery level that Bluetooth devices (headphones, mice, keyboards) report to Windows
  public static object BtBattery() {
    if (btCache != null && (DateTime.Now - btAt).TotalSeconds < 30) return btCache;
    var r = new List<object>(); var seen = new HashSet<string>();
    IntPtr set = SetupDiGetClassDevs(IntPtr.Zero, null, IntPtr.Zero, 0x2 | 0x4);
    try {
      var bat = new DEVPROPKEY { fmtid = new Guid("104EA319-6EE2-4701-BD47-8DDBF425BBE5"), pid = 2 };
      var fname = new DEVPROPKEY { fmtid = new Guid("a45c254e-df1c-4efd-8020-67d146a850e0"), pid = 14 };
      var buf = new byte[512];
      for (uint i = 0; ; i++) {
        var d = new SP_DEVINFO_DATA { cbSize = Marshal.SizeOf(typeof(SP_DEVINFO_DATA)) };
        if (!SetupDiEnumDeviceInfo(set, i, ref d)) break;
        uint type, req;
        if (!SetupDiGetDeviceProperty(set, ref d, ref bat, out type, buf, (uint)buf.Length, out req, 0) || req < 1) continue;
        int pct = buf[0];
        string name = SetupDiGetDeviceProperty(set, ref d, ref fname, out type, buf, (uint)buf.Length, out req, 0) ? Encoding.Unicode.GetString(buf, 0, (int)req).TrimEnd(new[] { '\0' }) : "Dispositivo";
        name = System.Text.RegularExpressions.Regex.Replace(name, @"\s*(Hands-Free|Avrcp|Stereo|AG Audio).*$", "");
        if (pct <= 100 && seen.Add(name)) r.Add(new Dictionary<string, object> { { "name", name }, { "pct", pct } });
      }
    } finally { SetupDiDestroyDeviceInfoList(set); }
    btCache = r; btAt = DateTime.Now;
    return r;
  }

  // files and folders from the Windows Search index (fast, like Start menu search)
  public static object FindFiles(string q) {
    var r = new List<object>();
    q = (q ?? "").Replace("'", "''").Replace("\"", "").Trim();
    if (q.Length < 2) return r;
    string home = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile).Replace('\\', '/');
    string sql = "SELECT TOP 8 System.ItemPathDisplay, System.ItemNameDisplay, System.ItemType FROM SystemIndex " +
      "WHERE SCOPE='file:" + home + "' AND CONTAINS(System.FileName, '\"" + q + "*\"') AND NOT System.ItemPathDisplay LIKE '%\\AppData\\%' " +
      "ORDER BY System.Search.Rank DESC, System.DateModified DESC";
    try {
      using (var c = new System.Data.OleDb.OleDbConnection("Provider=Search.CollatorDSO;Extended Properties='Application=Windows';")) {
        c.Open();
        using (var cmd = new System.Data.OleDb.OleDbCommand(sql, c)) using (var rd = cmd.ExecuteReader())
          while (rd.Read()) r.Add(new Dictionary<string, object> { { "path", Convert.ToString(rd[0]) }, { "name", Convert.ToString(rd[1]) }, { "folder", Convert.ToString(rd[2]) == "Directory" } });
      }
    } catch (Exception e) { Program.Log("file search: " + e.Message); }
    return r;
  }

  [DllImport("shlwapi.dll", CharSet = CharSet.Unicode)] static extern int AssocQueryString(int flags, int str, string assoc, string extra, StringBuilder outp, ref uint size);
  // which program opens each extension (for recent files in the app menu)
  public static object Assoc(string[] exts) {
    var r = new Dictionary<string, object>();
    foreach (var e in exts) {
      uint size = 520; var sb = new StringBuilder(520);
      if (AssocQueryString(0, 2, e, null, sb, ref size) == 0) r[e] = sb.ToString();
    }
    return r;
  }

  [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern int SHEmptyRecycleBin(IntPtr hwnd, string root, uint flags);
  public static void EmptyBin() { SHEmptyRecycleBin(IntPtr.Zero, null, 0x1 | 0x4); } // no Windows confirmation (Nimbus asks), no sound
}

// ---------------------------------------------------------------- minimal JSON (no dependencies)
static class Json {
  public class Raw { public readonly string S; public Raw(string s) { S = s; } }
  public static string Write(object o) { var sb = new StringBuilder(); W(sb, o); return sb.ToString(); }
  static void W(StringBuilder sb, object o) {
    if (o == null) { sb.Append("null"); return; }
    if (o is Raw) { sb.Append(((Raw)o).S); return; }
    if (o is string) { Str(sb, (string)o); return; }
    if (o is bool) { sb.Append((bool)o ? "true" : "false"); return; }
    if (o is double || o is float) { sb.Append(Convert.ToDouble(o).ToString("R", System.Globalization.CultureInfo.InvariantCulture)); return; }
    if (o is int || o is long || o is uint || o is short || o is byte) { sb.Append(Convert.ToInt64(o)); return; }
    if (o is IDictionary) {
      sb.Append('{'); bool first = true;
      foreach (DictionaryEntry e in (IDictionary)o) { if (!first) sb.Append(','); first = false; Str(sb, e.Key.ToString()); sb.Append(':'); W(sb, e.Value); }
      sb.Append('}'); return;
    }
    if (o is IEnumerable) {
      sb.Append('['); bool first = true;
      foreach (var x in (IEnumerable)o) { if (!first) sb.Append(','); first = false; W(sb, x); }
      sb.Append(']'); return;
    }
    sb.Append('{'); bool f = true;
    foreach (var p in o.GetType().GetProperties()) { if (!f) sb.Append(','); f = false; Str(sb, p.Name); sb.Append(':'); W(sb, p.GetValue(o, null)); }
    sb.Append('}');
  }
  static void Str(StringBuilder sb, string s) {
    sb.Append('"');
    foreach (char c in s) {
      switch (c) {
        case '"': sb.Append("\\\""); break;
        case '\\': sb.Append("\\\\"); break;
        case '\n': sb.Append("\\n"); break;
        case '\r': sb.Append("\\r"); break;
        case '\t': sb.Append("\\t"); break;
        default: if (c < 0x20) sb.Append("\\u").Append(((int)c).ToString("x4")); else sb.Append(c); break;
      }
    }
    sb.Append('"');
  }
  public static object Parse(string s) { int i = 0; try { return V(s, ref i); } catch { return null; } }
  static void Ws(string s, ref int i) { while (i < s.Length && char.IsWhiteSpace(s[i])) i++; }
  static object V(string s, ref int i) {
    Ws(s, ref i);
    char c = s[i];
    if (c == '{') {
      var d = new Dictionary<string, object>(); i++; Ws(s, ref i);
      if (s[i] == '}') { i++; return d; }
      while (true) { Ws(s, ref i); string k = (string)V(s, ref i); Ws(s, ref i); i++; d[k] = V(s, ref i); Ws(s, ref i); if (s[i++] == '}') return d; }
    }
    if (c == '[') {
      var l = new List<object>(); i++; Ws(s, ref i);
      if (s[i] == ']') { i++; return l; }
      while (true) { l.Add(V(s, ref i)); Ws(s, ref i); if (s[i++] == ']') return l; }
    }
    if (c == '"') {
      var sb = new StringBuilder(); i++;
      while (s[i] != '"') {
        if (s[i] == '\\') {
          i++;
          switch (s[i]) {
            case 'n': sb.Append('\n'); break; case 'r': sb.Append('\r'); break; case 't': sb.Append('\t'); break;
            case 'b': sb.Append('\b'); break; case 'f': sb.Append('\f'); break;
            case 'u': sb.Append((char)Convert.ToInt32(s.Substring(i + 1, 4), 16)); i += 4; break;
            default: sb.Append(s[i]); break;
          }
        } else sb.Append(s[i]);
        i++;
      }
      i++; return sb.ToString();
    }
    if (s.Substring(i).StartsWith("true")) { i += 4; return true; }
    if (s.Substring(i).StartsWith("false")) { i += 5; return false; }
    if (s.Substring(i).StartsWith("null")) { i += 4; return null; }
    int st = i; while (i < s.Length && "+-0123456789.eE".IndexOf(s[i]) >= 0) i++;
    return double.Parse(s.Substring(st, i - st), System.Globalization.CultureInfo.InvariantCulture);
  }
}
