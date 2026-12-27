// Nimbus — main process.
// The dock and the panel are the same "shell", morphing inside a fixed window along the bottom of the screen
// that lets clicks through everywhere except over the visible shape.
// Popups (previews, menus, tray) and notifications have their own windows; Windows integration lives in NimbusHelper.exe.
const { app, BrowserWindow, ipcMain, screen, shell, dialog, desktopCapturer, nativeImage, Notification, clipboard } = require('electron');
const path = require('path');
const fs = require('fs');
const os = require('os');
const { spawn, exec, execFile } = require('child_process');
const { autoUpdater } = require('electron-updater');

// a second copy (started by the updater, the sign-in task and a click at once) leaves right away, before it starts
// its own helper and windows and trips over them while closing
const firstCopy = app.requestSingleInstanceLock();
if (!firstCopy || process.argv.includes('--quit')) app.exit(0);
app.setAppUserModelId('com.aeliok.nimbus');
// unexpected errors go to the log, never to an error window in the middle of the screen
process.on('uncaughtException', (e) => log('error: ' + (e && e.stack || e)));
process.on('unhandledRejection', (e) => log('error: ' + (e && e.message || e)));
// lighter Chromium: no spare renderer kept ready, no media-key grabbing (Windows handles those), V8 tuned for size
app.commandLine.appendSwitch('disable-features', 'SpareRendererForSitePerProcess,HardwareMediaKeyHandling,Translate,AutofillServerCommunication');
app.commandLine.appendSwitch('js-flags', '--optimize-for-size');

const BASE_ZOOM = 1.2; // Nimbus at 100% stays readable on high-resolution screens too
const CFG_PATH = path.join(app.getPath('userData'), 'config.json');
const CFG_BAK = CFG_PATH.replace(/\.json$/, '.bak.json');
const LOG_PATH = path.join(app.getPath('userData'), 'nimbus.log');

let cfg;
const S = { windows: [], tray: [], media: null, fullscreen: false, covered: false, desktops: null };
const W = {}; // windows: pop, toast (the docks live in `docks`)
const zoom = () => cfg.scale * BASE_ZOOM;
const display = () => screen.getPrimaryDisplay();
const run = (cmd) => exec(cmd, { windowsHide: true });
const explorer = (what) => execFile('explorer.exe', [what.replace(/"/g, '')], () => {}); // no command line in between: a name with odd characters stays a name
// where a shortcut leads; any other file: itself
const linkTarget = (p) => { try { return /\.lnk$/i.test(p) ? shell.readShortcutLink(p).target || p : p; } catch { return p; } };

// the log is written in the background, a few lines at a time (a slow disk never holds up the dock), and starts over
// once it passes 1 MB (the previous one is kept as nimbus.old.log)
let logBuf = '', logT = null;
try { if (fs.statSync(LOG_PATH).size > 1 << 20) fs.renameSync(LOG_PATH, LOG_PATH.replace(/\.log$/, '.old.log')); } catch { /* no log yet */ }
function log(line) {
  logBuf += `[${new Date().toISOString()}] ${line}\n`;
  if (!logT) logT = setTimeout(() => { logT = null; const b = logBuf; logBuf = ''; fs.appendFile(LOG_PATH, b, () => {}); }, 400);
}
function flushLog() { if (!logBuf) return; try { fs.appendFileSync(LOG_PATH, logBuf); } catch { /* disk unavailable */ } logBuf = ''; }
process.on('exit', flushLog);

// ---------------------------------------------------------------- configuration
function defaultPinned() {
  const la = process.env.LOCALAPPDATA || '', ad = process.env.APPDATA || '';
  const pf = process.env.ProgramFiles || 'C:\\Program Files', pf86 = process.env['ProgramFiles(x86)'] || 'C:\\Program Files (x86)';
  return [
    ['File Explorer', 'C:\\Windows\\explorer.exe'],
    ['Chrome', path.join(pf, 'Google\\Chrome\\Application\\chrome.exe')],
    ['Edge', path.join(pf86, 'Microsoft\\Edge\\Application\\msedge.exe')],
    ['Spotify', path.join(ad, 'Spotify\\Spotify.exe')],
    ['VS Code', path.join(la, 'Programs\\Microsoft VS Code\\Code.exe')],
  ].filter(([, p]) => fs.existsSync(p)).map(([name, p]) => ({ name, path: p }));
}
// the saved settings; if the file is damaged, the copy made the last time Nimbus started with a good one
function readConfig() {
  const read = (p) => {
    const x = JSON.parse(fs.readFileSync(p, 'utf8'));
    if (!x || typeof x !== 'object' || Array.isArray(x)) throw new Error('not a settings file');
    return x;
  };
  try {
    const x = read(CFG_PATH);
    try { fs.copyFileSync(CFG_PATH, CFG_BAK); } catch (e) { log('settings backup: ' + e.message); }
    return x;
  } catch (e) {
    if (e.code === 'ENOENT') return {}; // first run
    log('settings unreadable: ' + e.message);
    try { fs.copyFileSync(CFG_PATH, CFG_PATH.replace(/\.json$/, '.damaged.json')); } catch { /* can't be read at all */ }
  }
  try { const x = read(CFG_BAK); log('settings restored from the backup'); return x; } catch (e) { log('no usable settings backup: ' + e.message); return {}; }
}
const defaults = () => ({
  layout: 'floating', theme: 'nimbus', material: 'solid', visibility: 'smart', corners: 'rounded', scale: 1, accent: 'blue',
  iconTheme: 'original', controls: 'icons', startView: 'category', wallScroll: 'vertical',
  hideTaskbar: true, snapEdge: false, reserveSpace: false, island: true, osd: true, autostart: true, nimbusBanners: true, multiMonitor: true,
  winKeys: true, safeMode: false, kbHook: true, explorerHook: true, clickRescue: true,
  city: '', wallFolder: app.getPath('pictures'), notifSeen: 0, startUsage: {}, startCats: {},
  pinned: defaultPinned(), stacks: [], reminders: [], dismissedNotifs: [], startPins: [], icsUrls: [], clipPins: [], emojiRecent: [],
});
const CHOICES = {
  layout: ['floating', 'notch'], theme: ['nimbus', 'glass', 'glasslight'], material: ['solid', 'smoked', 'album'], visibility: ['smart', 'always', 'hover'],
  corners: ['rounded', 'square'], accent: ['blue', 'wallpaper'], iconTheme: ['original', 'themed', 'glyph', 'outline'],
  controls: ['icons', 'original', 'themed', 'glyph', 'outline'], startView: ['category', 'az'], wallScroll: ['vertical', 'horizontal'],
};
// whatever the file holds (edited by hand, an old backup, another program's), the rest of Nimbus finds every setting there and of the
// right kind: it never has to check
function checked(saved) {
  const def = defaults(), c = { ...def, ...saved };
  const kind = (v) => (Array.isArray(v) ? 'list' : v === null ? 'null' : typeof v);
  for (const k in def) if (kind(c[k]) !== kind(def[k])) c[k] = def[k];
  for (const k in CHOICES) if (!CHOICES[k].includes(c[k])) c[k] = def[k];
  if (!(c.scale >= 0.75 && c.scale <= 2)) c.scale = 1;
  for (const k of ['stacks', 'startPins', 'icsUrls', 'clipPins', 'emojiRecent']) c[k] = c[k].filter((x) => typeof x === 'string');
  c.pinned = c.pinned.filter((p) => typeof p?.path === 'string').map((p) => ({ ...p, name: String(p.name || path.basename(p.path)) }));
  c.reminders = c.reminders.filter((r) => r && Number.isFinite(r.at));
  return c;
}
function loadConfig() {
  cfg = checked(readConfig());
  setAutostart(cfg.autostart);
}
// Start with Windows as early as possible: a task at sign-in starts right away and at normal priority,
// while "Run" entries wait for Explorer's start-up delay. Falls back to the Run entry if the task can't be made.
function setAutostart(on) {
  if (!app.isPackaged) return;
  // Windows starts the helper, tiny and immediate: it opens Nimbus and keeps the taskbar from showing meanwhile (see taskbar.rs)
  const first = helperPath(), args = `--signin "${process.execPath}"`;
  const done = (ok) => app.setLoginItemSettings({ openAtLogin: on && !ok, path: first, args: ['--signin', `"${process.execPath}"`] });
  if (!on) { execFile('schtasks', ['/Delete', '/TN', 'Nimbus', '/F'], { windowsHide: true }, () => done(false)); return; }
  const x = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  const user = x(`${process.env.USERDOMAIN || ''}\\${process.env.USERNAME || ''}`.replace(/^\\/, ''));
  const xml = `<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Starts Nimbus when you sign in</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>${user}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>${user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>4</Priority><AllowStartOnDemand>true</AllowStartOnDemand></Settings>
  <Actions Context="Author"><Exec><Command>${x(first)}</Command><Arguments>${x(args)}</Arguments></Exec></Actions>
</Task>`;
  const file = path.join(app.getPath('temp'), 'nimbus-task.xml');
  fs.writeFileSync(file, Buffer.concat([Buffer.from([0xff, 0xfe]), Buffer.from(xml, 'utf16le')]));
  execFile('schtasks', ['/Create', '/TN', 'Nimbus', '/XML', file, '/F'], { windowsHide: true }, (err, _o, se) => {
    fs.unlink(file, () => {});
    if (err) log('start-up task not created, using the Run entry: ' + (se || err.message).trim());
    done(!err);
  });
}
// written to a separate file, flushed to disk, then swapped in: an interrupted save never leaves half a settings file
function saveConfig() {
  const tmp = CFG_PATH + '.tmp';
  try {
    fs.mkdirSync(path.dirname(CFG_PATH), { recursive: true });
    const fd = fs.openSync(tmp, 'w');
    try { fs.writeFileSync(fd, JSON.stringify(cfg, null, 2)); fs.fsyncSync(fd); } finally { fs.closeSync(fd); }
    for (let i = 0; ; i++) {
      try { fs.renameSync(tmp, CFG_PATH); return true; } catch (e) { if (i >= 4) throw e; } // an antivirus may hold the file for an instant
    }
  } catch (e) { log('settings not saved: ' + e.message); return false; }
}

// ---------------------------------------------------------------- native helper
let helper = null, helperSeq = 0;
const waiting = new Map();
const helperPath = () => path.join(app.isPackaged ? path.join(process.resourcesPath, 'helper') : path.join(__dirname, 'native', 'target', 'release'), 'NimbusHelper.exe');
// heartbeat for the helper's watchdog, plus a note in the log whenever the main process was stuck for a while
let beatAt = Date.now(), cursorQueued = false;
// the repeating timers stop as soon as Nimbus starts closing: none of them touches a window that is being destroyed
const loops = [];
const every = (fn, ms) => loops.push(setInterval(() => { if (!app.isQuitting) fn(); }, ms));
every(() => {
  const lag = Date.now() - beatAt - 3000; beatAt = Date.now();
  if (lag > 2000) log(`main process was blocked for ${Math.round(lag / 1000)} s`);
  toHelper({ id: 0, cmd: 'ping', args: {} });
}, 3000);
// a write to a helper that just exited (an update, a restart) must not turn into an error pop-up
function toHelper(msg) {
  if (!helper || helper.stdin.destroyed || !helper.stdin.writable) return false;
  try { helper.stdin.write(JSON.stringify(msg) + '\n'); return true; } catch { return false; }
}
let helperWait = 1500; // longer after every failure in a row: a missing helper is not tried for ever at full speed
function startHelper() {
  log('starting helper');
  const again = () => { setTimeout(() => { if (!app.isQuitting) { startHelper(); setupShell(); } }, helperWait); helperWait = Math.min(helperWait * 2, 60000); };
  // detached: otherwise Windows ends the helper together with a crashed Nimbus, before it can put the taskbar and the banners back
  try { helper = spawn(helperPath(), [], { windowsHide: true, detached: true }); } catch (e) { log('helper not started: ' + e.message); helper = null; again(); return; }
  helper.stdin.on('error', (e) => log('helper pipe: ' + e.message));
  let buf = '';
  helper.stdout.setEncoding('utf8');
  helper.stdout.on('data', (chunk) => {
    helperWait = 1500;
    buf += chunk;
    let i;
    while ((i = buf.indexOf('\n')) >= 0) {
      const line = buf.slice(0, i); buf = buf.slice(i + 1);
      let msg; try { msg = JSON.parse(line); } catch { continue; }
      if (msg.event) onHelperEvent(msg.event, msg.data);
      else if (waiting.has(msg.id)) {
        const { resolve, reject } = waiting.get(msg.id);
        waiting.delete(msg.id);
        msg.ok ? resolve(msg.data) : reject(new Error(msg.error));
      }
    }
  });
  helper.stderr.on('data', (d) => log('helper: ' + d.toString().trim()));
  let over = false;
  const gone = (why) => {
    if (over) return;
    over = true; log('helper ' + why);
    for (const { reject } of waiting.values()) reject(new Error('helper exited'));
    waiting.clear();
    helper = null;
    again();
  };
  helper.on('error', (e) => gone('not started: ' + e.message));
  helper.on('exit', (code) => gone(`exited (${code})`));
}
function call(cmd, args = {}) {
  return new Promise((resolve, reject) => {
    const id = ++helperSeq;
    const t = setTimeout(() => { if (waiting.delete(id)) reject(new Error('timeout ' + cmd)); }, 15000), done = (f) => (v) => { clearTimeout(t); f(v); };
    waiting.set(id, { resolve: done(resolve), reject: done(reject) });
    if (!toHelper({ id, cmd, args }) && waiting.delete(id)) done(reject)(new Error('helper not running'));
  });
}
const safe = (p) => p.catch((e) => { log(e.message); return null; });

const allWins = () => [W.pop, W.toast, ...docks.map((d) => d.win)].filter((w) => w && !w.isDestroyed());
const broadcast = (channel, data) => allWins().forEach((w) => w.webContents.send(channel, data));
function onHelperEvent(ev, data) {
  switch (ev) {
    case 'windows': S.windows = data || []; sendWindows(); firefoxOutline(); break;
    case 'tray': S.tray = data || []; broadcast('tray', S.tray); break;
    case 'media': {
      // the cover art only arrives when it changes: keep it here
      const prev = S.media;
      S.media = data ? { ...data, thumb: 'thumb' in data ? data.thumb : prev && prev.key === data.key ? prev.thumb : null } : null;
      broadcast('media', S.media);
      break;
    }
    case 'fullscreen': S.fullscreen = data; updateDocks(); break;
    case 'covered': S.covered = data; updateDocks(); break;
    case 'mousedown': outsideClick(data); rescueClick(data); break;
    case 'cursor': if (!cursorQueued) { cursorQueued = true; setImmediate(() => { cursorQueued = false; if (!app.isQuitting) pollCursor(); }); } break;
    case 'landed': broadcast('landed', data); break;
    case 'startkey': cursorDock()?.win.webContents.send('startkey'); break;
    case 'appkey': primary()?.win.webContents.send('appkey', data); break;
    case 'winkey': cursorDock()?.win.webContents.send('panelkey', { A: 'controls', N: 'notifs', V: 'clipboard', S: 'start' }[data]); break;
    case 'clip': readClipboard(); break;
    case 'desktops': S.desktops = data; broadcast('desktops', data); break;
    case 'attention': {
      // an app asks for attention: its icon bounces, and a dock hidden behind apps shows itself for a moment
      const fresh = (data || []).some((h) => !(S.attention || []).includes(h));
      S.attention = data || [];
      broadcast('attention', S.attention);
      const d = primary();
      if (fresh && d) { d.revealUntil = Date.now() + 4000; updateDock(d); setTimeout(() => updateDock(d), 4100); }
      break;
    }
    case 'progress': S.progress = data || []; broadcast('progress', S.progress); break;
    case 'overlays': S.overlays = data || []; broadcast('overlays', S.overlays); break;
    case 'volume': primary()?.win.webContents.send('island:volume', data); break;
    case 'peak': primary()?.win.webContents.send('peak', data); break;
  }
}

// ---------------------------------------------------------------- windows
function makeWin(file, opts = {}, query) {
  const w = new BrowserWindow({
    width: 200, height: 80, show: false, frame: false, transparent: true, resizable: false, movable: false,
    skipTaskbar: true, alwaysOnTop: true, hasShadow: false, focusable: false, backgroundColor: '#00000000',
    webPreferences: { preload: path.join(__dirname, 'preload.js'), contextIsolation: true, backgroundThrottling: false, spellcheck: false },
    ...opts,
  });
  w.setAlwaysOnTop(true, 'pop-up-menu');
  w.loadFile(path.join(__dirname, 'renderer', file), query ? { query } : undefined);
  w.webContents.on('did-finish-load', () => w.webContents.setZoomFactor(zoom()));
  w.webContents.on('render-process-gone', (_e, d) => { log(`${file} crashed: ${d.reason}`); w.reload(); });
  return w;
}

// --- docks: one per screen (when enabled), each in a fixed transparent window along the bottom.
// The window is never moved or resized: the dock and panel change shape and slide inside it
// via CSS (no stale frames or Windows flicker). Outside the visible shape it lets clicks through.
const MAX_H = 690; // CSS px: room for the tallest panel
let docks = [], panelDock = null;
const primary = () => docks.find((d) => d.primary) || docks[0];
const dockOf = (e) => docks.find((d) => d.win.webContents === e.sender);
const displayOf = (d) => screen.getAllDisplays().find((x) => x.id === d.displayId) || display();
const inside = (p, r, m = 0) => p.x >= r.x - m && p.x <= r.x + r.width + m && p.y >= r.y - m && p.y <= r.y + r.height + m;
function cursorDock() {
  const p = screen.getCursorScreenPoint(), id = screen.getDisplayNearestPoint(p).id;
  return docks.find((d) => d.displayId === id) || primary();
}
function dockBounds(d) {
  const ds = displayOf(d), area = uses('hideTaskbar') ? ds.bounds : ds.workArea;
  const h = Math.min(Math.round(MAX_H * zoom()), Math.round(area.height * 0.8));
  return { x: ds.bounds.x, y: area.y + area.height - h, width: ds.bounds.width, height: h };
}
// screen-pixel rectangle of a CSS-pixel rectangle inside the dock window
function toScreen(d, r) {
  const b = d.win.getBounds(), z = zoom();
  return { x: b.x + r.x * z, y: b.y + r.y * z, width: r.w * z, height: r.h * z };
}
function makeDock(ds, isPrimary) {
  const d = { displayId: ds.id, primary: isPrimary, rect: { x: 0, y: 0, w: 0, h: 0 }, barRect: null, hidden: false, ignoring: null, hover: false, hoverT: null, fsT: null, minItems: [], minDef: null };
  d.win = makeWin('index.html', {}, { primary: isPrimary ? '1' : '0' });
  d.win.webContents.on('did-finish-load', () => {
    d.win.setBounds(dockBounds(d)); setIgnore(d, true); d.win.showInactive();
    sendWindows();
    sendGlass();
    if (d.primary) setupShell();
  });
  d.win.on('minimize', () => setTimeout(() => { if (!d.win.isDestroyed()) { d.win.restore(); d.win.showInactive(); } }, 50)); // Win+D
  d.win.on('session-end', () => toHelper({ id: 0, cmd: 'sessionend', args: {} })); // shutting down: keep the taskbar auto-hidden for the next sign-in
  d.win.on('blur', () => { if (panelDock === d && !trayHold && !holds.dialog && Date.now() - openedAt > 800) closePanel('focus lost'); });
  return d;
}
// Windows destroys a window together with its owner: the popup is released before its dock goes away
function removeDock(d) {
  if (popDock === d) { closePop(); popDock = null; }
  if (W.pop && !W.pop.isDestroyed() && W.pop.getParentWindow() === d.win) W.pop.setParentWindow(null);
  clearTimeout(d.hoverT); clearTimeout(d.fsT);
  docks.splice(docks.indexOf(d), 1);
  d.win.destroy();
}
// one dock per screen: brought up to date when a monitor is plugged in, removed, or another one becomes the main one
function buildDocks() {
  const want = cfg.multiMonitor ? screen.getAllDisplays() : [display()];
  const pid = display().id;
  for (const d of docks.filter((x) => !want.some((w) => w.id === x.displayId) || x.primary !== (x.displayId === pid))) removeDock(d);
  for (const ds of want) if (!docks.some((d) => d.displayId === ds.id)) docks.push(makeDock(ds, ds.id === pid));
  if (panelDock && !docks.includes(panelDock)) panelDock = null;
  placeDocks(); sendWindows();
}
function placeDocks() { for (const d of docks) d.win.setBounds(dockBounds(d)); setupWorkArea(); sendGlass(); }

// ---------------------------------------------------------------- glass: the wallpaper behind each dock, for the blurred Liquid Glass look
let wallImg = null; // { key, url, w, h }
async function loadWallpaper() {
  let p = await safe(call('wallget'));
  const transcoded = path.join(process.env.APPDATA || '', 'Microsoft\\Windows\\Themes\\TranscodedWallpaper');
  if (!p || !fs.existsSync(p)) p = fs.existsSync(transcoded) ? transcoded : null;
  if (!p) { wallImg = null; return; }
  try {
    const key = p + fs.statSync(p).mtimeMs;
    if (wallImg?.key === key) return;
    const img = nativeImage.createFromBuffer(fs.readFileSync(p)); // by content: TranscodedWallpaper has no extension
    if (img.isEmpty()) throw new Error('unreadable image');
    const small = img.resize({ width: 960, quality: 'good' }), { width, height } = small.getSize();
    wallImg = { key, url: 'data:image/jpeg;base64,' + small.toJPEG(82).toString('base64'), w: width, h: height };
  } catch (e) { log('wallpaper: ' + e.message); wallImg = null; }
}
// each dock gets the wallpaper plus where its window sits on the screen (CSS px), to line the blur up with the desktop
function sendGlass() {
  const z = zoom();
  for (const d of docks) {
    if (!wallImg) { d.win.webContents.send('glass', null); continue; }
    const ds = displayOf(d).bounds, b = d.win.getBounds();
    d.win.webContents.send('glass', { url: wallImg.url, iw: wallImg.w, ih: wallImg.h, dw: ds.width / z, dh: ds.height / z, top: (b.y - ds.y) / z, left: (b.x - ds.x) / z });
  }
}
async function refreshGlass() { const before = wallImg?.key; await loadWallpaper(); if (wallImg?.key !== before) sendGlass(); }
// each dock only gets the windows on its own screen (with a single dock: all of them)
const windowsOf = (d) => (docks.length < 2 ? S.windows : S.windows.filter((w) => screen.getDisplayNearestPoint(screen.screenToDipPoint({ x: w.mx || 0, y: w.my || 0 })).id === d.displayId));
function sendWindows() { for (const d of docks) d.win.webContents.send('windows', windowsOf(d)); }
function setIgnore(d, on) {
  if (on === d.ignoring) return;
  d.ignoring = on;
  d.win.setIgnoreMouseEvents(on); // no forwarding: the cursor is polled, and Windows' mouse hook for forwarding made the cursor stutter
}
function setHidden(d, h) {
  if (h === d.hidden) return;
  d.hidden = h;
  d.win.webContents.send('hidden', h);
}
// visible: smart (hidden while an app window reaches into the dock area), always, or only on hover; never over full-screen apps
function updateDocks() { for (const d of docks) updateDock(d); }
function updateDock(d) {
  if (d.win.isDestroyed()) return; // a timer that outlived its monitor
  const open = panelDock === d;
  if (S.fullscreen && !open) {
    setHidden(d, true);
    if (popDock === d) closePop();
    // once the slide-out ends the window is hidden too, so it doesn't sit on top of games
    if (!d.fsT && d.win.isVisible()) d.fsT = setTimeout(() => { d.fsT = null; if (S.fullscreen && panelDock !== d) d.win.hide(); }, 300);
    return;
  }
  clearTimeout(d.fsT); d.fsT = null;
  if (!d.win.isVisible()) d.win.showInactive(); // the last frame was already empty: no flicker
  const auto = cfg.visibility === 'hover' || (cfg.visibility === 'smart' && d.primary && S.covered);
  setHidden(d, !(open || d.hover || !auto || popDock === d || Date.now() < (d.revealUntil || 0)));
}

// the panel closes on Esc, when Nimbus loses focus, or when the mouse leaves it if it was only opened by hovering
let entered = false, closeT = null, trayHold = false, inputHold = false, openedAt = 0;
const holds = { sticky: false, dialog: false }; // dialog: a Windows file window opened from the panel is up
function setPanel(d, open) {
  if (open && panelDock && panelDock !== d) panelDock.win.webContents.send('closePanel'); // one panel at a time
  if (!open && panelDock !== d) return;
  const was = panelDock;
  panelDock = open ? d : null;
  entered = false; trayHold = false; clearTimeout(closeT); closeT = null;
  closePop();
  if (was && was !== d) { was.win.setFocusable(false); updateDock(was); }
  d.win.setFocusable(open);
  log(`panel ${open ? 'opened' : 'closed'} (sticky ${holds.sticky})`);
  if (open) {
    openedAt = Date.now();
    d.win.focus();
    safe(call('focus', { hwnd: hwndOf(d.win) })); // even when opened with the Windows key while another app is in the foreground
  } else {
    inputHold = false; holds.sticky = false;
    safe(call('refocus'));
  }
  updateDock(d);
}
const closePanel = (why) => { if (!panelDock) return; log('panel closed: ' + (why || 'other')); panelDock.win.webContents.send('closePanel'); };
// Windows sometimes swallows clicks on Nimbus's non-activating windows (the dock, the previews): the cursor moves over
// them fine but the click never arrives (the toasts too). The helper reports every mouse press while the cursor is over Nimbus; when the
// page didn't see the press itself, the click is replayed in the page at the same spot.
let watchOn = null;
function setClickWatch(on) { if (on !== watchOn) { watchOn = on; safe(call('clickwatch', { on })); } }
ipcMain.on('shell:down', (e) => { e.sender.nimbusDownAt = Date.now(); });
function rescueClick(pt) {
  if (!uses('clickRescue')) return;
  const p = screen.screenToDipPoint(pt), at = Date.now();
  let win = null;
  if (W.pop?.isVisible() && inside(p, W.pop.getBounds())) win = W.pop;
  else if (overToast(p)) win = W.toast;
  else { const d = docks.find((x) => !x.hidden && x.win.isVisible() && inside(p, toScreen(x, x.rect))); if (d) win = d.win; }
  if (!win) return;
  const b = win.getBounds(), z = win.webContents.getZoomFactor(), wc = win.webContents;
  const x = (p.x - b.x) / z, y = (p.y - b.y) / z, button = pt.b & 1 ? 0 : pt.b & 2 ? 2 : 1;
  setTimeout(() => {
    if (wc.isDestroyed() || (wc.nimbusDownAt || 0) > at - 400) return; // the page got it: nothing to do
    log(`click rescued (${win === W.pop ? 'popup' : win === W.toast ? 'toast' : 'dock'} ${Math.round(x)},${Math.round(y)})`);
    wc.send('synthclick', { x, y, button });
  }, 180);
}
const overToast = (p) => W.toast && !W.toast.isDestroyed() && W.toast.isVisible() && inside(p, W.toast.getBounds());
// a click anywhere outside the open panel (and its popup) closes it, even if Nimbus never got the focus
function outsideClick(pt) {
  if (!panelDock || trayHold || holds.dialog) return;
  const p = screen.screenToDipPoint(pt);
  if (inside(p, toScreen(panelDock, panelDock.rect), 2) || (W.pop?.isVisible() && inside(p, W.pop.getBounds(), 2))) return;
  closePanel('click outside');
}
function pollCursor() {
  const p = screen.getCursorScreenPoint();
  const overPop = W.pop?.isVisible() && inside(p, W.pop.getBounds(), 6);
  let overAny = false;
  for (const d of docks) {
    if (d.win.isDestroyed() || !d.win.isVisible()) continue;
    const ds = displayOf(d).bounds;
    const atBottom = p.y >= ds.y + ds.height - 2 && p.x >= ds.x && p.x < ds.x + ds.width;
    const over = !d.hidden && inside(p, toScreen(d, d.rect), 2);
    setIgnore(d, !over);
    overAny = overAny || over;
    const near = atBottom || over || (overPop && popDock === d);
    if (near) {
      clearTimeout(d.hoverT); d.hoverT = null;
      if (!d.hover) { d.hover = true; updateDock(d); }
    } else if (d.hover && !d.hoverT) {
      d.hoverT = setTimeout(() => { d.hoverT = null; d.hover = false; updateDock(d); }, 700);
    }
    if (panelDock === d) {
      if (over || overPop) { entered = true; trayHold = false; clearTimeout(closeT); closeT = null; }
      else if ((entered || Date.now() - openedAt > 900) && !trayHold && !inputHold && !holds.sticky && !holds.dialog && !closeT) closeT = setTimeout(() => { closeT = null; closePanel('mouse left'); }, 700);
    }
  }
  // previews go away as soon as the cursor leaves their app icon (and isn't on its way into them)
  if (popAnchor && popAutoHide && !overPop && !overAnchor(p)) schedulePopHide();
  else clearTimeout(popHideT), popHideT = null;
  setClickWatch(!!panelDock || overAny || !!overPop || overToast(p));
}

// reserved band at the bottom (main Floating dock, always visible, only if the user opts in) and the zone for smart auto-hide
async function setupWorkArea() {
  const d = primary();
  if (!d?.barRect) return;
  const ds = displayOf(d), sf = ds.scaleFactor, sb = d.win.getBounds(), bar = toScreen(d, d.barRect), bottom = sb.y + sb.height;
  const reserve = cfg.reserveSpace && cfg.layout === 'floating' && cfg.visibility === 'always' && uses('hideTaskbar');
  const band = { left: Math.round(ds.bounds.x * sf), right: Math.round((ds.bounds.x + ds.bounds.width) * sf), bottom: Math.round(bottom * sf), height: Math.round((bottom - bar.y) * sf) };
  await safe(call(reserve ? 'appbar' : 'appbarRemove', band));
  await safe(call('dockzone', { top: Math.round(bar.y * sf), left: band.left, right: band.right }));
}
const hwndOf = (w) => { const b = w.getNativeWindowHandle(); return Number(b.length >= 8 ? b.readBigUInt64LE(0) : b.readUInt32LE(0)); };
async function setupShell() {
  const d = primary();
  if (!d || !helper) return;
  refreshGlass();
  await safe(call('init', { hwnd: hwndOf(d.win), exe: process.execPath, pid: process.pid }));
  await applyIntegration();
  await setupWorkArea();
  // a helper that has just been started again knows nothing of these
  const watch = watchOn; watchOn = null; setClickWatch(!!watch);
  if (meterOn) safe(call('meter', { on: true }));
  sendMinRects();
}
// Everything Nimbus changes in Windows, each part switchable. Safe mode turns them all off at once: Windows' own taskbar,
// Start, keys, volume pop-up and banners work as if Nimbus weren't there, and the dock is just a dock.
const INTEGRATION = ['safeMode', 'hideTaskbar', 'kbHook', 'explorerHook', 'winKeys', 'osd', 'island', 'nimbusBanners', 'clickRescue'];
const uses = (k) => !cfg.safeMode && cfg[k] !== false;
async function applyIntegration() {
  const rep = await safe(call('taskbar', { show: !uses('hideTaskbar') }));
  if (rep) log(rep);
  await safe(call('banners', { off: uses('nimbusBanners') }));
  await safe(call('hotkeys', { on: uses('winKeys') }));
  await safe(call('osd', { on: uses('island') && uses('osd') }));
  await safe(call('fly', { on: !cfg.safeMode })); // minimized windows fly into their icon
  await safe(call('safe', { kb: uses('kbHook'), explorer: uses('explorerHook') }));
  log(`windows integration: ${cfg.safeMode ? 'safe mode' : INTEGRATION.filter((k) => k !== 'safeMode' && uses(k)).join(', ') || 'all off'}`);
}

// --- popups above the dock or above an element of the panel
let popAutoHide = true, popHideT = null, popAnchor = null, popDock = null;
// should the popup window ever be destroyed anyway, a new one takes its place: the dock can't work without it
function makePop() {
  const w = W.pop = makeWin('pop.html');
  w.on('closed', () => {
    if (W.pop !== w || app.isQuitting) return;
    log('popup window lost: making a new one');
    clearTimeout(popHideT); popHideT = null; popAnchor = null; popDock = null; thumbIds.clear();
    makePop();
  });
}
function showPop(d, kind, data, rect, autoHide = true) {
  popAutoHide = autoHide;
  clearTimeout(popHideT); popHideT = null;
  popAnchor = rect; popDock = d;
  d.win.webContents.send('pop:opened');
  // owned by its dock: always drawn above it, even when an open panel has the focus and Windows raises the dock
  if (W.pop.getParentWindow() !== d.win) W.pop.setParentWindow(d.win);
  W.pop.webContents.send('pop', { kind, data });
}
function placePop(sz) {
  if (!popAnchor || !popDock) return;
  const ds = displayOf(popDock).bounds, z = zoom(), b = popDock.win.getBounds(), r = popAnchor;
  const w = Math.round(sz.w * z), h = Math.round(sz.h * z);
  const cx = b.x + (r.x + r.w / 2) * z;
  const x = Math.round(Math.max(ds.x + 6, Math.min(cx - w / 2, ds.x + ds.width - w - 6)));
  W.pop.setBounds({ x, y: Math.round(b.y + r.top * z - h + 4 * z), width: w, height: h });
  if (!W.pop.isVisible()) { W.pop.showInactive(); updateDock(popDock); }
  W.pop.moveTop(); // an open panel has focus and Windows raises it: bring the popup back above it
}
function schedulePopHide() { if (!popHideT) popHideT = setTimeout(() => { popHideT = null; closePop(); }, 160); }
// the icon a popup belongs to, from its top down to the screen edge, a little wider
function overAnchor(p) {
  if (popDock.win.isDestroyed()) return false;
  const b = popDock.win.getBounds(), z = zoom(), r = popAnchor;
  return p.x >= b.x + (r.x - 6) * z && p.x <= b.x + (r.x + r.w + 6) * z && p.y >= b.y + (r.top - 10) * z;
}
// the popup is emptied before hiding it: when it reopens Windows won't show the old content
function closePop() {
  clearTimeout(popHideT); popHideT = null;
  if (!popAnchor) return;
  popAnchor = null;
  popDock?.win.webContents.send('pop:closed');
  peek(0, false);
  if (W.pop?.isVisible()) fadeThumbs(0); else if (dwm) setThumbs([]); // the popup fades out with its previews, then clears them
  if (W.pop?.isVisible()) W.pop.webContents.send('pop:clear');
}

// Peek preview of the window under the thumbnail; the previews popup stays visible on top
let peeking = false;
function peek(hwnd, on) {
  if (!on && !peeking) return;
  peeking = on;
  safe(call('peek', { hwnd, on, keep: on ? hwndOf(W.pop) : 0 }));
}
ipcMain.on('peek', (_e, hwnd, on) => peek(hwnd, on));
ipcMain.on('glass:refresh', () => refreshGlass());

// the Nimbus theme for Firefox (nimbus-firefox) takes the dock's accent from this file, in the profiles that have the theme;
// Firefox reads it when it starts
ipcMain.on('accent', async (_e, color) => {
  if (!/^(hsl\(\d{1,3}, \d{1,3}%, \d{1,3}%\)|#[0-9a-f]{6})$/i.test(color)) return;
  const dir = path.join(app.getPath('appData'), 'Mozilla\\Firefox\\Profiles');
  const css = `/* Written by Nimbus: the accent of the dock. */\n:root { --nb-seed: ${color}; }\n`;
  for (const p of await fs.promises.readdir(dir).catch(() => [])) {
    const file = path.join(dir, p, 'chrome\\nimbus-seed.css');
    const was = await fs.promises.readFile(file, 'utf8').catch(() => null);
    if (was === null || was === css) continue; // no theme here, or nothing new
    await fs.promises.writeFile(file, css).then(() => log('firefox accent: ' + color), (e) => log('firefox accent: ' + e.message));
  }
});

// that theme draws rounder window corners than Windows does: the thin outline Windows adds, with its own small corners,
// is turned off for Firefox's windows, once each
const outlined = new Set();
function firefoxOutline() {
  const open = S.windows.filter((w) => /\\firefox\.exe$/i.test(w.exe || '')).map((w) => w.hwnd);
  for (const h of outlined) if (!open.includes(h)) outlined.delete(h);
  const fresh = open.filter((h) => !outlined.has(h));
  if (!fresh.length) return;
  const dir = path.join(app.getPath('appData'), 'Mozilla\\Firefox\\Profiles');
  let themed = false;
  try { themed = fs.readdirSync(dir).some((p) => fs.existsSync(path.join(dir, p, 'chrome\\nimbus-seed.css'))); } catch { /* no Firefox profiles */ }
  const api = themed && dwmApi();
  for (const h of fresh) { outlined.add(h); if (api) api.attr(h, 34, [0xFFFFFFFE], 4); } // DWMWA_BORDER_COLOR = none
}

// --- notification toasts: bottom right of the main screen, above the dock
// the window is made once and then only hidden: making it when a notification arrives made the dock skip frames
const toastQueue = [];
function placeToast(sz) {
  if (!W.toast || W.toast.isDestroyed()) return;
  if (!sz.h) { W.toast.hide(); return; }
  const d = primary(), ds = displayOf(d).bounds, z = zoom(), sb = d.win.getBounds();
  const top = d.barRect ? toScreen(d, d.barRect).y : sb.y + sb.height;
  const w = Math.round(sz.w * z), h = Math.round(sz.h * z);
  W.toast.setBounds({ x: ds.x + ds.width - w - Math.round(8 * z), y: Math.round(top - h + 4 * z), width: w, height: h });
  if (!W.toast.isVisible()) W.toast.showInactive();
  W.toast.moveTop();
}
function toast(note) {
  log('banner from ' + (note.app || '?'));
  readyToast();
  if (W.toast.webContents.isLoading()) toastQueue.push(note); else W.toast.webContents.send('toast', note);
}
function readyToast() {
  if (W.toast && !W.toast.isDestroyed()) return;
  const w = W.toast = makeWin('toast.html');
  w.webContents.on('did-finish-load', () => { for (const n of toastQueue.splice(0)) w.webContents.send('toast', n); });
}

function createWindows() {
  makePop();
  buildDocks();
  setTimeout(() => { if (!app.isQuitting && uses('nimbusBanners')) readyToast(); }, 3000); // after the dock itself
  screen.on('display-metrics-changed', buildDocks);
  screen.on('display-added', buildDocks);
  screen.on('display-removed', buildDocks);
  // the helper reports every cursor move (see 'cursor'); this slow pass only catches changes that come without one
  every(pollCursor, 250);
  every(refreshGlass, 20000); // wallpaper slideshows, Spotlight, changes from other apps
}
function applyZoom() {
  for (const w of allWins()) w.webContents.setZoomFactor(zoom());
  placeDocks();
}

// ---------------------------------------------------------------- clipboard: history (text and images); pinned items persist
const clips = [];
// the pages get short texts and small pictures; the whole ones ("full") stay here until they're used
const clipList = () => clips.map(({ full, ...c }) => c);
const sendClips = () => broadcast('clips', clipList());
function readClipboard() {
  try {
    const fmts = clipboard.availableFormats();
    let item = null;
    if (fmts.some((f) => f.startsWith('image/'))) {
      const img = clipboard.readImage();
      if (!img.isEmpty()) {
        const { width, height } = img.getSize();
        const small = width > 360 ? img.resize({ width: 360 }) : img;
        item = { kind: 'image', data: small.toDataURL(), full: width * height < 4e6 ? img.toDataURL() : small.toDataURL(), label: `Image ${width}×${height}` };
      }
    } else {
      const text = clipboard.readText();
      if (text && text.trim()) item = { kind: 'text', text: text.slice(0, 20000), full: text };
    }
    if (!item) return;
    const dup = clips.findIndex((c) => c.kind === item.kind && c.full === item.full);
    if (dup >= 0) clips.splice(dup, 1);
    clips.unshift({ id: Date.now(), time: Date.now(), ...item });
    clips.length = Math.min(clips.length, 40);
    sendClips();
  } catch (e) { log('clipboard: ' + e.message); }
}

// ---------------------------------------------------------------- IPC
require('./main/online')({ log });
require('./main/wifi');
require('./main/wallpapers')({ cfg: () => cfg, log });
ipcMain.handle('cfg:get', () => cfg);
ipcMain.handle('cfg:set', async (_e, patch) => {
  Object.assign(cfg, patch);
  saveConfig();
  broadcast('cfg', cfg);
  if ('autostart' in patch) setAutostart(!!cfg.autostart);
  if (INTEGRATION.some((k) => k in patch)) { await applyIntegration(); placeDocks(); setupWorkArea(); }
  if ('scale' in patch) applyZoom();
  if ('multiMonitor' in patch) buildDocks();
  if ('visibility' in patch || 'layout' in patch || 'snapEdge' in patch || 'reserveSpace' in patch) { setupWorkArea(); updateDocks(); }
  return cfg;
});
ipcMain.handle('state', (e) => { const d = dockOf(e); return { ...S, windows: d ? windowsOf(d) : [], primary: !!d?.primary, clips: clipList() }; });
let meterOn = false;
ipcMain.handle('helper', (_e, cmd, args) => { if (cmd === 'meter') meterOn = !!args.on; return call(cmd, args); });

// the dock reports where it is (CSS px in the window): used for clicks, popups and the reserved band
ipcMain.on('shell:rect', (e, r, final, mode) => {
  const d = dockOf(e);
  if (!d) return;
  d.rect = r;
  if (final && mode === 'bar') {
    const changed = !d.barRect || r.x !== d.barRect.x || r.y !== d.barRect.y || r.w !== d.barRect.w || r.h !== d.barRect.h;
    d.barRect = r;
    if (changed && d.primary) setupWorkArea();
  }
});
ipcMain.on('shell:mode', (e, mode) => { const d = dockOf(e); if (d && (mode === 'panel') !== (panelDock === d)) setPanel(d, mode === 'panel'); });
ipcMain.on('shell:hold', (_e, kind, on) => { if (kind === 'tray') trayHold = on; else if (kind in holds) holds[kind] = !!on; else inputHold = on; if (kind === 'dialog' && !on) panelDock?.win.focus(); });
// icon positions (CSS px in the dock window) → physical pixels, for the minimize animation
ipcMain.on('shell:minrects', (e, items, def) => {
  const d = dockOf(e);
  if (!d) return;
  const b = d.win.getBounds(), sf = displayOf(d).scaleFactor, z = zoom();
  const px = (r) => [b.x + r[0] * z, b.y + r[1] * z, b.x + r[2] * z, b.y + r[3] * z].map((v) => Math.round(v * sf));
  d.minItems = items.map((i) => ({ hwnd: i.hwnd, r: px(i.rect) }));
  d.minDef = px(def);
  sendMinRects();
});
function sendMinRects() {
  const all = docks.flatMap((d) => d.minItems), pd = primary()?.minDef || docks.find((d) => d.minDef)?.minDef;
  if (pd) safe(call('minrects', { hw: all.map((i) => i.hwnd), r: all.flatMap((i) => i.r), d: pd }));
}
ipcMain.on('pop:show', (e, kind, data, rect, autoHide) => showPop(dockOf(e) || popDock || primary(), kind, data, rect, autoHide));
ipcMain.on('pop:size', (_e, sz) => placePop(sz));
ipcMain.on('pop:hide', () => closePop());
ipcMain.on('pop:cleared', () => { if (!popAnchor && W.pop.isVisible()) { W.pop.hide(); const d = popDock; popDock = null; if (d) updateDock(d); } });
ipcMain.on('toast:size', (_e, sz) => placeToast(sz));
ipcMain.on('toast:show', (_e, note) => toast(note));
ipcMain.on('panel:open', (_e, tab) => primary().win.webContents.send('openPanel', tab));

// clipboard: put an item back on the clipboard and (if asked) paste it into the previous app
ipcMain.handle('clip:use', async (_e, item, paste) => {
  const full = clips.find((c) => c.id === item.id)?.full;
  if (item.kind === 'image') clipboard.writeImage(nativeImage.createFromDataURL(full || item.data));
  else clipboard.writeText(full || item.text);
  if (paste) { closePanel(); await new Promise((r) => setTimeout(r, 180)); await safe(call('refocus')); await new Promise((r) => setTimeout(r, 80)); safe(call('keys', { vks: [0x11, 0x56] })); }
});
ipcMain.handle('clip:remove', (_e, id) => { const i = clips.findIndex((c) => c.id === id); if (i >= 0) clips.splice(i, 1); sendClips(); });
ipcMain.handle('clip:clear', () => { clips.length = 0; sendClips(); });

// launch with arguments (menu actions: incognito window, new window…)
ipcMain.handle('apps:run', (_e, exe, args) => { const p = spawn(exe, args || [], { detached: true, stdio: 'ignore' }); p.on('error', (e) => log('not opened: ' + e.message)); p.unref(); });
// an app's recent files: shortcuts in the Windows Recent folder, filtered by the extensions that app opens
const assocCache = new Map();
ipcMain.handle('apps:recent', async (_e, appPath) => {
  const exePath = linkTarget(appPath), when = (f) => { try { return fs.statSync(f).mtimeMs; } catch { return 0; } };
  const dir = path.join(process.env.APPDATA || '', 'Microsoft\\Windows\\Recent');
  let files = [];
  try { files = fs.readdirSync(dir).filter((f) => f.toLowerCase().endsWith('.lnk')).map((f) => path.join(dir, f)); } catch { return { exe: exePath, files: [] }; }
  files = files.map((f) => ({ f, t: when(f) })).sort((a, b) => b.t - a.t).slice(0, 150);
  const items = [];
  for (const { f, t } of files) {
    const target = linkTarget(f), ext = path.extname(target).toLowerCase();
    if (ext && ext !== '.exe' && ext !== '.lnk') items.push({ target, ext, t });
  }
  const need = [...new Set(items.map((i) => i.ext))].filter((x) => !assocCache.has(x));
  if (need.length) { const r = (await safe(call('assoc', { exts: need.join(',') }))) || {}; need.forEach((x) => assocCache.set(x, (r[x] || '').toLowerCase())); }
  const exe = path.basename(exePath).toLowerCase();
  const seen = new Set();
  const recent = items.filter((i) => path.basename(assocCache.get(i.ext) || '') === exe && fs.existsSync(i.target) && !seen.has(i.target) && seen.add(i.target))
    .slice(0, 7).map((i) => ({ path: i.target, name: path.basename(i.target), t: i.t }));
  return { exe: exePath, files: recent };
});
// file search in the Windows index
ipcMain.handle('files:find', (_e, q) => safe(call('findfiles', { q })).then((r) => r || []));
// settings backup
ipcMain.handle('cfg:export', async () => {
  const r = await dialog.showSaveDialog({ defaultPath: path.join(app.getPath('documents'), 'nimbus-settings.json'), filters: [{ name: 'JSON', extensions: ['json'] }] });
  if (r.canceled) return false;
  try { fs.writeFileSync(r.filePath, JSON.stringify(cfg, null, 2)); } catch (e) { log('settings not exported: ' + e.message); return false; }
  return true;
});
ipcMain.handle('cfg:import', async () => {
  const r = await dialog.showOpenDialog({ properties: ['openFile'], filters: [{ name: 'JSON', extensions: ['json'] }] });
  if (r.canceled) return false;
  try {
    const data = JSON.parse(fs.readFileSync(r.filePaths[0], 'utf8'));
    if (typeof data?.layout !== 'string') return false; // not Nimbus's settings
    cfg = checked({ ...cfg, ...data });
    if (!saveConfig()) return false;
    app.relaunch(); app.quit(); // restart with the imported settings
    return true;
  } catch { return false; }
});

ipcMain.handle('apps:icons', (_e, paths) => Promise.all(paths.map(iconFor)));
ipcMain.handle('apps:exeNames', (_e, paths) => paths.map((p) => path.basename(linkTarget(p)).toLowerCase()));
ipcMain.handle('apps:launch', (_e, p) => (/^shell:/i.test(p) ? explorer(p) : shell.openPath(p)));
// what to pin for an app of the Start list: its .exe, else its Start menu shortcut, else its Start entry (Store apps)
const KNOWN = { '{6D809377-6AF0-444B-8957-A3773F02200E}': process.env.ProgramW6432 || process.env.ProgramFiles, '{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}': process.env['ProgramFiles(x86)'],
  '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}': path.join(process.env.SystemRoot || 'C:\\Windows', 'System32'), '{F38BF404-1D43-42F2-9305-67DE0B28FC23}': process.env.SystemRoot };
function findLnk(dir, name, depth = 0) {
  let items = [];
  try { items = fs.readdirSync(dir, { withFileTypes: true }); } catch { return null; }
  const hit = items.find((f) => f.isFile() && f.name.toLowerCase() === name.toLowerCase() + '.lnk');
  if (hit) return path.join(dir, hit.name);
  if (depth < 3) for (const f of items) if (f.isDirectory()) { const r = findLnk(path.join(dir, f.name), name, depth + 1); if (r) return r; }
  return null;
}
ipcMain.handle('show:folder', (_e, p) => shell.showItemInFolder(p));
ipcMain.handle('start:pinpath', (_e, id, name) => {
  const g = id.match(/^(\{[0-9A-F-]+\})\\(.+)$/i);
  const p = g && KNOWN[g[1].toUpperCase()] ? path.join(KNOWN[g[1].toUpperCase()], g[2]) : id;
  if (/^[a-z]:\\/i.test(p) && fs.existsSync(p)) return p;
  for (const root of [path.join(process.env.APPDATA || '', 'Microsoft\\Windows\\Start Menu\\Programs'), path.join(process.env.ProgramData || 'C:\\ProgramData', 'Microsoft\\Windows\\Start Menu\\Programs')]) {
    const l = findLnk(root, name);
    if (l) return l;
  }
  return 'shell:AppsFolder\\' + id;
});
ipcMain.handle('apps:pick', async () => {
  const r = await dialog.showOpenDialog({ properties: ['openFile', 'multiSelections'], filters: [{ name: 'App', extensions: ['exe', 'lnk'] }] });
  return r.canceled ? [] : r.filePaths;
});
// live previews in the popup: DWM thumbnails of the windows, drawn by Windows into the popup (dwmapi via koffi)
let dwm = null, thumbIds = new Map(); // window → its DWM thumbnail
function dwmApi() {
  if (dwm !== null) return dwm;
  try {
    const koffi = require('koffi'), lib = koffi.load('dwmapi.dll');
    const RECT = koffi.struct('RECT', { left: 'int', top: 'int', right: 'int', bottom: 'int' });
    koffi.struct('SIZE', { cx: 'int', cy: 'int' });
    koffi.struct('DWM_THUMBNAIL_PROPERTIES', { dwFlags: 'uint32', rcDestination: RECT, rcSource: RECT, opacity: 'uint8', fVisible: 'int', fSourceClientAreaOnly: 'int' });
    dwm = {
      attr: lib.func('long __stdcall DwmSetWindowAttribute(intptr_t hwnd, uint32 attr, _In_ uint32 *value, uint32 size)'),
      reg: lib.func('long __stdcall DwmRegisterThumbnail(intptr_t dest, intptr_t src, _Out_ intptr_t *thumb)'),
      unreg: lib.func('long __stdcall DwmUnregisterThumbnail(intptr_t thumb)'),
      update: lib.func('long __stdcall DwmUpdateThumbnailProperties(intptr_t thumb, DWM_THUMBNAIL_PROPERTIES *props)'),
      size: lib.func('long __stdcall DwmQueryThumbnailSourceSize(intptr_t thumb, _Out_ SIZE *size)'),
    };
  } catch (e) { log('live previews unavailable: ' + e.message); dwm = false; }
  return dwm;
}
// Windows draws the previews above the page, so they fade here, in step with the popup's own animation
let thumbFade = null;
function fadeThumbs(to, ids = [...thumbIds.values()]) {
  clearInterval(thumbFade); thumbFade = null;
  if (!dwm || !ids.length) return;
  const from = Date.now(), zero = { left: 0, top: 0, right: 0, bottom: 0 };
  thumbFade = setInterval(() => {
    const k = Math.min(1, (Date.now() - from) / 110), live = new Set(thumbIds.values());
    for (const id of ids) if (live.has(id)) dwm.update(id, { dwFlags: 0x4, rcDestination: zero, rcSource: zero, opacity: Math.round(255 * (to ? k : 1 - k)), fVisible: 1, fSourceClientAreaOnly: 0 });
    if (k === 1) { clearInterval(thumbFade); thumbFade = null; }
  }, 8);
}
function setThumbs(items) {
  const api = dwmApi();
  if (!api) return false;
  clearInterval(thumbFade); thumbFade = null;
  const added = [];
  // windows already shown keep their thumbnail (re-registering makes it blink); only the others change
  const want = new Set(popDock ? items.map((i) => i.hwnd) : []);
  for (const [hw, t] of thumbIds) if (!want.has(hw)) { api.unreg(t); thumbIds.delete(hw); }
  if (!want.size) return true;
  const k = zoom() * displayOf(popDock).scaleFactor, dest = hwndOf(W.pop);
  for (const it of items) {
    let id = thumbIds.get(it.hwnd);
    if (id == null) { const out = [0]; if (api.reg(dest, it.hwnd, out) !== 0) continue; id = out[0]; thumbIds.set(it.hwnd, id); added.push(id); }
    const sz = {};
    // fit the window in its box, keeping its proportions
    const bw = (it.r - it.l) * k, bh = (it.b - it.t) * k;
    let w = bw, h = bh;
    if (api.size(id, sz) === 0 && sz.cx > 0 && sz.cy > 0) { const f = Math.min(bw / sz.cx, bh / sz.cy); w = sz.cx * f; h = sz.cy * f; }
    const l = Math.round(it.l * k + (bw - w) / 2), t = Math.round(it.t * k + (bh - h) / 2);
    const zero = { left: 0, top: 0, right: 0, bottom: 0 };
    api.update(id, { dwFlags: 0x1 | 0x4 | 0x8 | 0x10, rcDestination: { left: l, top: t, right: l + Math.round(w), bottom: t + Math.round(h) }, rcSource: zero, opacity: added.includes(id) ? 0 : 255, fVisible: 1, fSourceClientAreaOnly: 0 });
  }
  fadeThumbs(1, added);
  return true;
}
ipcMain.handle('pop:thumbs', (_e, items) => { try { return setThumbs(items); } catch (e) { log('previews: ' + e.message); return false; } });
// previews without DWM thumbnails: a single capture of the requested windows
ipcMain.handle('previews', async (_e, hwnds) => {
  const want = new Set(hwnds.map(String)), out = {};
  const sources = await desktopCapturer.getSources({ types: ['window'], thumbnailSize: { width: 320, height: 196 } }).catch(() => []);
  for (const s of sources) { const hw = s.id.split(':')[1]; if (want.has(hw) && !s.thumbnail.isEmpty()) out[hw] = s.thumbnail.toDataURL(); }
  return out;
});

let startCache = null;
const startIcons = new Map();
ipcMain.handle('start:apps', async () => {
  if (startCache) return startCache;
  const list = (await safe(call('startapps'))) || [];
  if (list.length) { startCache = list; setTimeout(() => { startCache = null; }, 600000); } // nothing (the helper wasn't ready): asked again next time
  return list;
});
ipcMain.handle('start:icon', async (_e, id) => {
  const u = startIcons.get(id) || tidyIcon(await safe(call('icon', { path: 'shell:AppsFolder\\' + id, size: 256 })));
  if (u) startIcons.set(id, u);
  return u;
});
ipcMain.handle('start:launch', (_e, id) => { explorer('shell:AppsFolder\\' + id); });
ipcMain.handle('start:info', () => ({
  user: os.userInfo().username,
  folders: [['Documents', 'documents'], ['Downloads', 'downloads'], ['Pictures', 'pictures'], ['Music', 'music'], ['Videos', 'videos']].map(([n, k]) => ({ name: n, path: app.getPath(k) })),
}));

let cpuPrev = os.cpus();
function cpuPercent() {
  const now = os.cpus();
  let idle = 0, total = 0;
  now.forEach((c, i) => {
    const p = (cpuPrev[i] || c).times, t = c.times;
    idle += t.idle - p.idle;
    total += (t.user - p.user) + (t.nice - p.nice) + (t.sys - p.sys) + (t.irq - p.irq) + (t.idle - p.idle);
  });
  cpuPrev = now;
  return total ? Math.round(100 * (1 - idle / total)) : 0;
}
ipcMain.handle('stats', async () => ({ cpu: cpuPercent(), memTotal: os.totalmem(), memUsed: os.totalmem() - os.freemem(), uptime: os.uptime(), ...((await safe(call('stats'))) || {}) }));
ipcMain.handle('display:info', () => { const d = display(); return `${Math.round(d.size.width * d.scaleFactor)}×${Math.round(d.size.height * d.scaleFactor)}`; });
// a file dragged out of a Stack (into Explorer, an editor, a chat)
ipcMain.on('file:drag', async (e, p) => {
  const icon = (await app.getFileIcon(p, { size: 'normal' }).catch(() => null)) || nativeImage.createEmpty();
  try { e.sender.startDrag({ file: p, icon }); } catch (err) { log('drag: ' + err.message); } // Electron refuses an empty icon
});

ipcMain.handle('open', (_e, target) => {
  if (/^(control|taskmgr)$/i.test(target)) return run(target); // Windows tools without an ms-settings address
  return /^[a-z-]+:/i.test(target) && !/^[a-z]:\\/i.test(target) ? shell.openExternal(target) : shell.openPath(target);
});
ipcMain.handle('file:icon', (_e, p) => iconFor(p));
// Stacks: the most recent files of a folder in the dock
ipcMain.handle('stack:list', async (_e, dir) => {
  const names = await fs.promises.readdir(dir).catch(() => []);
  const items = await Promise.all(names.filter((n) => !/^(desktop\.ini|thumbs\.db)$/i.test(n) && !n.startsWith('~$')).map(async (n) => {
    const p = path.join(dir, n), st = await fs.promises.stat(p).catch(() => null);
    return st && { name: n, path: p, dir: st.isDirectory(), mtime: st.mtimeMs, size: st.size };
  }));
  const all = items.filter(Boolean).sort((a, b) => b.mtime - a.mtime);
  return { items: all.slice(0, 24), total: all.length };
});
// files dropped on a Stack are copied into its folder (a name already taken gets " (2)", like Explorer)
ipcMain.handle('stack:drop', async (_e, dir, files) => {
  let n = 0;
  for (const src of files) {
    try {
      if (path.dirname(src).toLowerCase() === dir.toLowerCase()) continue;
      const ext = path.extname(src), base = path.basename(src, ext);
      let dest = path.join(dir, base + ext);
      for (let i = 2; fs.existsSync(dest); i++) dest = path.join(dir, `${base} (${i})${ext}`);
      await fs.promises.cp(src, dest, { recursive: true, errorOnExist: true, force: false });
      n++;
    } catch (e) { log(`stack: couldn't copy ${src}: ${e.message}`); }
  }
  return n > 0;
});
// a small thumbnail of a picture, video or PDF, from Windows' own thumbnail cache
ipcMain.handle('file:thumb', async (_e, p) => {
  try { return (await nativeImage.createThumbFromPath(p, { width: 96, height: 96 })).toDataURL(); } catch { return null; }
});
ipcMain.handle('folder:pick', async () => { const r = await dialog.showOpenDialog({ properties: ['openDirectory'] }); return r.canceled ? '' : r.filePaths[0]; });
ipcMain.handle('path:isdir', (_e, p) => { try { return fs.statSync(p).isDirectory(); } catch { return false; } });
ipcMain.handle('power', (_e, action, minutes) => {
  const cmds = { shutdown: 'shutdown /s /t 0', restart: 'shutdown /r /t 0', lock: 'rundll32.exe user32.dll,LockWorkStation', logout: 'shutdown /l', schedule: `shutdown /s /t ${Math.round((minutes || 0) * 60)}`, cancel: 'shutdown /a' };
  if (action === 'sleep') return safe(call('sleep')); // through the helper: the usual rundll32 command hibernates instead, where hibernation is on
  if (cmds[action]) run(cmds[action]);
});
// reminders and timer: as a Nimbus popup, or as a Windows notification when Nimbus banners are off
ipcMain.handle('notify', (_e, title, body) => {
  if (uses('nimbusBanners')) toast({ id: Date.now(), app: 'Nimbus', title, body, img: '', time: Date.now() });
  else new Notification({ title, body }).show();
});
ipcMain.handle('log:path', () => LOG_PATH);
ipcMain.handle('helper:running', () => !!helper);
ipcMain.on('log', (_e, line) => log('ui: ' + line));
ipcMain.handle('quit', () => app.quit());
ipcMain.handle('restart', () => { app.relaunch(); app.quit(); });

// an icon as the page needs it: asked at 256 px (the most detailed image a program carries) and kept at 128. Programs without a
// big image come back as a small one lost in an empty square: only the part with something in it is kept.
function tidyIcon(url) {
  if (!url) return url;
  let img = nativeImage.createFromDataURL(url);
  const { width: w, height: h } = img.getSize();
  if (w <= 128 && h <= 128) return url;
  const px = img.toBitmap();
  let x0 = w, y0 = h, x1 = -1, y1 = -1;
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) if (px[(y * w + x) * 4 + 3] > 8) { if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; }
  if (x1 < 0) return url;
  const side = Math.max(x1 - x0, y1 - y0) + 1;
  if (side < w * 0.55) img = img.crop({ x: Math.max(0, Math.min(w - side, Math.round((x0 + x1 + 1 - side) / 2))), y: Math.max(0, Math.min(h - side, Math.round((y0 + y1 + 1 - side) / 2))), width: side, height: side });
  return (img.getSize().width > 128 ? img.resize({ width: 128, height: 128, quality: 'best' }) : img).toDataURL();
}
async function iconFor(p) {
  let target = p;
  try {
    if (p.toLowerCase().endsWith('.lnk')) {
      const l = shell.readShortcutLink(p);
      target = l.icon && fs.existsSync(l.icon) ? l.icon : l.target && fs.existsSync(l.target) ? l.target : p;
    }
  } catch { /* broken lnk: use the file itself */ }
  if (!/^shell:/i.test(target) && !fs.existsSync(target)) return null;
  const hi = tidyIcon(await safe(call('icon', { path: target, size: 256 })));
  if (hi) return hi;
  try { return (await app.getFileIcon(target, { size: 'large' })).toDataURL(); } catch { return null; }
}

// ---------------------------------------------------------------- automatic updates (versions published on GitHub)
// installed from its own folder (install.ps1) there is nothing on GitHub to follow: an older version there must not replace this one
const follows = app.isPackaged && fs.existsSync(path.join(process.resourcesPath, 'app-update.yml'));
let upd = { state: 'idle' };
function setUpd(u) { upd = u; broadcast('update', { version: app.getVersion(), ...upd }); }
function checkUpdates() { if (!follows) setUpd({ state: app.isPackaged ? 'local' : 'source' }); else autoUpdater.checkForUpdates().catch((e) => setUpd({ state: 'error', msg: e.message })); }
function setupUpdates() {
  if (!follows) { checkUpdates(); return; }
  autoUpdater.autoDownload = true;
  autoUpdater.autoInstallOnAppQuit = true; // if you don't restart right away, it installs the next time Nimbus closes
  autoUpdater.logger = { info: (m) => log('updates: ' + m), warn: (m) => log('updates: ' + m), error: (m) => log('updates: ' + m), debug() {} };
  autoUpdater.on('checking-for-update', () => setUpd({ state: 'checking' }));
  autoUpdater.on('update-available', (i) => setUpd({ state: 'download', next: i.version, pct: 0 }));
  autoUpdater.on('download-progress', (p) => setUpd({ state: 'download', next: upd.next, pct: Math.round(p.percent) }));
  autoUpdater.on('update-not-available', () => setUpd({ state: 'latest' }));
  autoUpdater.on('error', (e) => setUpd({ state: 'error', msg: e.message }));
  autoUpdater.on('update-downloaded', (i) => {
    setUpd({ state: 'ready', next: i.version });
    toast({ id: Date.now(), app: 'Nimbus', title: `Nimbus ${i.version} is ready`, body: 'Restart from Settings → Updates, or it installs the next time Nimbus closes.', time: Date.now() });
  });
  setTimeout(checkUpdates, 15000);
  every(checkUpdates, 6 * 3600000);
}
ipcMain.handle('update:get', () => ({ version: app.getVersion(), ...upd }));
ipcMain.handle('update:check', () => checkUpdates());
ipcMain.handle('update:install', () => { if (app.isQuitting) return; app.isQuitting = true; autoUpdater.quitAndInstall(true, true); });

// ---------------------------------------------------------------- startup and shutdown
app.on('second-instance', (_e, argv) => {
  if (argv.includes('--quit')) { app.quit(); return; } // asked by the installer
  for (const d of docks) { d.hover = true; updateDock(d); }
});
// Nimbus's processes run a little ahead of ordinary programs, so the dock keeps answering when a game takes every
// core; they're idle almost all the time, so this costs the game nothing. New processes (a reloaded page) get it too.
const raised = new Set();
function raisePriority() {
  for (const m of app.getAppMetrics()) {
    if (raised.has(m.pid)) continue;
    try { os.setPriority(m.pid, os.constants.priority.PRIORITY_ABOVE_NORMAL); raised.add(m.pid); } catch { /* gone already */ }
  }
}
if (firstCopy) app.whenReady().then(() => {
  loadConfig();
  raisePriority();
  every(raisePriority, 15000);
  startHelper();
  createWindows();
  setupUpdates();
});
app.on('before-quit', () => {
  app.isQuitting = true;
  for (const t of loops) clearInterval(t);
  // once stdin closes the helper restores the Windows taskbar and banners (even if Nimbus crashes)
  if (helper) { toHelper({ id: 0, cmd: 'appbarRemove', args: {} }); try { helper.stdin.end(); } catch { /* already gone */ } }
});
