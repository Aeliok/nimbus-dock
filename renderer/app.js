// Nimbus — the shell: dock (Floating) or pill (Notch) that morphs into the panel
'use strict';
const fmtTime = (s) => { s = Math.max(0, Math.floor(s || 0)); return `${Math.floor(s / 60)}:${pad(s % 60)}`; };
const fmtGB = (b) => (b / 1073741824).toFixed(1) + ' GB';
const fmtRate = (b) => (b > 1048576 ? (b / 1048576).toFixed(1) + ' MB/s' : b > 1024 ? Math.round(b / 1024) + ' KB/s' : Math.round(b) + ' B/s');
const sameDay = (a, b) => a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();
const timeOf = (ms) => { const d = new Date(ms); return `${pad(d.getHours())}:${pad(d.getMinutes())}`; };

const S = {
  cfg: null, mode: 'bar', tab: 'home', calSub: 'cal',
  windows: [], tray: [], exe: [], dockSig: '',
  media: null, mediaAt: 0, lyrics: null, lyricsKey: '', seeking: false,
  stats: null, netPrev: null, cpuHist: Array(40).fill(0), gpuHist: Array(40).fill(0), netHist: Array(40).fill(0), netRate: { rx: 0, tx: 0 },
  radios: { wifi: null, bt: null }, dark: null, vol: 50, mute: false, bright: null, ssid: '', res: '',
  weather: null, weatherAt: 0, weatherErr: '', place: '',
  walls: [], wallIdx: 0, wallCur: '', wallFilter: '', thumbs: new Map(),
  shutdownAt: 0, weekOffset: 0, selDay: new Date(),
  timer: { mode: 'timer', total: 600, left: 600, running: false, endAt: 0, swStart: 0, swAcc: 0 },
  remDraft: { day: new Date(), allDay: false, mins: ((new Date().getHours() + 1) % 24) * 60 },
  notifs: [], lastToastId: null,
};
const shell = $('#shell');
const saveCfg = (patch) => api.cfgSet(patch).then((c) => { S.cfg = c; });

// ================================================================ shell shape
// The window is fixed along the bottom of the screen: the dock and panel change shape and slide via CSS only.
// The main process receives the visible rectangle (during the animation, the union of both shapes),
// which it uses to let clicks through outside the dock and to place popups and notifications.
let shellW = 0, shellH = 0, settleT = 0;
const gap = () => (S.cfg?.snapEdge ? 0 : 8);
const rectOf = (w, h) => ({ x: Math.round((innerWidth - w) / 2), y: Math.round(innerHeight - gap() - h), w, h });
function activeFace() {
  if (S.mode === 'panel') return $('#panel');
  return S.cfg.layout === 'notch' ? $('#notch') : $('#dock');
}
function fit() {
  if (!S.cfg) return;
  const f = activeFace(), w = f.offsetWidth, h = f.offsetHeight;
  if (!w || !h || (w === shellW && h === shellH)) return;
  api.shellRect(rectOf(Math.max(w, shellW), Math.max(h, shellH)), false, S.mode);
  shellW = w; shellH = h;
  shell.style.width = w + 'px';
  shell.style.height = h + 'px';
  clearTimeout(settleT);
  settleT = setTimeout(settle, 600); // settle anyway if the animation doesn't start (same size)
  kickGlass();
}
function settle() {
  api.shellRect(rectOf(shellW, shellH), true, S.mode);
  reportMinRects();
}
window.addEventListener('resize', () => { settle(); kickGlass(); }); // screen or scale changed
api.on('hidden', (h) => { shell.classList.toggle('hidden', h); if (h) api.popHide(); kickGlass(); });

// Liquid Glass: the wallpaper is drawn behind the shell at the exact spot it occupies on the desktop, then blurred in CSS.
// While the shell morphs or slides its position is updated every frame so the blur stays aligned with the desktop.
const GLASS_PAD = 40; // the blurred layer overflows the shell by this much (see .bg.wallglass::before) so its edges stay solid
let glass = null, glassUntil = 0, glassRaf = 0;
api.on('glass', (g) => {
  glass = g;
  const bg = $('.bg');
  bg.classList.toggle('wallglass', !!g);
  if (g) bg.style.setProperty('--wall', `url("${g.url}")`);
  kickGlass();
});
function placeGlass() {
  if (!glass) return;
  const r = shell.getBoundingClientRect(), bg = $('.bg');
  const k = Math.max(glass.dw / glass.iw, glass.dh / glass.ih), w = glass.iw * k, h = glass.ih * k; // wallpaper "fill" mode
  const x0 = (glass.dw - w) / 2, y0 = (glass.dh - h) / 2;
  bg.style.setProperty('--gw', w + 'px');
  bg.style.setProperty('--gh', h + 'px');
  bg.style.setProperty('--gx', (x0 - glass.left - r.left + GLASS_PAD) + 'px');
  bg.style.setProperty('--gy', (y0 - glass.top - r.top + GLASS_PAD) + 'px');
}
function kickGlass(ms = 750) {
  glassUntil = performance.now() + ms;
  if (glassRaf) return;
  const loop = () => { placeGlass(); glassRaf = performance.now() < glassUntil ? requestAnimationFrame(loop) : 0; };
  glassRaf = requestAnimationFrame(loop);
}
shell.addEventListener('transitionend', (e) => {
  if (e.target !== shell || (e.propertyName !== 'width' && e.propertyName !== 'height')) return;
  clearTimeout(settleT); settleT = setTimeout(settle, 30);
});
for (const id of ['#dock', '#notch', '#panel']) new ResizeObserver(() => fit()).observe($(id));

function applyLayout() {
  applyTheme(S.cfg);
  setMode(S.mode);
}
function setMode(m) {
  S.mode = m;
  shell.dataset.mode = m;
  api.shellMode(m);
  $$('.face').forEach((f) => f.classList.toggle('on', f === activeFace()));
  fit();
  if (m === 'panel') refreshTab();
}
// opened on purpose (click, keys, drag) the panel stays until you click elsewhere or press Esc;
// opened just by hovering the notch it closes again when the mouse leaves
function openPanel(tab, how = 'click') {
  api.log(`openPanel ${tab} ${how} (mode ${S.mode})`);
  api.popHide();
  if (S.mode !== 'panel') api.hold('sticky', how !== 'hover');
  if (tab) selectTab(tab);
  if (S.mode !== 'panel') setMode('panel');
}
let trimT = 0;
function closePanel() {
  if (S.mode !== 'panel') return;
  api.log('closePanel from ' + (new Error().stack.split('\n')[2] || '').trim());
  if (document.activeElement?.tagName === 'INPUT') document.activeElement.blur();
  setMode('bar');
  clearTimeout(trimT); trimT = setTimeout(api.trimMemory, 8000); // free the panel's images once it's been closed for a while
}
api.on('openPanel', (tab) => openPanel(tab));
api.on('closePanel', closePanel);
api.on('startkey', () => { if (S.mode === 'panel' && S.tab === 'start') closePanel(); else openPanel('start'); });
document.addEventListener('keydown', (e) => { if (e.key === 'Escape') closePanel(); });
$('#panel').addEventListener('pointerdown', () => api.hold('sticky', true)); // using a panel opened by hover keeps it open
// while typing in a field the panel doesn't close when the mouse leaves
document.addEventListener('focusin', (e) => { if ((e.target.tagName === 'INPUT' && e.target.type !== 'range') || e.target.tagName === 'TEXTAREA') api.hold('input', true); });
document.addEventListener('focusout', (e) => { if (e.target.tagName === 'INPUT' || e.target.tagName === 'TEXTAREA') api.hold('input', false); });

// Notch: hovering the pill opens the panel
let notchT = 0;
$('.pill').addEventListener('mouseenter', () => { clearTimeout(notchT); notchT = setTimeout(() => { if (S.mode === 'bar') openPanel('home', 'hover'); }, 180); });
$('.pill').addEventListener('mouseleave', () => clearTimeout(notchT));

// rectangle of an element to place popups: above the bar (dock) or above the element (panel)
function anchorOf(node) {
  const r = node.getBoundingClientRect();
  const top = S.mode === 'bar' ? shell.getBoundingClientRect().top : node.closest('.pdock, .card')?.getBoundingClientRect().top ?? r.top;
  return { x: r.left, w: r.width, top };
}

// ================================================================ dock
$('#startBtn').innerHTML = ico('win', 18);
$('#panelBtn').innerHTML = ico('widgets', 18);
$('#quickBtn').innerHTML = ico('wifi', 15) + ico('vol', 15);
$('#notifBtn').innerHTML = ico('bell', 16);
for (const b of $$('.chev')) b.innerHTML = ico('up', 15);
$('#panelDesktop').innerHTML = ico('monitor', 15);
$('#startBtn').onclick = () => openPanel('start');
$('#startBtn').oncontextmenu = (e) => { e.preventDefault(); api.helper('keys', { vks: [0x5b] }); }; // Windows Start
$('#panelBtn').onclick = () => openPanel(S.tab === 'start' ? 'home' : S.tab);
$('#quickBtn').onclick = () => openPanel('controls');
$('#notifBtn').onclick = () => openPanel('notifs');
$('#notifBtn').oncontextmenu = (e) => { e.preventDefault(); api.helper('keys', { vks: [0x5b, 0x4e] }); }; // Windows notification center
$('#dockClock').onclick = () => openPanel('calendar');
$('#desktopBtn').onclick = () => api.helper('keys', { vks: [0x5b, 0x44] });
$('#panelDesktop').onclick = () => { closePanel(); api.helper('keys', { vks: [0x5b, 0x44] }); };
// tray apps behind an arrow, like Windows: it turns while the tray is open
for (const b of $$('.chev')) b.onclick = () => {
  if (b.classList.contains('open')) { api.popHide(); return; }
  $$('.chev').forEach((x) => x.classList.toggle('open', x === b));
  api.popShow('tray', S.tray, anchorOf(b), false);
};
api.on('pop:closed', () => $$('.chev').forEach((x) => x.classList.remove('open')));
// a click anywhere else in the dock or panel closes the open popup (the buttons that toggle one handle it themselves)
document.addEventListener('pointerdown', (e) => { if (!e.target.closest('.chev, .stack')) api.popHide(); }, true);
for (const b of $$('.bar > button')) b.addEventListener('mouseenter', () => { if (b.id !== 'trayBtn') api.popHide(); });
// mouse wheel over quick settings: volume
// mouse wheel: over an app it cycles its windows, over the rest of the dock it changes the volume
let wheelAt = 0;
// app rows that don't fit scroll sideways; the edges fade where there's more
function markOverflow() {
  for (const box of [$('#apps'), $('#panelApps')]) {
    const ovf = box.scrollWidth > box.clientWidth + 2;
    box.classList.toggle('ovf', ovf);
    box.classList.toggle('at-start', ovf && box.scrollLeft < 4);
    box.classList.toggle('at-end', ovf && box.scrollLeft + box.clientWidth > box.scrollWidth - 4);
  }
}
for (const box of [$('#apps'), $('#panelApps')]) { box.addEventListener('scroll', markOverflow, { passive: true }); new ResizeObserver(markOverflow).observe(box); }
for (const zone of [$('.bar'), $('.pdock')]) zone.addEventListener('wheel', (e) => {
  const row = e.target.closest('#apps, #panelApps');
  if (row && row.scrollWidth > row.clientWidth + 2) { row.scrollLeft += (Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY) * 1.2; return; }
  const a = e.target.closest('.app:not(.stack)');
  if (a) {
    const wins = a._item.wins;
    if (wins.length < 1 || Date.now() - wheelAt < 220) return;
    wheelAt = Date.now();
    const cur = wins.findIndex((w) => w.active), dir = e.deltaY > 0 ? 1 : -1;
    const next = wins[((cur < 0 ? (dir > 0 ? -1 : 0) : cur) + dir + wins.length) % wins.length];
    api.helper('winact', { hwnd: next.hwnd, toggle: false });
    return;
  }
  S.vol = Math.max(0, Math.min(100, S.vol + (e.deltaY < 0 ? 2 : -2)));
  S.mute = false;
  api.helper('volset', { v: S.vol });
  if (S.cfg.island === false) api.popShow('tip', { text: `Volume ${S.vol}%` }, anchorOf(e.target.closest('button, .sep, #apps') || $('#quickBtn')), true); // otherwise the island shows it
}, { passive: true });

// dock items: pinned apps + open unpinned apps (grouped by executable)
const iconCache = new Map();
const base = (p) => (p || '').split('\\').pop().toLowerCase();
const appName = (exe) => cap((exe || '').split('\\').pop().replace(/\.exe$/i, '')) || 'App';
function dockItems() {
  const groups = new Map();
  for (const w of S.windows) {
    if (!w.exe) continue;
    const k = base(w.exe);
    if (!groups.has(k)) groups.set(k, { exe: w.exe, wins: [] });
    groups.get(k).wins.push(w);
  }
  const items = S.cfg.pinned.map((p, i) => {
    const k = S.exe[i] || base(p.path);
    const g = groups.get(k);
    groups.delete(k);
    return { key: 'p:' + p.path, pinned: true, idx: i, name: p.name, path: p.path, wins: g ? g.wins : [] };
  });
  for (const [k, g] of groups) items.push({ key: 'r:' + k, pinned: false, name: appName(g.exe), path: g.exe, wins: g.wins });
  return items;
}
async function renderApps() {
  S.exe = await api.exeNames(S.cfg.pinned.map((p) => p.path));
  S.dockSig = '';
  updateDock();
}
async function updateDock() {
  const items = dockItems();
  const missing = [...new Set(items.map((it) => it.path))].filter((p) => !iconCache.has(p));
  if (missing.length) {
    missing.forEach((p) => iconCache.set(p, null));
    const icons = await api.appIcons(missing);
    missing.forEach((p, i) => iconCache.set(p, icons[i]));
    S.dockSig = '';
  }
  if (typeof iconStyled === 'function' && iconStyled()) await themeIcons(items.map((it) => iconCache.get(it.path)));
  // apps live in the dock and, in Notch mode, in the strip at the bottom of the panel
  const boxes = [$('#apps'), $('#panelApps')];
  const sig = items.map((it) => it.key + (iconCache.get(it.path) ? '+' : '')).join('|') + (typeof iconThemeKey === 'function' ? iconThemeKey() : '');
  if (sig !== S.dockSig) {
    S.dockSig = sig;
    for (const box of boxes) {
      box.innerHTML = '';
      items.forEach((it, i) => {
        if (!it.pinned && i > 0 && items[i - 1].pinned) box.appendChild(el('<div class="sep run-sep"></div>'));
        const ic = typeof shownIcon === 'function' ? shownIcon(iconCache.get(it.path)) : iconCache.get(it.path);
        const a = el(`<div class="app">${ic ? `<img src="${ic}" alt="">` : `<div class="ph">${esc(it.name[0] || '?')}</div>`}</div>`);
        a.onclick = (e) => clickApp(a, e);
        // middle click: closes the app's windows (like the Windhawk mod); launches it if it isn't open
        a.onauxclick = (e) => {
          if (e.button !== 1) return;
          const hw = a._item.wins.map((w) => w.hwnd);
          if (hw.length) { api.helper('winclose', { hwnds: hw }); api.popHide(); } else launch(a);
        };
        a.oncontextmenu = (e) => { e.preventDefault(); showAppMenu(a); };
        a.onmouseenter = () => hoverApp(a);
        a.onmouseleave = () => hoverApp(null);
        wireDrag(a);
        box.appendChild(a);
      });
    }
  }
  boxes.forEach((box) => $$('.app', box).forEach((a, i) => {
    const it = items[i];
    a._item = it;
    a.classList.toggle('run', it.wins.length > 0);
    if (typeof decorateApp === 'function') decorateApp(a, it);
    requestAnimationFrame(markOverflow);
    a.classList.toggle('multi', it.wins.length > 1);
    a.classList.toggle('active', it.wins.some((w) => w.active));
  }));
  if (hoverFor?.isConnected && hoverFor._item.wins.length) showHover(hoverFor); // windows opened or closed while you look at the previews
  reportMinRects();
}
api.on('windows', (list) => { S.windows = list || []; updateDock(); });

// app name or previews of its windows, on hover
let hoverT = 0, hoverFor = null, lastPreview = 0;
function hoverApp(a) {
  clearTimeout(hoverT);
  if (hoverFor && lastPreview) lastPreview = Date.now(); // leaving an app whose previews were showing
  hoverFor = a;
  if (a && !a._item.wins.length && lastPreview) api.popHide(); // no windows: no previews (and no label)
  if (a && !S.dragging && a._item.wins.length) hoverT = setTimeout(() => showHover(a), Date.now() - lastPreview < 600 ? 0 : 140);
}
function showHover(a) {
  if (!a.isConnected) return;
  const it = a._item;
  lastPreview = Date.now();
  if (!it.wins.length) return; // no labels on the dock: only previews of open windows
  api.popShow('previews', {
    path: it.path,
    icon: iconCache.get(it.path) || '',
    wins: it.wins.slice(0, 6).map((w) => ({ hwnd: w.hwnd, title: w.title, active: w.active })),
  }, anchorOf(a), true);
}

// reorder by dragging (an open app dragged among the pinned ones gets pinned)
const DRAG = 'application/x-nimbus-app';
function wireDrag(a) {
  a.draggable = true;
  a.ondragstart = (e) => {
    S.dragging = true; api.popHide(); api.hold('input', true);
    e.dataTransfer.setData(DRAG, a._item.key);
    e.dataTransfer.effectAllowed = 'move';
    a.classList.add('dragging');
  };
  a.ondragend = () => { S.dragging = false; api.hold('input', false); a.classList.remove('dragging'); $$('.app.drop-l, .app.drop-r').forEach((x) => x.classList.remove('drop-l', 'drop-r')); };
  a.ondragover = (e) => {
    if (!e.dataTransfer.types.includes(DRAG) || !a._item.pinned) return;
    e.preventDefault();
    const r = a.getBoundingClientRect(), after = e.clientX > r.left + r.width / 2;
    a.classList.toggle('drop-l', !after); a.classList.toggle('drop-r', after);
  };
  a.ondragleave = () => a.classList.remove('drop-l', 'drop-r');
  a.ondrop = (e) => {
    if (!e.dataTransfer.types.includes(DRAG) || !a._item.pinned) return;
    e.preventDefault(); e.stopPropagation();
    const after = a.classList.contains('drop-r');
    a.classList.remove('drop-l', 'drop-r');
    const key = e.dataTransfer.getData(DRAG);
    const src = dockItems().find((it) => it.key === key);
    if (!src || src.key === a._item.key) return;
    const pinned = S.cfg.pinned.filter((p) => 'p:' + p.path !== key);
    let at = pinned.findIndex((p) => 'p:' + p.path === a._item.key);
    if (after) at++;
    pinned.splice(at, 0, { name: src.name, path: src.path });
    saveCfg({ pinned }).then(renderApps);
  };
}
// drag an .exe/.lnk onto the dock to add it
const bar = $('.bar');
bar.addEventListener('dragover', (e) => { if (!e.dataTransfer.types.includes('Files')) return; e.preventDefault(); $('#dock').classList.add('drop'); springOver(); });
bar.addEventListener('dragleave', () => { $('#dock').classList.remove('drop'); springOff(); });
bar.addEventListener('drop', (e) => {
  if (!e.dataTransfer.types.includes('Files')) return;
  e.preventDefault(); springOff();
  $('#dock').classList.remove('drop');
  dropOnDock([...e.dataTransfer.files].map((f) => api.filePath(f)));
});
// files held over the dock (or the notch) for a moment open the Shelf, so you can drop them there
let springT = 0;
function springOver() {
  if (springT || S.mode === 'panel') return;
  springT = setTimeout(() => { springT = 0; api.hold('drag', true); openPanel('shelf', 'drag'); }, 550);
}
function springOff() { clearTimeout(springT); springT = 0; }
$('.pill').addEventListener('dragover', (e) => { if (e.dataTransfer.types.includes('Files')) { e.preventDefault(); springOver(); } });
$('.pill').addEventListener('dragleave', springOff);
$('#panel').addEventListener('dragover', (e) => { // files held over another tab: switch to the Shelf
  if (!e.dataTransfer.types.includes('Files') || S.tab === 'shelf' || springT) return;
  springT = setTimeout(() => { springT = 0; selectTab('shelf'); }, 550);
});
$('#panel').addEventListener('dragleave', (e) => { if (!e.relatedTarget) springOff(); });
document.addEventListener('drop', () => api.hold('drag', false));
document.addEventListener('dragleave', (e) => { if (!e.relatedTarget) api.hold('drag', false); }); // the drag left the window
function addApps(paths) {
  const add = paths.filter((p) => /\.(exe|lnk)$/i.test(p) && !S.cfg.pinned.some((x) => x.path.toLowerCase() === p.toLowerCase()))
    .map((p) => ({ name: cap(p.split('\\').pop().replace(/\.(exe|lnk)$/i, '')), path: p }));
  if (add.length) saveCfg({ pinned: [...S.cfg.pinned, ...add] }).then(renderApps);
}

// Win+1…9: opens or activates the app in that position
api.on('appkey', (n) => { const a = $$('#apps .app')[n - 1]; if (a) clickApp(a, {}); });

// where minimized windows go: onto their app's icon
let minT = 0;
function reportMinRects() {
  clearTimeout(minT);
  minT = setTimeout(() => {
    if (S.mode !== 'bar') return;
    const box = (n) => { const r = n.getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom].map(Math.round); };
    const items = [];
    if (S.cfg.layout === 'floating') $$('#apps .app').forEach((a) => (a._item?.wins || []).forEach((w) => items.push({ hwnd: w.hwnd, rect: box(a) })));
    api.minRects(items, box(shell));
  }, 300);
}

function launch(a) {
  a.classList.remove('launch'); void a.offsetWidth; a.classList.add('launch');
  api.launch(a._item.path);
}
function clickApp(a, e) {
  const { wins } = a._item;
  if (!wins.length || e.shiftKey) { launch(a); return; }
  const ai = wins.findIndex((w) => w.active);
  if (ai >= 0 && wins.length > 1) api.helper('winact', { hwnd: wins[(ai + 1) % wins.length].hwnd, toggle: false });
  else api.helper('winact', { hwnd: (ai >= 0 ? wins[ai] : wins[0]).hwnd, toggle: true });
  if (S.mode === 'panel') closePanel();
}
// right-click menu like Windows': the app's recent files, quick actions, pin/close
const ACTIONS = [
  [/chrome\.exe$/i, [['New incognito window', ['--incognito']], ['New window', ['--new-window']]]],
  [/msedge\.exe$/i, [['New InPrivate window', ['--inprivate']], ['New window', ['--new-window']]]],
  [/brave\.exe$/i, [['New private window', ['--incognito']], ['New window', ['--new-window']]]],
  [/opera(_gx)?\.exe$|launcher\.exe$/i, [['New private window', ['--private']]]],
  [/firefox\.exe$/i, [['New private window', ['-private-window']], ['New window', ['-new-window']]]],
  [/code\.exe$/i, [['New window', ['--new-window']]]],
];
async function showAppMenu(a) {
  clearTimeout(hoverT); hoverFor = null;
  const it = a._item, anchor = anchorOf(a);
  const data = { name: it.name, path: it.path, icon: iconCache.get(it.path) || '', pinned: it.pinned, hwnds: it.wins.map((w) => w.hwnd), snapHw: (it.wins.find((w) => w.active) || it.wins[0])?.hwnd || 0, recent: [], actions: [] };
  api.popShow('menu', data, anchor, false);
  const info = await api.appsRecent(it.wins[0]?.exe || it.path).catch(() => null);
  if (!info) return;
  data.recent = info.files;
  data.exe = info.exe;
  data.actions = (ACTIONS.find(([re]) => re.test(info.exe))?.[1] || []).filter(([, args]) => args[0]);
  if (data.recent.length || data.actions.length) api.popShow('menu', data, anchor, false);
}

// tray apps: in the dock behind the ^ button, in the Notch panel directly in the strip
api.on('tray', (list) => { S.tray = list || []; renderTray(); });
function renderTray() {
  for (const b of $$('.chev')) b.hidden = !S.tray.length;
}

// ================================================================ Notch
function renderNotch() {
  const pill = $('.pill'), m = S.media, now = new Date();
  pill.classList.toggle('has-media', !!m);
  pill.classList.toggle('playing', !!m?.playing);
  pill.classList.toggle('noart', !m?.thumb);
  if (m?.thumb && $('.pill-art').src !== m.thumb) $('.pill-art').src = m.thumb;
  $('.pill-text').innerHTML = m
    ? `<b>${esc(m.title)}</b> <i>· ${esc(m.artist)}</i>`
    : `<b>${pad(now.getHours())}:${pad(now.getMinutes())}</b> <i>· ${D3[now.getDay()]}, ${MONTHS[now.getMonth()].slice(0, 3)} ${now.getDate()}</i>`;
}

// ================================================================ panel: tabs
const TABS_L = [['start', 'win', 'Start'], ['home', 'home', 'Home'], ['music', 'music', 'Music'], ['controls', 'sliders', 'Controls'], ['monitor', 'activity', 'System'], ['calendar', 'calendar', 'Calendar'], ['weather', 'cloud', 'Weather'], ['walls', 'image', 'Wallpapers']];
const TABS_R = [['clipboard', 'clip', 'Clipboard and emoji (Win+V)'], ['notifs', 'bell', 'Notifications'], ['shelf', 'inbox', 'Shelf'], ['power', 'power', 'Power'], ['settings', 'settings', 'Settings']];
for (const [list, box] of [[TABS_L, '#tabsLeft'], [TABS_R, '#tabsRight']]) {
  for (const [id, icon, title] of list) {
    const b = el(`<button data-tab="${id}">${ico(icon, 15)}</button>`);
    b.onclick = () => (S.tab === id ? closePanel() : selectTab(id)); // the open tab's button closes the panel
    $(box).appendChild(b);
  }
}
const body = $('#body');
const tabEl = {};
function selectTab(id) {
  S.tab = id;
  api.hold('shelf', id === 'shelf'); // the Shelf stays open while you go and get files
  $$('.tabs button').forEach((b) => b.classList.toggle('on', b.dataset.tab === id));
  $('.panel-inner').classList.toggle('cal-tab', id === 'calendar');
  Object.entries(tabEl).forEach(([k, t]) => t.classList.toggle('on', k === id));
  refreshTab();
}
$$('#calSeg button').forEach((b) => { b.onclick = () => { S.calSub = b.dataset.sub; renderCalendar(); }; });

function mediaCardHTML(cls) {
  return `<div class="card ${cls}">
    <div class="art ph" data-art>${ico('music', 20)}</div>
    <div class="col grow" style="min-width:0">
      <b class="ellip" data-title>Nothing playing</b>
      <span class="sub ellip" data-artist>—</span>
      ${cls === 'h-media' ? '<div class="prog" style="margin-top:6px"><i data-prog></i></div><div class="times"><span data-pos>0:00</span><span data-dur>0:00</span></div>' : '<span class="sub ellip" data-src></span>'}
    </div>
    ${cls === 'h-media' ? `<div class="row" style="gap:2px"><button class="ibtn" data-m="prev">${ico('prev', 13)}</button><button class="ibtn play" data-m="toggle" data-pp>${ico('play', 15)}</button><button class="ibtn" data-m="next">${ico('next', 13)}</button></div>` : ''}
  </div>`;
}
function buildTabs() {
  tabEl.home = el(`<div class="tab">
    ${mediaCardHTML('h-media')}
    <div class="card h-toggles">
      <div class="row" style="justify-content:space-between">
        <button class="tog" data-radio="wifi" title="Wi-Fi">${ico('wifi', 14)}</button>
        <button class="tog" data-radio="bt" title="Bluetooth">${ico('bt', 14)}</button>
        <button class="tog" data-dark title="Dark mode">${ico('moon', 14)}</button>
        <button class="tog" data-mute title="Mute">${ico('vol', 14)}</button>
      </div>
      <div class="slider-wrap"><input type="range" min="0" max="100" data-vol>${ico('vol', 11)}<span class="pct"></span></div>
    </div>
    <div class="card date-card" data-goto="calendar"><div class="wd" data-wd></div><div class="dn" data-dn></div><div class="sub ellip" data-next></div></div>
    <div class="card h-weather" data-goto="weather"><div class="row" data-wnow><span class="sub">Weather…</span></div><div class="sub" data-wcond></div><div class="sub" data-wmm></div></div>
    <div class="card h-stats" data-goto="monitor">
      <div class="row"><span class="lbl grow">CPU</span><b data-cpu>–</b></div><div class="meter cpu"><i data-cpum></i></div>
      <div class="row"><span class="lbl grow">RAM</span><span class="sub" data-ram>–</span></div><div class="meter ram"><i data-ramm></i></div>
      <span class="sub" data-net>↓ – ↑ –</span>
    </div>
  </div>`);

  tabEl.music = el(`<div class="tab">
    ${mediaCardHTML('m-info')}
    <div class="card m-ctrl">
      <div class="row">
        <button class="ibtn dim" data-m="shuffle" data-shuf>${ico('shuffle', 13)}</button>
        <button class="ibtn" data-m="prev">${ico('prev', 14)}</button>
        <button class="ibtn play" data-m="toggle" data-pp>${ico('play', 16)}</button>
        <button class="ibtn" data-m="next">${ico('next', 14)}</button>
        <button class="ibtn dim" data-m="repeat" data-rep>${ico('repeat', 13)}</button>
      </div>
      <div class="row" style="gap:8px"><span class="sub" data-pos>0:00</span><input type="range" class="thin grow" min="0" max="1000" value="0" data-seek><span class="sub" data-dur>0:00</span></div>
    </div>
    <div class="card m-lyrics"><div class="cur ellip" data-l0>No lyrics available</div><div class="nx ellip" data-l1></div><div class="nx ellip" data-l2></div></div>
  </div>`);

  const tile = (attr, icon, title, sub) => `<button class="tile" ${attr}><span class="tog">${ico(icon, 13)}</span><span class="ellip"><b>${title}</b><span class="sub" data-sub>${sub}</span></span></button>`;
  tabEl.controls = el(`<div class="tab">
    <div class="ctl-grid">
      ${tile('data-radio="wifi"', 'wifi', 'Wi-Fi', '–')}
      ${tile('data-radio="bt"', 'bt', 'Bluetooth', '–')}
      ${tile('data-open="ms-settings:notifications"', 'bell', 'Do not disturb', 'Notifications')}
      ${tile('data-open="ms-screenclip:"', 'crop', 'Snip', 'Screen capture')}
      ${tile('data-eth', 'eth', 'Ethernet', '–')}
      ${tile('data-open="ms-settings:display"', 'monitor', 'Display', '–')}
      ${tile('data-dark', 'moon', 'Dark mode', '–')}
      ${tile('data-rec', 'rec', 'Record', 'Game Bar')}
    </div>
    <div class="ctl-side">
      <div class="slider-wrap"><input type="range" min="0" max="100" data-vol>${ico('vol', 11)}<span class="pct"></span></div>
      <div class="slider-wrap" data-brightwrap><input type="range" min="0" max="100" data-bright>${ico('sun', 11)}<span class="pct"></span></div>
      <div class="mix-mini" data-mixmini></div>
      <div class="tiles">
        ${tile('data-wifilist', 'wifi', 'Networks', 'Wi-Fi list')}
        ${tile('data-audio', 'vol', 'Audio', 'Mixer')}
      </div>
      <div class="batts" data-batts></div>
    </div>
    <div class="card wifi-view">
      <div class="row"><button class="ibtn" data-wifiback>${ico('left', 14)}</button><span class="lbl grow">Wi-Fi networks</span><button class="chip" data-open="ms-settings:network-wifi">More settings</button></div>
      <div class="wifi-list"></div>
    </div>
    <div class="card audio-view">
      <div class="row"><button class="ibtn" data-audioback>${ico('left', 14)}</button><span class="lbl grow">Audio</span><button class="chip" data-open="ms-settings:apps-volume">Windows mixer</button></div>
      <div class="audio-cols">
        <div class="col"><span class="sub">Output</span><div class="out-list"></div></div>
        <div class="col grow"><span class="sub">App volume</span><div class="mix-list"></div></div>
      </div>
    </div>
  </div>`);

  tabEl.start = el(`<div class="tab"><div class="start">
    <label class="txt start-search">${ico('search', 14)}<input placeholder="Apps, files, settings, math (2*48), conversions (10 usd to eur)  ·  arrows and Enter" data-ssearch spellcheck="false"></label>
    <div class="start-grid"></div>
    <div class="row start-foot">
      <span class="avatar">${ico('user', 14)}</span><b data-suser></b><span class="grow"></span>
      <span class="row" data-sfolders style="gap:2px"></span>
      <button class="ibtn" data-open="ms-settings:" title="Settings">${ico('settings', 15)}</button>
      <button class="ibtn" data-goto="power" title="Power">${ico('power', 15)}</button>
    </div>
  </div></div>`);

  const mon = (id, color, title) => `<div class="card mon" data-mon="${id}"><div class="row"><span class="dot" style="background:${color}"></span><span class="lbl">${title}</span></div><div><div class="big" data-v>–</div><div class="sub" data-s></div></div></div>`;
  tabEl.monitor = el(`<div class="tab">${mon('cpu', 'var(--s-cpu)', 'Processor')}${mon('gpu', 'var(--s-gpu)', 'Graphics')}${mon('ram', 'var(--s-ram)', 'Memory')}${mon('disk', 'var(--s-disk)', 'Disk')}${mon('net', 'var(--s-net)', 'Network')}</div>`);
  tabEl.calendar = el('<div class="tab"></div>');
  tabEl.weather = el('<div class="tab"><div class="card w-now"><span class="sub">Loading weather…</span></div></div>');
  tabEl.walls = el(`<div class="tab"><div class="walls">
    <div class="row">
      <label class="txt">${ico('search', 13)}<input placeholder="Search wallpapers" data-wsearch spellcheck="false"></label>
      <span class="sub grow ellip" data-wname style="text-align:center"></span>
      <button class="ibtn" data-wprev>${ico('left', 14)}</button><button class="ibtn" data-wnext>${ico('right', 14)}</button>
      <button class="ibtn" data-wfolder title="Choose folder">${ico('folder', 14)}</button>
    </div>
    <div class="carousel"><div class="track"></div></div>
  </div></div>`);
  tabEl.clipboard = el(`<div class="tab"><div class="card clips">
    <div class="row"><div class="seg small" data-cseg><button data-csub="clips">Clipboard</button><button data-csub="emoji">Emoji</button></div><span class="grow"></span>
      <label class="txt csearch" data-esearchw>${ico('search', 12)}<input placeholder="Search emoji" data-esearch spellcheck="false"></label>
      <button class="chip" data-cclear>Clear</button></div>
    <div class="clist"></div>
  </div></div>`);
  tabEl.notifs = el(`<div class="tab"><div class="card notifs">
    <div class="row"><span class="lbl grow">Notifications</span><button class="chip" data-nclear>Clear all</button></div>
    <div class="nlist"></div>
  </div></div>`);
  tabEl.shelf = el('<div class="tab"><div class="card shelf"><span class="lbl">Shelf</span><div class="items"></div></div></div>');
  tabEl.power = el('<div class="tab"><div class="card pw"></div></div>');
  tabEl.settings = el('<div class="tab"><div class="card set"></div></div>');
  Object.values(tabEl).forEach((t) => body.appendChild(t));
  wireTabs();
}

function wireTabs() {
  body.addEventListener('click', (e) => {
    const t = e.target;
    const m = t.closest('[data-m]');
    if (m) { api.helper('media', { action: m.dataset.m }).catch(() => {}); return; }
    const g = t.closest('[data-goto]');
    if (g) { selectTab(g.dataset.goto); return; }
    const r = t.closest('[data-radio]');
    if (r) { toggleRadio(r.dataset.radio); return; }
    if (t.closest('[data-dark]')) { setDark(!S.dark); return; }
    if (t.closest('[data-mute]')) { S.mute = !S.mute; api.helper('mute', { m: S.mute }); renderToggles(); return; }
    const o = t.closest('[data-open]');
    if (o) { api.open(o.dataset.open); closePanel(); return; }
    if (t.closest('[data-rec]')) { closePanel(); setTimeout(() => api.helper('keys', { vks: [0x5b, 0x12, 0x52] }), 250); return; }
    if (t.closest('[data-eth]')) { api.open('ms-settings:network-ethernet'); closePanel(); return; }
    if (t.closest('[data-wifilist]')) { tabEl.controls.classList.add('wifi'); renderWifi(); return; }
    if (t.closest('[data-wifiback]')) { tabEl.controls.classList.remove('wifi'); return; }
    if (t.closest('[data-audio]')) { tabEl.controls.classList.add('audio'); renderAudio(); return; }
    if (t.closest('[data-audioback]')) { tabEl.controls.classList.remove('audio'); return; }
    const out = t.closest('[data-out]');
    if (out) { api.helper('setoutput', { id: out.dataset.out }).then(renderAudio); return; }
    const sm = t.closest('[data-smute]');
    if (sm) { api.helper('sessionmute', { pid: +sm.dataset.smute, m: sm.matches('.on, [data-on]') }).then(() => (sm.closest('[data-mixmini]') ? renderMixMini() : renderAudio())); return; }
    const net = t.closest('[data-ssid]');
    if (net) { connectWifi(net); return; }
    if (t.closest('[data-nclear]')) { dismissNotifs(S.notifs.map((n) => n.id)); return; }
    const nx = t.closest('[data-ndis]');
    if (nx) { dismissNotifs([+nx.dataset.ndis]); return; }
    const nc = t.closest('[data-napp]');
    if (nc) { api.startLaunch(nc.dataset.napp); closePanel(); return; }
    const sa = t.closest('[data-si]');
    if (sa) runStart(startShown[+sa.dataset.si]);
  });
  body.addEventListener('contextmenu', async (e) => {
    // Start: right-click an app (or a program found by search) to pin it to the dock
    const sa = e.target.closest('.sapp[data-si]');
    if (sa) {
      e.preventDefault();
      const it = startShown[+sa.dataset.si];
      if (!it || !(it.kind === 'app' || (it.kind === 'file' && /\.(exe|lnk)$/i.test(it.path)))) return;
      const p = it.kind === 'app' ? await api.startPinPath(it.id, it.name) : it.path;
      const pinned = S.cfg.pinned.some((x) => x.path.toLowerCase() === p.toLowerCase());
      api.popShow('startctx', { name: it.name, path: p, id: it.id || '', pinned, file: /^[a-z]:\\/i.test(p) }, anchorOf(sa), false);
      return;
    }
    const r = e.target.closest('[data-radio]');
    if (r) { e.preventDefault(); api.open(r.dataset.radio === 'bt' ? 'ms-settings:bluetooth' : 'ms-settings:network-wifi'); closePanel(); }
  });
  let volT = 0;
  $$('[data-vol]').forEach((v) => v.addEventListener('input', () => {
    S.vol = +v.value; paintRange(v);
    clearTimeout(volT); volT = setTimeout(() => api.helper('volset', { v: S.vol }), 40);
  }));
  let brT = 0;
  $$('[data-bright]').forEach((v) => v.addEventListener('input', () => {
    S.bright = +v.value; paintRange(v);
    clearTimeout(brT); brT = setTimeout(() => api.helper('brightset', { v: S.bright }).catch(() => {}), 60);
  }));
  const seek = $('[data-seek]');
  seek.addEventListener('input', () => { S.seeking = true; paintRange(seek); });
  seek.addEventListener('change', () => {
    const m = S.media;
    if (m?.duration) {
      const t = (seek.value / 1000) * m.duration;
      api.helper('media', { action: 'seek', value: t });
      m.position = t; S.mediaAt = performance.now();
    }
    S.seeking = false;
  });

  // Start: type, pick with the arrow keys, Enter opens
  const ss = $('[data-ssearch]');
  ss.addEventListener('input', () => { startSel = 0; COMMANDS.forEach((c) => { c.confirm = false; }); drawStart(); });
  ss.addEventListener('keydown', startKeys);
  $('.start-grid').addEventListener('mousemove', (e) => { const b = e.target.closest('[data-si]'); if (b && +b.dataset.si !== startSel) { startSel = +b.dataset.si; markStartSel(false); } });

  // Sfondi
  $('[data-wsearch]').addEventListener('input', (e) => { S.wallFilter = e.target.value.toLowerCase(); S.wallIdx = 0; renderWalls(); });
  $('[data-wprev]').onclick = () => { S.wallIdx = Math.max(0, S.wallIdx - 1); renderWalls(); };
  $('[data-wnext]').onclick = () => { S.wallIdx = Math.min(filteredWalls().length - 1, S.wallIdx + 1); renderWalls(); };
  $('[data-wfolder]').onclick = async () => {
    api.hold('input', true);
    const f = await api.wallPickFolder();
    api.hold('input', false);
    if (f) { await saveCfg({ wallFolder: f }); loadWalls(); }
  };
  $('.carousel').addEventListener('wheel', (e) => {
    S.wallIdx = Math.max(0, Math.min(filteredWalls().length - 1, S.wallIdx + Math.sign(e.deltaY || e.deltaX)));
    renderWalls();
  }, { passive: true });

  // Vassoio
  const shelf = $('.shelf');
  shelf.addEventListener('dragover', (e) => { e.preventDefault(); shelf.classList.add('over'); });
  shelf.addEventListener('dragleave', () => shelf.classList.remove('over'));
  shelf.addEventListener('drop', (e) => {
    e.preventDefault(); shelf.classList.remove('over');
    const paths = [...e.dataTransfer.files].map((f) => api.filePath(f)).filter((p) => p && !S.cfg.shelf.includes(p));
    if (paths.length) saveCfg({ shelf: [...S.cfg.shelf, ...paths] }).then(renderShelf);
  });
}

function refreshTab() {
  if (S.mode !== 'panel') return;
  const t = S.tab;
  if (t === 'home' || t === 'monitor') pollStats();
  if (t === 'home' || t === 'controls') pollControls();
  if (t === 'controls') renderMixMini();
  if (t === 'home' || t === 'weather') loadWeather();
  if (t === 'calendar') renderCalendar();
  if (t === 'start') renderStart();
  if (t === 'notifs') { renderNotifs(); markNotifsSeen(); }
  if (t !== 'controls') tabEl.controls.classList.remove('wifi', 'audio');
  if (t === 'walls') loadWalls();
  if (t === 'shelf') renderShelf();
  if (t === 'power') renderPower();
  if (t === 'settings') renderSettings();
  if (t === 'clipboard') renderClips();
  renderMedia();
  renderDate();
}

// ================================================================ media
api.on('media', (d) => {
  const prev = S.media;
  S.media = d;
  S.mediaAt = performance.now();
  if (!d) { setArtColor(null); renderMedia(); renderNotch(); return; }
  if (!prev || prev.thumb !== d.thumb) setArtColor(d.thumb);
  if (d.key !== S.lyricsKey) loadLyrics(d);
  renderMedia();
  renderNotch();
});
function livePos() {
  const m = S.media;
  if (!m) return 0;
  const p = m.position + (m.playing ? (performance.now() - S.mediaAt) / 1000 : 0);
  return m.duration ? Math.min(p, m.duration) : p;
}
// clicking the cover art brings up the app that is playing: the window showing the track
// (e.g. the browser tab with the video), otherwise a window of the player, otherwise the player is opened
function openMediaSource() {
  const m = S.media;
  if (!m) return;
  const base = (s) => String(s || '').toLowerCase().split(/[\\/]/).pop().replace(/\.exe$/, '');
  const app = base(m.app), title = (m.title || '').toLowerCase();
  const w = (title && S.windows.find((x) => (x.title || '').toLowerCase().includes(title)))
    || S.windows.find((x) => { const e = base(x.exe); return e && app && (e === app || app.includes(e) || e.includes(app)); });
  if (w) api.helper('winact', { hwnd: w.hwnd, toggle: false });
  else if (m.app?.includes('!')) api.startLaunch(m.app);
  else return;
  closePanel();
}
document.addEventListener('click', (e) => { if (e.target.closest('[data-art], .pill-art')) { e.stopPropagation(); openMediaSource(); } }, true);
function renderMedia() {
  const m = S.media;
  $$('[data-title]').forEach((x) => { x.textContent = m?.title || 'Nothing playing'; });
  $$('[data-artist]').forEach((x) => { x.textContent = m ? m.artist || m.album || '' : 'Play music in any app'; });
  $$('[data-src]').forEach((x) => { x.textContent = m ? prettyApp(m.app) : ''; });
  $$('[data-art]').forEach((x) => {
    if (m?.thumb) { if (x.tagName !== 'IMG' || x.src !== m.thumb) x.replaceWith(el(`<img class="art" data-art src="${m.thumb}" alt="">`)); }
    else if (x.tagName === 'IMG') x.replaceWith(el(`<div class="art ph" data-art>${ico('music', 20)}</div>`));
  });
  $$('[data-pp]').forEach((x) => { x.innerHTML = ico(m?.playing ? 'pause' : 'play', x.closest('.m-ctrl') ? 16 : 15); });
  $$('[data-shuf]').forEach((x) => x.classList.toggle('act', !!m?.shuffle));
  $$('[data-rep]').forEach((x) => x.classList.toggle('act', !!m && m.repeat !== 'None'));
  tickMedia();
}
function tickMedia() {
  const m = S.media, pos = livePos(), dur = m?.duration || 0, pct = dur ? (pos / dur) * 100 : 0;
  $$('[data-prog]').forEach((x) => { x.style.width = pct + '%'; });
  $$('[data-pos]').forEach((x) => { x.textContent = fmtTime(pos); });
  $$('[data-dur]').forEach((x) => { x.textContent = '-' + fmtTime(dur - pos); });
  const seek = $('[data-seek]');
  if (seek && !S.seeking) { seek.value = Math.round(pct * 10); paintRange(seek); }
  tickLyrics(pos);
}
// dominant cover art color ("Album art" material)
function setArtColor(src) {
  if (!src) { document.documentElement.style.setProperty('--art', '60, 60, 70'); return; }
  const img = new Image();
  img.onload = () => {
    const c = document.createElement('canvas');
    c.width = c.height = 24;
    const x = c.getContext('2d');
    x.drawImage(img, 0, 0, 24, 24);
    const d = x.getImageData(0, 0, 24, 24).data;
    let r = 0, g = 0, b = 0, w = 0;
    for (let i = 0; i < d.length; i += 4) {
      const mx = Math.max(d[i], d[i + 1], d[i + 2]), mn = Math.min(d[i], d[i + 1], d[i + 2]);
      const wt = ((mx - mn) / 255) ** 2 * (mx / 255) + 0.02;
      r += d[i] * wt; g += d[i + 1] * wt; b += d[i + 2] * wt; w += wt;
    }
    document.documentElement.style.setProperty('--art', `${Math.round(r / w)}, ${Math.round(g / w)}, ${Math.round(b / w)}`);
  };
  img.src = src;
}
// synced lyrics (lrclib.net)
async function loadLyrics(m) {
  S.lyricsKey = m.key;
  S.lyrics = null;
  if (!m.title) return;
  const r = await api.lyrics({ title: m.title, artist: m.artist, album: m.album, duration: m.duration });
  if (S.lyricsKey !== m.key || !r) return;
  if (r.synced) {
    S.lyrics = r.synced.split('\n').map((l) => {
      const mm = l.match(/^\[(\d+):(\d+(?:\.\d+)?)\](.*)/);
      return mm ? { t: +mm[1] * 60 + +mm[2], text: mm[3].trim() } : null;
    }).filter((x) => x && x.text);
  } else if (r.plain) S.lyrics = r.plain.split('\n').filter(Boolean).map((text) => ({ t: -1, text }));
}
function tickLyrics(pos) {
  const l0 = $('[data-l0]');
  if (!l0) return;
  const L = S.lyrics;
  let lines;
  if (!L?.length) lines = [S.media ? 'No lyrics available' : '—', '', ''];
  else if (L[0].t < 0) lines = [L[0].text, L[1]?.text || '', L[2]?.text || ''];
  else {
    let i = L.findIndex((x) => x.t > pos + 0.25) - 1;
    if (i === -2) i = L.length - 1;
    lines = i < 0 ? ['♪', L[0].text, L[1]?.text || ''] : [L[i].text, L[i + 1]?.text || '', L[i + 2]?.text || ''];
  }
  if (l0.textContent !== lines[0]) l0.textContent = lines[0];
  $('[data-l1]').textContent = lines[1];
  $('[data-l2]').textContent = lines[2];
}

// ================================================================ system controls
async function pollControls() {
  const [radios, dark, vol, bright, ssid, res] = await Promise.all([
    api.helper('radios').catch(() => S.radios),
    api.helper('themeget').catch(() => S.dark),
    api.helper('volget').catch(() => null),
    api.helper('brightget').catch(() => null),
    api.wifiSsid().catch(() => ''),
    api.displayInfo().catch(() => ''),
  ]);
  S.radios = radios || S.radios;
  S.dark = dark;
  if (vol) { S.vol = vol.vol; S.mute = vol.mute; }
  S.bright = typeof bright === 'number' ? bright : null;
  S.ssid = ssid; S.res = res;
  renderToggles();
  renderBatteries();
}
// batteries: laptop (if any) and Bluetooth devices that report it (headphones, mice, keyboards)
let laptopBat = null;
navigator.getBattery?.().then((b) => {
  laptopBat = b;
  const upd = () => { renderBatteries(); paintQuick(); };
  b.addEventListener('levelchange', upd); b.addEventListener('chargingchange', upd);
  paintQuick();
});
const hasLaptopBattery = () => laptopBat && !(laptopBat.level === 1 && laptopBat.charging && laptopBat.chargingTime === 0);
function paintQuick() {
  const bat = hasLaptopBattery() ? `<span class="qbat${laptopBat.charging ? ' chg' : ''}">${ico('battery', 15)}${Math.round(laptopBat.level * 100)}%</span>` : '';
  $('#quickBtn').innerHTML = ico('wifi', 15) + ico(S.mute ? 'mute' : 'vol', 15) + bat;
}
async function renderBatteries() {
  const box = $('[data-batts]');
  if (!box) return;
  const bt = (await api.helper('btbattery').catch(() => [])) || [];
  const items = bt.map((d) => [/mouse|mx |g\d{3}/i.test(d.name) ? 'zap' : 'headphones', d.name, d.pct, false]);
  if (hasLaptopBattery()) items.unshift(['battery', 'This PC', Math.round(laptopBat.level * 100), laptopBat.charging]);
  box.innerHTML = items.map(([i, n, p, c]) => `<span class="batt${p <= 20 ? ' low' : ''}" title="${esc(n)}">${ico(i, 12)}<span class="ellip">${esc(n)}</span><b>${p}%${c ? ' ⚡' : ''}</b></span>`).join('');
}
function renderToggles() {
  const set = (sel, on, sub) => $$(sel).forEach((b) => {
    (b.classList.contains('tog') ? b : $('.tog', b))?.classList.toggle('on', !!on);
    const s = $('[data-sub]', b);
    if (s && sub !== undefined) s.textContent = sub;
  });
  set('[data-radio="wifi"]', S.radios.wifi, S.radios.wifi == null ? 'Not available' : S.radios.wifi ? (S.ssid || 'On') : 'Off');
  set('[data-radio="bt"]', S.radios.bt, S.radios.bt == null ? 'Not available' : S.radios.bt ? 'On' : 'Off');
  set('[data-dark]', S.dark, S.dark ? 'On' : 'Off');
  set('[data-eth]', S.stats?.ethernet, S.stats?.ethernet ? 'Connected' : 'Not connected');
  $$('[data-open="ms-settings:display"] [data-sub]').forEach((s) => { s.textContent = S.res; });
  $$('[data-mute]').forEach((b) => { b.classList.toggle('on', !S.mute); b.innerHTML = ico(S.mute ? 'mute' : 'vol', 14); });
  paintQuick();
  $$('[data-vol]').forEach((v) => { if (document.activeElement !== v) { v.value = S.vol; paintRange(v); } });
  $$('[data-brightwrap]').forEach((w) => { w.hidden = S.bright == null; });
  $$('[data-bright]').forEach((v) => { if (S.bright != null && document.activeElement !== v) { v.value = S.bright; paintRange(v); } });
}
async function toggleRadio(kind) {
  const cur = S.radios[kind];
  if (cur == null) return;
  S.radios[kind] = !cur; renderToggles();
  S.radios = await api.helper('radioset', { kind, on: !cur }).catch(() => ({ ...S.radios, [kind]: cur }));
  if (kind === 'wifi') setTimeout(pollControls, 3000);
  renderToggles();
}
async function setDark(on) {
  S.dark = on; renderToggles();
  await api.helper('themeset', { dark: on }).catch(() => {});
}

// ================================================================ statistics
async function pollStats() {
  const s = await api.stats().catch(() => null);
  if (!s) return;
  const now = performance.now();
  if (S.netPrev && s.rx != null) {
    const dt = (now - S.netPrev.t) / 1000;
    S.netRate = { rx: Math.max(0, (s.rx - S.netPrev.rx) / dt), tx: Math.max(0, (s.tx - S.netPrev.tx) / dt) };
  }
  S.netPrev = { t: now, rx: s.rx, tx: s.tx };
  S.stats = s;
  S.cpuHist = [...S.cpuHist, s.cpu].slice(-40);
  S.gpuHist = [...S.gpuHist, Math.max(0, s.gpu ?? 0)].slice(-40);
  S.netHist = [...S.netHist, S.netRate.rx].slice(-40);
  renderStats();
}
function spark(vals, max, color) {
  const w = 170, h = 30;
  const pts = vals.map((v, i) => `${(i / 39) * w},${h - 2 - (v / (max || 1)) * (h - 6)}`).join(' ');
  return `<svg class="spark" viewBox="0 0 ${w} ${h}" preserveAspectRatio="none"><polyline points="${pts}" fill="none" stroke="${color}" stroke-width="1.4"/><polyline points="0,${h} ${pts} ${((vals.length - 1) / 39) * w},${h}" fill="${color}" opacity=".12" stroke="none"/></svg>`;
}
function ring(pct, color) {
  const r = 15, c = 2 * Math.PI * r;
  return `<svg class="ring" width="40" height="40" viewBox="0 0 40 40"><circle cx="20" cy="20" r="${r}" fill="none" stroke="${color}" stroke-opacity=".18" stroke-width="4"/><circle cx="20" cy="20" r="${r}" fill="none" stroke="${color}" stroke-width="4" stroke-linecap="round" stroke-dasharray="${c}" stroke-dashoffset="${c * (1 - pct / 100)}" transform="rotate(-90 20 20)"/><text x="20" y="23" text-anchor="middle">${Math.round(pct)}%</text></svg>`;
}
const uptimeStr = (sec) => { const h = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60); return h ? `${h} h ${m} min` : `${m} min`; };
function renderStats() {
  const s = S.stats;
  if (!s) return;
  const ramPct = (s.memUsed / s.memTotal) * 100;
  $$('[data-cpu]').forEach((x) => { x.textContent = s.cpu + ' %'; });
  $$('[data-cpum]').forEach((x) => { x.style.width = s.cpu + '%'; });
  $$('[data-ram]').forEach((x) => { x.textContent = `${fmtGB(s.memUsed).replace(' GB', '')} / ${fmtGB(s.memTotal)}`; });
  $$('[data-ramm]').forEach((x) => { x.style.width = ramPct + '%'; });
  $$('[data-net]').forEach((x) => { x.textContent = `↓ ${fmtRate(S.netRate.rx)}   ↑ ${fmtRate(S.netRate.tx)}`; });
  const mon = (id, v, sub, extra) => {
    const c = $(`[data-mon="${id}"]`);
    if (!c) return;
    $('[data-v]', c).textContent = v;
    $('[data-s]', c).textContent = sub;
    c.querySelector('svg.spark, svg.ring')?.remove();
    if (extra) c.insertAdjacentHTML('beforeend', extra);
  };
  mon('cpu', s.cpu + ' %', 'Up for ' + uptimeStr(s.uptime), spark(S.cpuHist, 100, 'var(--s-cpu)'));
  $('[data-mon="gpu"]').hidden = !(s.gpu >= 0);
  if (s.gpu >= 0) mon('gpu', s.gpu + ' %', s.vramTotal ? `VRAM ${fmtGB(s.vramUsed)} of ${fmtGB(s.vramTotal)}` : `VRAM ${fmtGB(s.vramUsed)} used`, spark(S.gpuHist, 100, 'var(--s-gpu)'));
  mon('ram', fmtGB(s.memUsed), 'used of ' + fmtGB(s.memTotal), ring(ramPct, 'var(--s-ram)'));
  if (s.diskTotal) mon('disk', fmtGB(s.diskFree), `free on ${s.drive} (${fmtGB(s.diskTotal)})`, ring(100 - (s.diskFree / s.diskTotal) * 100, 'var(--s-disk)'));
  mon('net', '↓ ' + fmtRate(S.netRate.rx), '↑ ' + fmtRate(S.netRate.tx) + ' up', spark(S.netHist, Math.max(...S.netHist, 1024), 'var(--s-net)'));
}

// ================================================================ date, calendar, timer, reminders
function renderDate() {
  const d = new Date(), time = `${pad(d.getHours())}:${pad(d.getMinutes())}`;
  $('#hTime').textContent = time;
  $('#hDate').textContent = `${DAYS[d.getDay()]}, ${MONTHS[d.getMonth()]} ${d.getDate()}`;
  $('#dockClock b').textContent = time;
  $('#dockClock span').textContent = `${D3[d.getDay()]}, ${MONTHS[d.getMonth()].slice(0, 3)} ${d.getDate()}`;
  const wd = $('[data-wd]');
  if (wd) {
    wd.innerHTML = `${D3[d.getDay()]} <span>${cap(MONTHS[d.getMonth()].slice(0, 3))}</span>`;
    $('[data-dn]').textContent = d.getDate();
    // next item: reminder or calendar event, whichever comes first
    const now = Date.now(), rem = pendingReminders()[0], ev = (S.events || []).find((e) => +e.end > now);
    const next = [rem && { at: rem.at, text: rem.text }, ev && { at: +ev.start, text: (ev.allDay ? '' : timeOf(+ev.start) + ' ') + ev.title }].filter(Boolean).sort((a, b) => a.at - b.at)[0];
    $('[data-next]').textContent = next ? next.text : 'Nothing planned';
  }
}
function weekStart(off) {
  const d = new Date(); d.setHours(0, 0, 0, 0);
  d.setDate(d.getDate() - ((d.getDay() + 6) % 7) + off * 7);
  return d;
}
const pendingReminders = () => [...S.cfg.reminders].filter((r) => !r.done).sort((a, b) => a.at - b.at);
function isoWeek(d) {
  const t = new Date(Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()));
  t.setUTCDate(t.getUTCDate() + 4 - (t.getUTCDay() || 7));
  return Math.ceil(((t - new Date(Date.UTC(t.getUTCFullYear(), 0, 1))) / 86400000 + 1) / 7);
}
function dayLabel(d) {
  const today = new Date(), tm = new Date(today.getTime() + 86400000);
  if (sameDay(d, today)) return 'Today';
  if (sameDay(d, tm)) return 'Tomorrow';
  return `${D3[d.getDay()]}, ${MONTHS[d.getMonth()].slice(0, 3)} ${d.getDate()}`;
}
function renderCalendar() {
  $$('#calSeg button').forEach((b) => b.classList.toggle('on', b.dataset.sub === S.calSub));
  const t = tabEl.calendar;
  if (S.calSub === 'cal') {
    const sd = S.selDay, ws = weekStart(S.weekOffset);
    const days = [...Array(7)].map((_, i) => { const d = new Date(ws); d.setDate(ws.getDate() + i); return d; });
    const mid = days[3];
    const has = (d) => S.cfg.reminders.some((r) => !r.done && sameDay(new Date(r.at), d)) || eventsOn(d).length > 0;
    const dayItems = [
      ...eventsOn(sd).map((e) => ({ t: +e.start, time: e.allDay ? 'All day' : timeOf(+e.start), text: e.title, cls: 'ev' })),
      ...S.cfg.reminders.filter((r) => !r.done && sameDay(new Date(r.at), sd)).map((r) => ({ t: r.at, time: r.allDay ? 'All day' : timeOf(r.at), text: r.text, cls: 'rm' })),
    ].sort((a, b) => a.t - b.t);
    t.innerHTML = `
      <div class="card date-card"><div class="wd">${D3[sd.getDay()]} <span>${cap(MONTHS[sd.getMonth()].slice(0, 3))}</span></div><div class="dn">${sd.getDate()}</div><div class="sub">Week ${isoWeek(sd)}</div></div>
      <div class="card week">
        <div class="mtitle">${cap(MONTHS[mid.getMonth()])} <span>${mid.getFullYear()}</span></div>
        <div class="days">
          <span></span>${['M', 'T', 'W', 'T', 'F', 'S', 'S'].map((x) => `<span class="wl">${x}</span>`).join('')}<span></span>
          <button class="ibtn" data-wk="-1" style="width:18px;height:18px">${ico('left', 12)}</button>
          ${days.map((d, i) => `<button class="d ${sameDay(d, new Date()) ? 'today' : ''} ${sameDay(d, sd) ? 'sel' : ''} ${has(d) ? 'has' : ''}" data-day="${i}"><span>${d.getDate()}</span></button>`).join('')}
          <button class="ibtn" data-wk="1" style="width:18px;height:18px">${ico('right', 12)}</button>
        </div>
      </div>
      <div class="card evs"><span class="lbl">${dayLabel(sd)}</span>${dayItems.length ? `<div class="evlist">${dayItems.map((x) => `<div class="evi ${x.cls}"><span class="sub">${x.time}</span><span class="ellip">${esc(x.text)}</span></div>`).join('')}</div>` : `<div class="empty">Nothing planned</div>`}</div>
      <div class="card timer">
        <div class="tring"><svg width="62" height="62"><circle cx="31" cy="31" r="27" fill="none" stroke="rgba(255,255,255,.1)" stroke-width="4"/><circle data-tarc cx="31" cy="31" r="27" fill="none" stroke="var(--orange)" stroke-width="4" stroke-linecap="round" stroke-dasharray="169.6"/></svg><div class="tv" data-tv></div></div>
        <div class="col" style="gap:7px">
          <div class="row"><div class="seg small"><button data-tm="timer">Timer</button><button data-tm="stopwatch">Stopwatch</button></div><button class="ibtn dim" data-treset title="Reset">${ico('reset', 13)}</button></div>
          <div class="row" style="gap:4px">${S.timer.mode === 'timer' ? [5, 10, 25, 60].map((m) => `<button class="chip ${S.timer.total === m * 60 ? 'on' : ''}" data-tp="${m}">${m < 60 ? m + 'm' : '1h'}</button>`).join('') : '<span class="sub">Elapsed time</span>'}<button class="go" data-tgo>${ico(S.timer.running ? 'pause' : 'play', 13)}</button></div>
        </div>
      </div>`;
    $$('[data-wk]', t).forEach((b) => { b.onclick = () => { S.weekOffset += +b.dataset.wk; renderCalendar(); }; });
    $$('[data-day]', t).forEach((b) => { b.onclick = () => { S.selDay = days[+b.dataset.day]; renderCalendar(); }; });
    $$('[data-tm]', t).forEach((b) => { b.classList.toggle('on', b.dataset.tm === S.timer.mode); b.onclick = () => { if (!S.timer.running) { S.timer.mode = b.dataset.tm; renderCalendar(); } }; });
    $$('[data-tp]', t).forEach((b) => { b.onclick = () => { if (!S.timer.running) { S.timer.total = S.timer.left = +b.dataset.tp * 60; renderCalendar(); } }; });
    $('[data-tgo]', t).onclick = toggleTimer;
    $('[data-treset]', t).onclick = () => { Object.assign(S.timer, { running: false, left: S.timer.total, swAcc: 0 }); renderCalendar(); };
    tickTimer();
  } else {
    const dr = S.remDraft, list = pendingReminders();
    t.innerHTML = `
      <div class="card rem-form">
        <input class="txt" placeholder="E.g. Call Marco tomorrow" data-rtext>
        <div class="row" style="gap:6px">
          <div class="stepper"><button data-rd="-1">${ico('left', 11)}</button><span>${dayLabel(dr.day)}</span><button data-rd="1">${ico('right', 11)}</button></div>
          <button class="chip ${dr.allDay ? 'blue' : ''}" data-rall>All day</button>
          ${dr.allDay ? '' : `<div class="stepper"><button data-rt="-15">${ico('left', 11)}</button><span>${pad(Math.floor(dr.mins / 60))}:${pad(dr.mins % 60)}</span><button data-rt="15">${ico('right', 11)}</button></div>`}
          <span class="grow"></span><button class="chip blue" data-radd>Add</button>
        </div>
      </div>
      <div class="card rem-list">${list.length ? `<span class="lbl">Pending</span>${list.map((r) => `<div class="rem-item ${r.at < Date.now() ? 'late' : ''}"><button class="ck" data-rdone="${r.id}"></button><div class="col grow" style="gap:0;min-width:0"><span class="ellip">${esc(r.text)}</span><span class="sub">${dayLabel(new Date(r.at))}${r.allDay ? '' : ' · ' + timeOf(r.at)}</span></div></div>`).join('')}` : `<div class="empty">${ico('check', 13)} Nothing pending</div>`}</div>`;
    const txt = $('[data-rtext]', t);
    txt.addEventListener('keydown', (e) => { if (e.key === 'Enter') addReminder(); });
    $$('[data-rd]', t).forEach((b) => { b.onclick = () => { dr.day = new Date(dr.day.getTime() + b.dataset.rd * 86400000); keepText(renderCalendar); }; });
    $$('[data-rt]', t).forEach((b) => { b.onclick = () => { dr.mins = (dr.mins + +b.dataset.rt + 1440) % 1440; keepText(renderCalendar); }; });
    $('[data-rall]', t).onclick = () => { dr.allDay = !dr.allDay; keepText(renderCalendar); };
    $('[data-radd]', t).onclick = addReminder;
    $$('[data-rdone]', t).forEach((b) => { b.onclick = () => saveCfg({ reminders: S.cfg.reminders.filter((r) => r.id !== +b.dataset.rdone) }).then(renderCalendar); });
  }
}
function keepText(fn) { const v = $('[data-rtext]')?.value || ''; fn(); const t = $('[data-rtext]'); if (t) t.value = v; }
function addReminder() {
  const text = $('[data-rtext]')?.value.trim();
  if (!text) return;
  const dr = S.remDraft, d = new Date(dr.day);
  d.setHours(dr.allDay ? 9 : Math.floor(dr.mins / 60), dr.allDay ? 0 : dr.mins % 60, 0, 0);
  saveCfg({ reminders: [...S.cfg.reminders, { id: Date.now(), text, at: d.getTime(), allDay: dr.allDay, notified: false }] }).then(() => { renderCalendar(); renderDate(); });
}
function checkReminders() {
  let changed = false;
  const list = S.cfg.reminders.map((r) => {
    if (!r.done && !r.notified && r.at <= Date.now()) { api.notify('Reminder', r.text); changed = true; return { ...r, notified: true }; }
    return r;
  });
  if (changed) saveCfg({ reminders: list });
}
function toggleTimer() {
  const T = S.timer;
  if (T.mode === 'timer') {
    if (T.running) { T.left = Math.max(0, (T.endAt - Date.now()) / 1000); T.running = false; }
    else { if (T.left <= 0) T.left = T.total; T.endAt = Date.now() + T.left * 1000; T.running = true; }
  } else if (T.running) { T.swAcc += Date.now() - T.swStart; T.running = false; }
  else { T.swStart = Date.now(); T.running = true; }
  renderCalendar();
}
function tickTimer() {
  const T = S.timer;
  if (T.mode === 'timer' && T.running) {
    T.left = Math.max(0, (T.endAt - Date.now()) / 1000);
    if (T.left <= 0) { T.running = false; api.notify('Timer', 'Time is up!'); if (S.tab === 'calendar' && S.calSub === 'cal' && S.mode === 'panel') renderCalendar(); }
  }
  const tv = $('[data-tv]');
  if (!tv) return;
  const arc = $('[data-tarc]');
  if (T.mode === 'timer') {
    const l = Math.ceil(T.left);
    tv.innerHTML = `${l >= 3600 ? Math.floor(l / 3600) + ':' + pad(Math.floor((l % 3600) / 60)) : pad(Math.floor(l / 60))}:${pad(l % 60)}<small>${T.running ? 'running' : 'timer'}</small>`;
    arc.style.strokeDashoffset = 169.6 * (1 - T.left / T.total);
  } else {
    const ms = T.swAcc + (T.running ? Date.now() - T.swStart : 0), s = Math.floor(ms / 1000);
    tv.innerHTML = `${pad(Math.floor(s / 60))}:${pad(s % 60)}<small>${Math.floor((ms % 1000) / 100)} tenths</small>`;
    arc.style.strokeDashoffset = 169.6 * (1 - (s % 60) / 60);
  }
}

// ================================================================ weather (Open-Meteo)
const WMO = (c, day = true) => {
  if (c === 0) return [day ? 'sun' : 'moon', 'Clear'];
  if (c <= 2) return [day ? 'cloudsun' : 'cloud', c === 1 ? 'Mostly clear' : 'Partly cloudy'];
  if (c === 3) return ['cloud', 'Overcast'];
  if (c <= 48) return ['fog', 'Fog'];
  if (c <= 57) return ['rain', 'Drizzle'];
  if (c <= 67) return ['rain', 'Rain'];
  if (c <= 77) return ['snow', 'Snow'];
  if (c <= 82) return ['rain', 'Showers'];
  if (c <= 86) return ['snow', 'Snow showers'];
  return ['storm', 'Thunderstorm'];
};
const wIco = (c, day, s = 16) => { const [n] = WMO(c, day); return ico(n, s, n === 'sun' || n === 'cloudsun' ? 'style="color:#ffd60a"' : ''); };
async function loadWeather(force) {
  if (!force && S.weather && Date.now() - S.weatherAt < 15 * 60000) { renderWeather(); return; }
  try {
    const r = await api.weather(S.cfg.city);
    S.weather = r.data; S.place = r.place; S.weatherAt = Date.now(); S.weatherErr = '';
  } catch (e) { S.weatherErr = e.message; }
  renderWeather();
}
function renderWeather() {
  const W = S.weather, home = $('[data-wnow]');
  if (!W) {
    if (home) home.innerHTML = `<span class="sub">${S.weatherErr ? 'Weather unavailable' : 'Weather…'}</span>`;
    tabEl.weather.innerHTML = `<div class="card w-now"><span class="sub">${S.weatherErr ? 'Weather unavailable: ' + esc(S.weatherErr) : 'Loading weather…'}</span></div>`;
    return;
  }
  const c = W.current, dl = W.daily, [, cond] = WMO(c.weather_code, c.is_day);
  if (home) {
    home.innerHTML = `${wIco(c.weather_code, c.is_day, 18)}<span class="big">${Math.round(c.temperature_2m)}°</span>`;
    $('[data-wcond]').textContent = cond;
    $('[data-wmm]').textContent = `High ${Math.round(dl.temperature_2m_max[0])}° · Low ${Math.round(dl.temperature_2m_min[0])}°`;
  }
  const now = new Date();
  const hi = W.hourly.time.findIndex((t) => new Date(t) > now) - 1;
  const hours = [...Array(6)].map((_, k) => hi + k).filter((i) => i >= 0 && i < W.hourly.time.length);
  const hm = (t) => t.slice(11, 16);
  tabEl.weather.innerHTML = `
    <div class="card w-now"><div class="col grow"><p><b>${Math.round(c.temperature_2m)}°</b> now in <b>${esc(S.place)}</b>,<br>feels like <b>${Math.round(c.apparent_temperature)}°</b>. <b>${cond}</b></p></div>${wIco(c.weather_code, c.is_day, 22)}</div>
    <div class="card w-hours">${hours.map((i, k) => `<div class="w-h ${k === 0 ? 'now' : ''}"><span class="t">${k === 0 ? 'Now' : new Date(W.hourly.time[i]).getHours()}</span>${wIco(W.hourly.weather_code[i], W.hourly.is_day[i], 14)}<b>${Math.round(W.hourly.temperature_2m[i])}°</b></div>`).join('')}</div>
    <div class="card w-days">${[1, 2, 3, 4].map((i) => `<div class="w-h"><span class="t">${i === 1 ? 'Tomorrow' : D3[new Date(dl.time[i]).getDay()]}</span>${wIco(dl.weather_code[i], true, 14)}<b>${Math.round(dl.temperature_2m_max[i])}°</b><span class="lo">${Math.round(dl.temperature_2m_min[i])}°</span></div>`).join('')}</div>
    <div class="card w-det"><span>High / low</span><span>${Math.round(dl.temperature_2m_max[0])}° / ${Math.round(dl.temperature_2m_min[0])}°</span><span>Humidity</span><span>${c.relative_humidity_2m} %</span><span>Wind</span><span>${Math.round(c.wind_speed_10m)} km/h</span><span>Sun</span><span>${hm(dl.sunrise[0])} – ${hm(dl.sunset[0])}</span></div>`;
}

// ================================================================ wallpapers
const filteredWalls = () => S.walls.filter((w) => w.name.toLowerCase().includes(S.wallFilter));
async function loadWalls() {
  const [list, cur] = await Promise.all([api.wallList(S.cfg.wallFolder), api.helper('wallget').catch(() => '')]);
  S.walls = list;
  S.wallCur = cur || '';
  const ci = filteredWalls().findIndex((w) => w.path.toLowerCase() === S.wallCur.toLowerCase());
  if (ci >= 0) S.wallIdx = ci;
  S.wallIdx = Math.min(S.wallIdx, Math.max(0, filteredWalls().length - 1));
  renderWalls(true);
}
function renderWalls(rebuild) {
  const list = filteredWalls(), track = $('.track');
  if (rebuild || track.childElementCount !== list.length || track.dataset.f !== S.wallFilter) {
    track.dataset.f = S.wallFilter;
    track.innerHTML = list.length ? '' : `<div class="empty" style="width:300px;transform:translateX(-50%)">${S.walls.length ? 'No results' : 'No images: choose a folder'}</div>`;
    list.forEach((w, i) => {
      const d = el(`<div class="wall" title="${esc(w.name)}"><span class="ok">${ico('check', 10, 'stroke-width="3"')}</span></div>`);
      d.onclick = () => {
        if (i !== S.wallIdx) { S.wallIdx = i; renderWalls(); return; }
        api.helper('wallset', { path: w.path }).then(() => { S.wallCur = w.path; renderWalls(); api.glassRefresh(); });
      };
      track.appendChild(d);
    });
  }
  const items = [...track.children].filter((x) => x.classList.contains('wall'));
  items.forEach((d, i) => {
    const w = list[i];
    d.classList.toggle('sel', i === S.wallIdx);
    d.classList.toggle('cur', w.path.toLowerCase() === S.wallCur.toLowerCase());
    if (Math.abs(i - S.wallIdx) <= 4 && !d.style.backgroundImage) {
      const cached = S.thumbs.get(w.path);
      if (cached) d.style.backgroundImage = `url("${cached}")`;
      else api.wallThumb(w.path).then((u) => { if (u) { S.thumbs.set(w.path, u); d.style.backgroundImage = `url("${u}")`; } });
    }
  });
  if (items.length) track.style.transform = `translateX(${-(S.wallIdx * 178 + 85)}px)`;
  $('[data-wname]').textContent = list.length ? `${list[S.wallIdx].name}  ${S.wallIdx + 1}/${list.length}` : (S.cfg.wallFolder || '').split('\\').pop();
}

// ================================================================ shelf
async function renderShelf() {
  const box = $('.shelf .items'), files = S.cfg.shelf;
  if (!files.length) { box.innerHTML = '<div class="empty" style="width:100%">Drop files or folders here · Space previews</div>'; return; }
  const icons = await Promise.all(files.map((p) => api.fileIcon(p)));
  box.innerHTML = '';
  files.forEach((p, i) => {
    const it = el(`<div class="sitem" draggable="true" data-path="${esc(p)}" title="${esc(p)} · Space: preview">${icons[i] ? `<img src="${icons[i]}" alt="">` : ico('folder', 16)}<span class="ellip">${esc(p.split('\\').pop())}</span><button class="x">${ico('x', 11)}</button></div>`);
    it.ondragstart = (e) => { e.preventDefault(); api.shelfDrag(p); };
    it.onclick = (e) => {
      if (e.target.closest('.x')) saveCfg({ shelf: S.cfg.shelf.filter((x) => x !== p) }).then(renderShelf);
      else api.open(p);
    };
    box.appendChild(it);
  });
}

// ================================================================ power
let confirmT = 0;
function renderPower() {
  const box = $('.pw');
  const acts = [['shutdown', 'power', 'Shut down', true], ['restart', 'restart', 'Restart', true], ['lock', 'lock', 'Lock'], ['sleep', 'moon', 'Sleep'], ['logout', 'logout', 'Sign out', true]];
  const up = S.stats ? uptimeStr(S.stats.uptime) : '…';
  box.innerHTML = acts.map(([a, i, l]) => `<button class="pwb" data-pw="${a}"><span class="c">${ico(i, 15)}</span><span>${l}</span></button>`).join('') +
    `<div class="pw-info">${ico('activity', 12)} Up for ${up}</div>
     <div class="pw-info">${S.shutdownAt > Date.now()
    ? `Shutting down at ${timeOf(S.shutdownAt)} <button class="chip" data-pwc>Cancel</button>`
    : `Shut down in ${[30, 60, 120].map((m) => `<button class="chip" data-pws="${m}">${m < 60 ? m + ' min' : m / 60 + ' h'}</button>`).join('')}`}</div>`;
  $$('[data-pw]', box).forEach((b) => {
    const needConfirm = acts.find((x) => x[0] === b.dataset.pw)[3];
    b.onclick = () => {
      if (needConfirm && !b.classList.contains('confirm')) {
        $$('.pwb.confirm').forEach((x) => { x.classList.remove('confirm'); x.lastChild.textContent = x.dataset.l; });
        b.dataset.l = b.lastChild.textContent;
        b.classList.add('confirm'); b.lastChild.textContent = 'Confirm';
        clearTimeout(confirmT); confirmT = setTimeout(renderPower, 3000);
        return;
      }
      closePanel();
      api.power(b.dataset.pw);
    };
  });
  $$('[data-pws]', box).forEach((b) => { b.onclick = () => { api.power('schedule', +b.dataset.pws); S.shutdownAt = Date.now() + b.dataset.pws * 60000; renderPower(); }; });
  $('[data-pwc]', box)?.addEventListener('click', () => { api.power('cancel'); S.shutdownAt = 0; renderPower(); });
  if (!S.stats) pollStats().then(() => S.tab === 'power' && renderPower());
}

// ================================================================ settings
function renderSettings() {
  const c = S.cfg;
  const seg = (key, opts) => `<div class="seg" data-key="${key}">${opts.map(([v, l]) => `<button data-v="${v}" class="${String(c[key]) === String(v) ? 'on' : ''}">${l}</button>`).join('')}</div>`;
  const sw = (key, l) => `<div class="row"><button class="sw ${c[key] ? 'on' : ''}" data-sw="${key}"></button><span>${l}</span></div>`;
  $('.set').innerHTML = `
    <div class="grp"><span class="lbl">Layout</span>${seg('layout', [['floating', 'Floating'], ['notch', 'Notch']])}</div>
    <div class="grp"><span class="lbl">Theme</span>${seg('theme', [['nimbus', 'Nimbus'], ['glass', 'Dark glass'], ['glasslight', 'Light glass']])}</div>
    <div class="grp"><span class="lbl">Material</span>${seg('material', [['solid', 'Solid'], ['smoked', 'Smoked glass'], ['album', 'Album art']])}</div>
    <div class="grp"><span class="lbl">Corners</span>${seg('corners', [['rounded', 'Rounded'], ['square', 'Square']])}</div>
    <div class="grp"><span class="lbl">Visibility</span>${seg('visibility', [['smart', 'Hide behind apps'], ['always', 'Always'], ['hover', 'On hover']])}</div>
    <div class="grp"><span class="lbl">Scale</span>${seg('scale', [[0.9, '90%'], [1, '100%'], [1.15, '115%'], [1.3, '130%']])}</div>
    <div class="grp"><span class="lbl">Accent color</span>${seg('accent', [['blue', 'Blue'], ['wallpaper', 'From wallpaper']])}</div>
    <div class="grp"><span class="lbl">App icons</span>${seg('iconTheme', [['original', 'Original'], ['themed', 'Themed'], ['glyph', 'Glyph'], ['outline', 'Outline']])}</div>
    <div class="grp"><span class="lbl">Weather city (empty = automatic)</span><input class="txt" data-city value="${esc(c.city)}" placeholder="E.g. Milan"></div>
    <div class="sws">${sw('island', 'Dynamic Island (volume, timer, events, devices)')}${sw('osd', 'Replace the Windows volume pop-up')}${sw('snapEdge', 'Snap the dock to the screen edge')}${sw('reserveSpace', 'Keep maximized windows above the dock')}${sw('hideTaskbar', 'Replace the Windows taskbar')}${sw('multiMonitor', 'A dock on every screen')}${sw('winKeys', 'Win+S, Win+A, Win+N, Win+V open Nimbus')}${sw('autostart', 'Start with Windows')}${sw('nimbusBanners', 'Notifications in Nimbus popups')}</div>
    <div class="grp wide"><span class="lbl">Google / Outlook calendars (secret iCal address, one per line)</span><textarea class="txt" data-ics rows="2" spellcheck="false" placeholder="https://calendar.google.com/calendar/ical/…/basic.ics">${esc((c.icsUrls || []).join('\n'))}</textarea></div>
    <div class="grp"><span class="lbl">Dock apps</span><div class="row"><button class="chip" data-addapp>+ Add app</button><button class="chip" data-addstack>+ Add folder</button><span class="sub">or drag them onto the dock</span></div></div>
    <div class="grp"><span class="lbl">Windows integration</span><div class="row"><span class="sub" data-hstat>…</span><button class="chip" data-hlog>Open log</button><button class="chip" data-restart>Restart</button><button class="chip" data-quit>Quit</button></div></div>
    <div class="grp"><span class="lbl">Updates</span><div class="row"><span class="sub" data-ustat>…</span><button class="chip" data-uact hidden></button></div></div>
    <div class="grp"><span class="lbl">Settings backup</span><div class="row"><button class="chip" data-cexp>Export</button><button class="chip" data-cimp>Import</button><span class="sub" data-cmsg></span></div></div>`;
  api.helperRunning().then((on) => { const x = $('[data-hstat]'); if (x) x.textContent = on ? 'Active' : 'Not active'; });
  api.updateGet().then(renderUpdate);
  $('[data-hlog]').onclick = async () => api.open(await api.logPath());
  $$('.set [data-key]').forEach((s) => s.addEventListener('click', (e) => {
    const b = e.target.closest('button');
    if (!b) return;
    const key = s.dataset.key;
    saveCfg({ [key]: key === 'scale' ? +b.dataset.v : b.dataset.v }).then(renderSettings);
  }));
  $$('.set [data-sw]').forEach((b) => { b.onclick = () => saveCfg({ [b.dataset.sw]: !c[b.dataset.sw] }).then(renderSettings); });
  const city = $('[data-city]');
  city.addEventListener('change', () => saveCfg({ city: city.value.trim() }).then(() => loadWeather(true)));
  $('[data-addapp]').onclick = async () => { api.hold('input', true); addApps(await api.pickApps()); api.hold('input', false); };
  $('[data-quit]').onclick = () => api.quit();
  $('[data-addstack]').onclick = () => addStackFolder();
  $('[data-restart]').onclick = () => api.restart();
  const ics = $('[data-ics]');
  ics.addEventListener('change', () => saveCfg({ icsUrls: ics.value.split(/\s+/).filter((u) => /^(https?|webcal):\/\//i.test(u)) }).then(loadEvents));
  $('[data-cexp]').onclick = async () => { api.hold('input', true); const ok = await api.cfgExport(); api.hold('input', false); $('[data-cmsg]').textContent = ok ? 'Saved' : ''; };
  $('[data-cimp]').onclick = async () => { api.hold('input', true); const ok = await api.cfgImport(); api.hold('input', false); if (!ok) $('[data-cmsg]').textContent = 'Invalid file'; };
}

// ================================================================ updates
api.on('update', renderUpdate);
function renderUpdate(u) {
  const st = $('[data-ustat]'), b = $('[data-uact]');
  if (!st || !u) return;
  const txt = {
    idle: `Version ${u.version}`, checking: 'Checking…', latest: `Version ${u.version} · up to date`,
    download: `Downloading ${u.next}… ${u.pct || 0}%`, ready: `${u.next} is ready`, error: `Version ${u.version} · check failed`,
  };
  st.textContent = txt[u.state] || `Version ${u.version}`;
  st.title = u.msg || '';
  b.hidden = u.state === 'checking' || u.state === 'download';
  b.textContent = u.state === 'ready' ? 'Restart and update' : 'Check';
  b.onclick = () => (u.state === 'ready' ? api.updateInstall() : api.updateCheck());
}

// ================================================================ built-in Start
// Same logic as the Windows Start menu: installed apps (Store apps included), without uninstallers,
// guides and links to documents or websites; most used first. Search scores every
// result (exact name, start of the name, start of a word, initials, letters in order) and takes into
// account how much you use each app. The main Windows Settings pages are searchable too.
const JUNK_NAME = /(uninstall|disinstall|rimuovi|remove\b|readme|leggimi|user guide|guida|\bhelp\b|manual|documentation|documentazione|license|licenza|website|sito web|release notes|changelog|novità)/i;
const DOC_TARGET = /\.(txt|pdf|html?|chm|url|rtf|md|docx?|ini|log|xml|json|website)$/i;
const isRealApp = (a) => !JUNK_NAME.test(a.name) && !DOC_TARGET.test(a.id) && !/^https?:/i.test(a.id) && !/\\unins[^\\]*\.exe$/i.test(a.id);
const WIN_SETTINGS = [
  // keywords in English and Italian (Windows on this PC may be in either language)
  ['Bluetooth & devices', 'ms-settings:bluetooth', 'bluetooth headphones mouse devices cuffie dispositivi'],
  ['Wi-Fi', 'ms-settings:network-wifi', 'wifi network internet wireless rete'],
  ['Network & internet', 'ms-settings:network', 'network ethernet internet vpn proxy rete'],
  ['Display', 'ms-settings:display', 'display screen monitor resolution scale hdr brightness schermo risoluzione luminosita'],
  ['Sound', 'ms-settings:sound', 'sound audio volume microphone speakers suono microfono casse'],
  ['Notifications', 'ms-settings:notifications', 'notifications do not disturb focus notifiche'],
  ['Personalization', 'ms-settings:personalization', 'wallpaper background theme colors personalization sfondo tema colori'],
  ['Installed apps', 'ms-settings:appsfeatures', 'installed apps uninstall programs app installate disinstalla programmi'],
  ['Startup apps', 'ms-settings:startupapps', 'startup autostart avvio automatico'],
  ['Windows Update', 'ms-settings:windowsupdate', 'updates update aggiornamenti'],
  ['Printers & scanners', 'ms-settings:printers', 'printer scanner stampante'],
  ['Mouse', 'ms-settings:mousetouchpad', 'mouse pointer touchpad puntatore'],
  ['Keyboard & language', 'ms-settings:regionlanguage', 'keyboard language layout tastiera lingua'],
  ['Date & time', 'ms-settings:dateandtime', 'date time time zone data ora fuso orario'],
  ['Power & battery', 'ms-settings:powersleep', 'power battery sleep energy batteria energia sospensione alimentazione'],
  ['Storage', 'ms-settings:storagesense', 'storage disk space archiviazione disco spazio'],
  ['Accounts', 'ms-settings:yourinfo', 'account user password sign in utente accesso'],
  ['Privacy & security', 'ms-settings:privacy', 'privacy security permissions camera sicurezza permessi fotocamera'],
  ['Gaming', 'ms-settings:gaming-gamebar', 'gaming games game bar giochi'],
  ['Control Panel', 'control', 'control panel pannello di controllo'],
  ['Task Manager', 'taskmgr', 'task manager processes gestione attivita processi'],
].map(([name, target, words]) => ({ name, target, words, kind: 'setting' }));

let startApps = null, startShown = [], startSel = 0;
const startIconCache = new Map();
const norm = (x) => x.normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase();
const startIconObs = new IntersectionObserver((entries) => {
  for (const en of entries) {
    if (!en.isIntersecting) continue;
    startIconObs.unobserve(en.target);
    loadStartIcon(en.target);
  }
});
async function loadStartIcon(b) {
  const id = b.dataset.id;
  if (!startIconCache.has(id)) startIconCache.set(id, await api.startIcon(id));
  let u = startIconCache.get(id);
  // the chosen icon style (Themed, Glyph, Outline) applies to Start's apps too
  if (u && iconStyled()) { await themeIcons([u]); u = shownIcon(u); }
  const si = $('.si', b);
  if (u && si) si.innerHTML = `<img src="${u}" alt="">`;
}
const usage = (id) => (S.cfg.startUsage || {})[id] || { n: 0, t: 0 };
// score of a name against the query (-1 = no match)
function matchScore(name, q, fuzzy = true) {
  const n = norm(name), words = n.split(/[\s\-_.()]+/).filter(Boolean);
  if (n === q) return 1000;
  if (n.startsWith(q)) return 900 - n.length;
  if (words.some((w) => w.startsWith(q))) return 700 - n.length;
  const initials = words.map((w) => w[0]).join('');
  if (initials.startsWith(q)) return 600; // initials: "vsc" → Visual Studio Code
  if (q.length >= 2 && inOrder(initials, q) >= 0) return 520; // initials in order: "ae" → Adobe After Effects
  if (!fuzzy) return -1; // settings: only start of the name or of a word
  const at = n.indexOf(q);
  if (at >= 0 && q.length >= 3) return 400 - at;
  if (q.length < 4) return -1;
  const gaps = inOrder(n, q); // letters in order: "phtsp" → Photoshop
  return gaps >= 0 && gaps <= q.length * 3 ? 150 - gaps : -1;
}
// do the letters of q appear in order inside s? returns how many letters it skips (-1 = no)
function inOrder(s, q) {
  let i = 0, gaps = 0, last = -1;
  for (let j = 0; j < s.length && i < q.length; j++) if (s[j] === q[i]) { if (last >= 0) gaps += j - last - 1; last = j; i++; }
  return i === q.length ? gaps : -1;
}
async function renderStart() {
  const input = $('[data-ssearch]');
  input.value = '';
  startSel = 0;
  setTimeout(() => input.focus(), 40);
  if (!startApps) {
    const [apps, info] = await Promise.all([api.startApps(), api.startInfo()]);
    const seen = new Set();
    startApps = (apps || []).filter(isRealApp).filter((a) => { const k = norm(a.name); if (seen.has(k)) return false; seen.add(k); return true; })
      .map((a) => ({ ...a, kind: 'app' })).sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base' }));
    $('[data-suser]').textContent = info.user;
    $('[data-sfolders]').innerHTML = info.folders.map((f) => `<button class="chip" data-open="${esc(f.path)}">${f.name}</button>`).join('');
  }
  drawStart();
}
const TAGS = { setting: 'Settings', command: 'Command', file: 'File', folder: 'Folder', calc: 'Enter to copy' };
function startTile(it, i) {
  const icon = it.kind === 'app' || it.kind === 'file' || it.kind === 'folder' ? esc(it.name[0])
    : ico({ setting: 'settings', command: 'zap', calc: 'calc' }[it.kind] || 'search', 22);
  const data = it.kind === 'app' ? `data-id="${esc(it.id)}"` : it.kind === 'file' || it.kind === 'folder' ? `data-path="${esc(it.path)}"` : '';
  const tag = it.kind === 'calc' && it.copied ? 'Copied' : it.confirm ? 'Press Enter again to confirm' : TAGS[it.kind];
  return `<button class="sapp${it.kind === 'calc' ? ' calc' : ''}" data-si="${i}" ${data} title="${esc(it.path || it.name)}"><span class="si">${icon}</span><span class="sn">${esc(it.name)}</span>${tag ? `<span class="stag">${tag}</span>` : ''}</button>`;
}
// commands you can type in the search box
const COMMANDS = [
  ['Shut down', 'shut down shutdown power off spegni arresta', () => api.power('shutdown'), true],
  ['Restart', 'restart reboot riavvia', () => api.power('restart'), true],
  ['Lock', 'lock blocca', () => api.power('lock')],
  ['Sleep', 'sleep sospendi', () => api.power('sleep')],
  ['Sign out', 'sign out log out logout disconnetti esci', () => api.power('logout'), true],
  ['Empty Recycle Bin', 'empty recycle bin trash svuota cestino', () => api.helper('emptybin'), true],
  ['New desktop', 'new virtual desktop nuovo desktop', () => api.helper('desktopnew')],
  ['Show desktop', 'show desktop mostra desktop', () => api.helper('keys', { vks: [0x5b, 0x44] })],
  ['Nimbus settings', 'nimbus settings preferences impostazioni', () => selectTab('settings'), false, true],
  ['Clipboard', 'clipboard paste history appunti incolla', () => selectTab('clipboard'), false, true],
].map(([name, words, run, confirm, stay]) => ({ kind: 'command', name, words, run, confirm: false, needConfirm: !!confirm, stay: !!stay }));

// ---- calculator (no eval): + - * / ^ % ( ) and functions
function calc(expr) {
  const src = expr.replace(/,/g, '.').replace(/×/g, '*').replace(/÷/g, '/').toLowerCase();
  if (!/[\d)]\s*[-+*/^%]|\b(sqrt|radq|sin|cos|tan|log|ln|abs|round)\s*\(|^\s*\(/.test(src) || /[a-z]{2,}/.test(src.replace(/sqrt|radq|sin|cos|tan|log|ln|abs|round|pi/g, ''))) return null;
  let i = 0;
  const peek = () => src[i], skip = () => { while (src[i] === ' ') i++; };
  const num = () => {
    skip();
    if (src.startsWith('pi', i)) { i += 2; return Math.PI; }
    const m = src.slice(i).match(/^\d+(\.\d+)?|^\.\d+/);
    if (m) { i += m[0].length; return parseFloat(m[0]); }
    const f = src.slice(i).match(/^(sqrt|radq|sin|cos|tan|log|ln|abs|round)\s*\(/);
    if (f) {
      i += f[0].length; const v = add(); skip(); if (peek() !== ')') throw 0; i++;
      return { sqrt: Math.sqrt, radq: Math.sqrt, sin: (x) => Math.sin(x * Math.PI / 180), cos: (x) => Math.cos(x * Math.PI / 180), tan: (x) => Math.tan(x * Math.PI / 180), log: Math.log10, ln: Math.log, abs: Math.abs, round: Math.round }[f[1]](v);
    }
    if (peek() === '(') { i++; const v = add(); skip(); if (peek() !== ')') throw 0; i++; return v; }
    if (peek() === '-') { i++; return -unary(); }
    throw 0;
  };
  const unary = () => { let v = num(); skip(); if (peek() === '%') { i++; v /= 100; } return v; };
  const pow = () => { const v = unary(); skip(); if (peek() === '^') { i++; return v ** pow(); } return v; };
  const mul = () => { let v = pow(); for (;;) { skip(); const c = peek(); if (c === '*') { i++; v *= pow(); } else if (c === '/') { i++; v /= pow(); } else return v; } };
  const add = () => { let v = mul(); for (;;) { skip(); const c = peek(); if (c === '+') { i++; v += mul(); } else if (c === '-') { i++; v -= mul(); } else return v; } };
  try { const v = add(); skip(); return i === src.length && Number.isFinite(v) ? v : null; } catch { return null; }
}
const fmtNum = (v) => (Math.abs(v) >= 1e15 || (Math.abs(v) < 1e-6 && v !== 0) ? v.toExponential(6) : String(+v.toFixed(10)));

// ---- conversions: "10 km to mi", "70 kg to lb", "30 c to f", "5 gb to mb", "10 usd to eur"
const UNITS = {
  len: { mm: 0.001, cm: 0.01, m: 1, km: 1000, in: 0.0254, inches: 0.0254, ft: 0.3048, feet: 0.3048, yd: 0.9144, mi: 1609.344, miles: 1609.344 },
  mass: { mg: 1e-6, g: 0.001, kg: 1, t: 1000, oz: 0.0283495, lb: 0.453592, lbs: 0.453592, pounds: 0.453592 },
  data: { b: 1, kb: 1024, mb: 1024 ** 2, gb: 1024 ** 3, tb: 1024 ** 4 },
  vol: { ml: 0.001, cl: 0.01, l: 1, gal: 3.78541, gallons: 3.78541 },
  speed: { 'km/h': 1, kmh: 1, mph: 1.609344, 'm/s': 3.6, knots: 1.852 },
  time: { s: 1, sec: 1, min: 60, h: 3600, hours: 3600, days: 86400 },
};
const TEMP = { c: 'C', '°c': 'C', celsius: 'C', f: 'F', '°f': 'F', fahrenheit: 'F', k: 'K', kelvin: 'K' };
function convert(q) {
  const m = q.replace(',', '.').match(/^(-?[\d.]+)\s*([a-z°/]+)\s+(?:in|to|a|->)\s+([a-z°/]+)$/i);
  if (!m) return null;
  const v = parseFloat(m[1]), from = m[2].toLowerCase(), to = m[3].toLowerCase();
  if (TEMP[from] && TEMP[to]) {
    const c = TEMP[from] === 'C' ? v : TEMP[from] === 'F' ? (v - 32) * 5 / 9 : v - 273.15;
    const r = TEMP[to] === 'C' ? c : TEMP[to] === 'F' ? c * 9 / 5 + 32 : c + 273.15;
    return { text: `${fmtNum(+r.toFixed(2))} °${TEMP[to] === 'K' ? 'K' : TEMP[to]}` };
  }
  for (const t of Object.values(UNITS)) if (t[from] && t[to]) return { text: `${fmtNum(+(v * t[from] / t[to]).toPrecision(8))} ${to}` };
  if (/^[a-z]{3}$/.test(from) && /^[a-z]{3}$/.test(to)) return { fx: [v, from.toUpperCase(), to.toUpperCase()] };
  return null;
}

let startFiles = { q: '', list: [] }, filesT = 0;
function drawStart() {
  if (!startApps) return;
  const raw = $('[data-ssearch]').value.trim(), q = norm(raw), grid = $('.start-grid');
  let html = '';
  if (!q) {
    const top = startApps.filter((a) => usage(a.id).n > 0).sort((a, b) => usage(b.id).n - usage(a.id).n || usage(b.id).t - usage(a.id).t).slice(0, 8);
    startShown = [...top, ...startApps];
    if (top.length) html += `<div class="sgroup">Most used</div>${top.map(startTile).join('')}<div class="sgroup">All apps</div>`;
    html += startApps.map((a, k) => startTile(a, top.length + k)).join('');
  } else {
    const first = [];
    // math and conversions first
    const val = calc(raw);
    if (val != null) first.push({ kind: 'calc', name: '= ' + fmtNum(val), value: fmtNum(val) });
    const conv = convert(q);
    if (conv?.text) first.push({ kind: 'calc', name: conv.text, value: conv.text });
    if (conv?.fx) {
      const [v, from, to] = conv.fx, key = `${from}${to}`;
      if (fxRates.has(key)) { const r = fxRates.get(key); if (r) first.push({ kind: 'calc', name: `${fmtNum(+(v * r).toFixed(2))} ${to}`, value: fmtNum(+(v * r).toFixed(2)) }); }
      else { fxRates.set(key, 0); api.fx(from, to).then((r) => { fxRates.set(key, r || 0); if (r && norm($('[data-ssearch]').value.trim()) === q) drawStart(); }).catch(() => {}); }
    }
    const scored = [];
    for (const a of startApps) { const sc = matchScore(a.name, q); if (sc >= 0) scored.push([sc + Math.min(usage(a.id).n, 30) * 6, a]); }
    for (const st of [...WIN_SETTINGS, ...COMMANDS]) { const sc = Math.max(matchScore(st.name, q, false), matchScore(st.words, q, false) - 100); if (sc >= 0) scored.push([sc - 150, st]); }
    scored.sort((x, y) => y[0] - x[0]);
    const files = startFiles.q === q ? startFiles.list.map((f) => ({ kind: f.folder ? 'folder' : 'file', name: f.name, path: f.path })) : [];
    startShown = [...first, ...scored.slice(0, 24).map((x) => x[1]), ...files, { kind: 'web', name: `Search the web for "${raw}"` }];
    html = startShown.map(startTile).join('');
    // files and folders from the Windows index, as soon as they arrive
    if (startFiles.q !== q && q.length >= 2 && !first.length && !conv) {
      clearTimeout(filesT);
      filesT = setTimeout(async () => {
        const list = await api.filesFind(raw).catch(() => []);
        startFiles = { q, list };
        if (norm($('[data-ssearch]').value.trim()) === q && list.length) drawStart();
      }, 180);
    }
  }
  const keepSel = startSel;
  grid.innerHTML = html;
  $$('.sapp[data-id]', grid).forEach((b) => (startIconCache.has(b.dataset.id) ? loadStartIcon(b) : startIconObs.observe(b)));
  $$('.sapp[data-path]', grid).forEach((b) => api.fileIcon(b.dataset.path).then((u) => { if (u) $('.si', b).innerHTML = `<img src="${u}" alt="">`; }));
  startSel = Math.min(keepSel, startShown.length - 1);
  markStartSel(true);
}
const fxRates = new Map();
function markStartSel(scroll) {
  $$('.start-grid .sapp').forEach((b) => b.classList.toggle('sel', +b.dataset.si === startSel));
  if (scroll) $(`.start-grid [data-si="${startSel}"]`)?.scrollIntoView({ block: 'nearest' });
}
function startKeys(e) {
  const tiles = $$('.start-grid .sapp');
  if (!tiles.length) return;
  const cur = tiles.find((b) => +b.dataset.si === startSel) || tiles[0];
  const pos = tiles.indexOf(cur);
  // actual grid columns (section headers take a whole row)
  const sameRow = (a, b) => Math.abs(a.offsetTop - b.offsetTop) < 4;
  let next = null;
  if (e.key === 'ArrowRight') next = tiles[pos + 1];
  else if (e.key === 'ArrowLeft') next = tiles[pos - 1];
  else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    const dir = e.key === 'ArrowDown' ? 1 : -1;
    let k = pos + dir;
    while (tiles[k] && sameRow(tiles[k], cur)) k += dir; // skip the rest of the row
    const row = tiles[k];
    if (row) {
      let best = row, bestD = Infinity;
      for (let j = k; tiles[j] && sameRow(tiles[j], row); j += dir) { const d = Math.abs(tiles[j].offsetLeft - cur.offsetLeft); if (d < bestD) { bestD = d; best = tiles[j]; } }
      next = best;
    }
  } else if (e.key === 'Enter') {
    e.preventDefault();
    const it = startShown[startSel];
    if (it && ($('[data-ssearch]').value.trim() || it.kind === 'app')) runStart(it);
    return;
  } else return;
  e.preventDefault();
  if (next) { startSel = +next.dataset.si; markStartSel(true); }
}
function runStart(it) {
  if (!it) return;
  if (it.kind === 'calc') { api.clipUse({ kind: 'text', text: it.value }, false); it.copied = true; drawStart(); return; }
  if (it.kind === 'command' && it.needConfirm && !it.confirm) { it.confirm = true; drawStart(); return; } // important actions: press Enter twice
  if (it.kind === 'app') {
    const u = { ...(S.cfg.startUsage || {}) };
    u[it.id] = { n: usage(it.id).n + 1, t: Date.now() };
    saveCfg({ startUsage: u });
    api.startLaunch(it.id);
  } else if (it.kind === 'setting') api.open(it.target);
  else if (it.kind === 'file' || it.kind === 'folder') api.open(it.path);
  else if (it.kind === 'command') { it.confirm = false; it.run(); if (it.stay) return; }
  else api.open('https://www.google.com/search?q=' + encodeURIComponent($('[data-ssearch]').value.trim()));
  closePanel();
}

// ================================================================ Wi-Fi networks
async function renderWifi() {
  const box = $('.wifi-list');
  box.innerHTML = '<div class="empty">Looking for networks…</div>';
  const nets = await api.wifiList();
  box.innerHTML = nets.length ? nets.map((n) => `<button class="net ${n.ssid === S.ssid ? 'on' : ''}" data-ssid="${esc(n.ssid)}" data-saved="${n.saved ? 1 : 0}">
      ${ico('wifi', 14, `style="opacity:${0.35 + n.signal / 150}"`)}<span class="grow ellip">${esc(n.ssid)}</span>
      <span class="sub">${n.ssid === S.ssid ? 'Connected' : n.open ? 'Open' : n.saved ? 'Saved' : ''} ${n.open ? '' : ico('lock', 11)}</span></button>`).join('')
    : '<div class="empty">No networks found (is Wi-Fi off?)</div>';
}
async function connectWifi(b) {
  if (b.dataset.saved !== '1') { api.open('ms-settings:network-wifi'); closePanel(); return; } // new networks ask Windows for the password
  $('.sub', b).textContent = 'Connecting…';
  await api.wifiConnect(b.dataset.ssid);
  setTimeout(() => { pollControls().then(renderWifi); }, 3500);
}

// ================================================================ notifications (Windows notification center database)
const appNames = new Map();
const appLabel = (id) => appNames.get(id) || prettyApp(id);
async function pollNotifs() {
  const list = await api.helper('notifs').catch(() => null);
  if (!list) return;
  if (!S.notifAppsLogged && S.primary) { S.notifAppsLogged = true; api.log('apps in the notification list: ' + [...new Set(list.map((n) => n.app))].join(', ')); }
  const hidden = new Set(S.cfg.dismissedNotifs || []);
  S.notifs = list.filter((n) => !hidden.has(n.id)).map(parseNote).filter((n) => n.title || n.body);
  const newest = S.notifs.reduce((m, n) => Math.max(m, n.id), 0);
  $('#notifBtn').classList.toggle('badge', newest > (S.cfg.notifSeen || 0));
  // popups for notifications that arrived since Nimbus started
  if (S.lastToastId == null) S.lastToastId = newest;
  else if (newest > S.lastToastId) {
    if (S.cfg.nimbusBanners && S.primary) S.notifs.filter((n) => n.id > S.lastToastId).reverse().forEach((n) => api.toastShow({ ...n, app: appLabel(n.appId) }));
    S.lastToastId = newest;
  }
  if (S.mode === 'panel' && S.tab === 'notifs') { renderNotifs(); markNotifsSeen(); }
  updateDock(); // unread badges on the icons
}
function markNotifsSeen() {
  const newest = S.notifs.reduce((m, n) => Math.max(m, n.id), 0);
  $('#notifBtn').classList.remove('badge');
  if (newest > (S.cfg.notifSeen || 0)) saveCfg({ notifSeen: newest });
}
function dismissNotifs(ids) { saveCfg({ dismissedNotifs: [...(S.cfg.dismissedNotifs || []), ...ids].slice(-400) }).then(pollNotifs); }
async function renderNotifs() {
  const box = $('.nlist');
  if (!S.notifs.length) { box.innerHTML = `<div class="empty">${ico('bell', 14)} No notifications</div>`; return; }
  if (!appNames.size) (await api.startApps().catch(() => [])).forEach((a) => appNames.set(a.id, a.name));
  box.innerHTML = S.notifs.slice(0, 40).map((n) => `<div class="note" data-napp="${esc(n.appId)}">
      <span class="note-ic" data-nic="${esc(n.appId)}">${esc(appLabel(n.appId)[0] || '?')}</span>
      <div class="col grow" style="gap:1px;min-width:0">
        <div class="row" style="gap:6px"><span class="sub ellip grow">${esc(appLabel(n.appId))}</span><span class="sub">${ago(n.time)}</span></div>
        <b class="ellip">${esc(n.title)}</b><span class="note-b">${esc(n.body)}</span>
      </div>
      <button class="pv-x" data-ndis="${n.id}" title="Dismiss">${ico('x', 11)}</button></div>`).join('');
  $$('[data-nic]', box).forEach((ic) => api.startIcon(ic.dataset.nic).then((u) => { if (u) ic.innerHTML = `<img src="${u}" alt="">`; }));
}

// ================================================================ audio: output and per-app volume
async function renderAudio() {
  const [outs, sess] = await Promise.all([api.helper('outputs').catch(() => []), api.helper('sessions').catch(() => [])]);
  $('.out-list').innerHTML = (outs || []).map((o) => `<button class="net ${o.def ? 'on' : ''}" data-out="${esc(o.id)}">${ico('vol', 13)}<span class="grow ellip">${esc(o.name)}</span>${o.def ? ico('check', 12) : ''}</button>`).join('')
    || '<div class="empty">No outputs</div>';
  const icons = await Promise.all((sess || []).map((x) => (x.exe ? api.fileIcon(x.exe) : null)));
  const mix = $('.mix-list');
  mix.innerHTML = (sess || []).map((x, i) => `<div class="mix">
      ${icons[i] ? `<img src="${icons[i]}" alt="">` : ico('music', 14)}<span class="ellip mix-n">${esc(x.name)}</span>
      <div class="slider-wrap grow"><input type="range" class="thin" min="0" max="100" value="${x.vol}" data-svol="${x.pid}"><span class="pct thin-pct"></span></div>
      <button class="ibtn dim ${x.mute ? '' : 'on'}" data-smute="${x.pid}">${ico(x.mute ? 'mute' : 'vol', 13)}</button></div>`).join('')
    || '<div class="empty">No app is playing audio</div>';
  $$('[data-svol]', mix).forEach(paintRange);
}
// volume of each app playing sound, right under the main volume in Controls
let mixSig = '';
async function renderMixMini() {
  const box = $('[data-mixmini]');
  const sess = (await api.helper('sessions').catch(() => []) || []).filter((x) => !/nimbus/i.test(x.exe || '')).sort((a, b) => a.name.localeCompare(b.name));
  const sig = sess.map((x) => x.pid).join(',');
  if (sig !== mixSig) {
    mixSig = sig;
    const icons = await Promise.all(sess.map((x) => (x.exe ? api.fileIcon(x.exe).catch(() => '') : '')));
    box.innerHTML = sess.map((x, i) => `<div class="mixm">
      <button class="mixm-ic${x.mute ? ' muted' : ''}" data-smute="${x.pid}" ${x.mute ? '' : 'data-on'}>${icons[i] ? `<img src="${icons[i]}" alt="">` : ico('music', 12)}</button>
      <div class="col grow mixm-c"><span class="mixm-n ellip">${esc(x.name)}</span>
      <div class="slider-wrap"><input type="range" class="thin" min="0" max="100" value="${x.vol}" data-svol="${x.pid}"><span class="pct thin-pct"></span></div></div></div>`).join('');
    box.hidden = !sess.length;
  }
  for (const x of sess) {
    const r = $(`[data-svol="${x.pid}"]`, box), b = $(`[data-smute="${x.pid}"]`, box);
    if (r && document.activeElement !== r && Date.now() - (r._at || 0) > 1500) r.value = x.vol;
    if (r) paintRange(r);
    if (b) { b.classList.toggle('muted', x.mute); b.toggleAttribute('data-on', !x.mute); }
  }
  fit();
}
// app sliders (Controls and the Audio page): changing one sets that app's volume
document.addEventListener('input', (e) => {
  const r = e.target.closest?.('[data-svol]');
  if (!r) return;
  paintRange(r); r._at = Date.now();
  clearTimeout(r._t); r._t = setTimeout(() => api.helper('sessionvol', { pid: +r.dataset.svol, v: +r.value }), 40);
});
// mouse wheel over any volume or brightness slider moves it
document.addEventListener('wheel', (e) => {
  const r = e.target.closest?.('.slider-wrap')?.querySelector('input[type=range][data-vol], input[type=range][data-svol], input[type=range][data-bright]');
  if (!r) return;
  e.preventDefault(); e.stopPropagation();
  r.value = Math.max(0, Math.min(100, +r.value + (e.deltaY < 0 ? 2 : -2)));
  r.dispatchEvent(new Event('input', { bubbles: true }));
}, { passive: false, capture: true });

// ================================================================ clipboard and emoji
const EMOJI = {
  'Smileys': '😀 😃 😄 😁 😆 😅 🤣 😂 🙂 😉 😊 😇 🥰 😍 🤩 😘 😋 😛 😜 🤪 😝 🤑 🤗 🤭 🤫 🤔 🤐 🤨 😐 😑 😶 😏 😒 🙄 😬 😌 😔 😪 😴 😷 🤒 🤕 🤢 🤮 🥵 🥶 🥴 😵 🤯 🤠 🥳 😎 🤓 🧐 😕 😟 🙁 😮 😯 😲 😳 🥺 😦 😧 😨 😰 😥 😢 😭 😱 😖 😣 😞 😓 😩 😫 🥱 😤 😡 😠 🤬 😈 👿 💀 ☠️ 💩 🤡 👻 👽 🤖',
  'Gestures': '👋 🤚 🖐️ ✋ 🖖 👌 🤌 🤏 ✌️ 🤞 🤟 🤘 🤙 👈 👉 👆 👇 ☝️ 👍 👎 ✊ 👊 🤛 🤜 👏 🙌 👐 🤲 🤝 🙏 ✍️ 💅 💪 🦾 👀 👁️ 🧠 🫶',
  'Hearts': '❤️ 🧡 💛 💚 💙 💜 🖤 🤍 🤎 💔 ❣️ 💕 💞 💓 💗 💖 💘 💝 💟 ♥️ 🔥 ✨ ⭐ 🌟 💫 💥 💯 💢 💤',
  'Animals': '🐶 🐱 🐭 🐹 🐰 🦊 🐻 🐼 🐨 🐯 🦁 🐮 🐷 🐸 🐵 🐔 🐧 🐦 🐤 🦆 🦅 🦉 🦇 🐺 🐗 🐴 🦄 🐝 🦋 🐌 🐞 🐢 🐍 🐙 🦑 🦀 🐠 🐬 🐳 🦈 🐊 🐘 🦒 🐈 🐕',
  'Food': '🍏 🍎 🍐 🍊 🍋 🍌 🍉 🍇 🍓 🍒 🍑 🥭 🍍 🥥 🥝 🍅 🥑 🍆 🥔 🥕 🌽 🌶️ 🥦 🍄 🥐 🍞 🧀 🥚 🍳 🥓 🍔 🍟 🍕 🌭 🥪 🌮 🌯 🍝 🍜 🍣 🍱 🍩 🍪 🎂 🍰 🍫 🍿 ☕ 🍵 🥤 🍺 🍷 🍸',
  'Activities': '⚽ 🏀 🏈 ⚾ 🎾 🏐 🎱 🏓 🥊 🎮 🕹️ 🎲 🧩 🎯 🎳 🎨 🎬 🎤 🎧 🎼 🎹 🥁 🎸 🎻 🏆 🥇 🎉 🎊 🎁 🎈',
  'Objects': '⌚ 📱 💻 ⌨️ 🖥️ 🖱️ 🖨️ 💾 💿 📷 📸 📹 🎥 📺 📻 🎙️ ⏰ ⏳ 💡 🔦 🔋 🔌 💸 💵 💳 💎 🔧 🔨 ⚙️ 🔒 🔑 📦 📌 📎 ✂️ 📝 📚 📖 🔍 🚀 ✈️ 🚗 🏠',
  'Symbols': '✅ ❌ ❓ ❗ ⚠️ 🚫 ⛔ ➕ ➖ ✖️ ➗ ♾️ 💲 ™️ ©️ ®️ 🔴 🟠 🟡 🟢 🔵 🟣 ⚫ ⚪ 🔺 🔻 ▶️ ⏸️ ⏹️ ⏺️ ⏭️ ⏮️ 🔁 🔀 🔊 🔇 🔔 🔕 💬 💭 🗯️ ♻️ ☑️ 🆗 🆕 🆒',
};
const EMOJI_WORDS = { '😂': 'laugh tears joy', '🤣': 'laugh rofl', '😭': 'cry sob', '😍': 'love heart eyes', '❤️': 'heart love', '🔥': 'fire lit', '👍': 'ok thumbs up yes', '👎': 'no thumbs down', '🙏': 'thanks please pray', '😎': 'cool sunglasses', '💀': 'skull dead', '🤔': 'think', '🥳': 'party', '🎉': 'party celebrate', '✅': 'done check ok', '❌': 'no cross error', '⚠️': 'warning', '👀': 'eyes look', '💯': 'hundred', '🚀': 'rocket', '😴': 'sleep', '😡': 'angry', '🥺': 'please pleading', '🤡': 'clown', '👋': 'hi wave hello bye', '💪': 'strong muscle', '✨': 'sparkles', '🎮': 'game controller', '🍕': 'pizza', '☕': 'coffee', '🍺': 'beer', '🎧': 'headphones music', '🐶': 'dog', '🐱': 'cat' };
let clipSub = 'clips';
api.on('clips', (c) => { S.clips = c; if (S.mode === 'panel' && S.tab === 'clipboard') renderClips(); });
function renderClips() {
  const t = tabEl.clipboard, list = $('.clist', t);
  $$('[data-csub]', t).forEach((b) => b.classList.toggle('on', b.dataset.csub === clipSub));
  $('[data-esearchw]', t).hidden = clipSub !== 'emoji';
  $('[data-cclear]', t).hidden = clipSub !== 'clips';
  if (clipSub === 'clips') {
    const pins = (S.cfg.clipPins || []).map((text) => ({ kind: 'text', text, pinned: true }));
    const rest = (S.clips || []).filter((c) => !(c.kind === 'text' && S.cfg.clipPins?.includes(c.text)));
    const all = [...pins, ...rest];
    S.clipShown = all;
    list.className = 'clist rows';
    list.innerHTML = all.length ? all.map((c, i) => `<div class="clip${c.pinned ? ' pinned' : ''}" data-ci="${i}">
        ${c.kind === 'image' ? `<img src="${c.data}" alt="">` : `<span class="ctext">${esc(c.text.slice(0, 300))}</span>`}
        <span class="sub cmeta">${c.pinned ? 'Pinned' : ago(c.time)}</span>
        ${c.kind === 'text' ? `<button class="ibtn dim${c.pinned ? ' act' : ''}" data-cpin="${i}" title="${c.pinned ? 'Unpin' : 'Pin'}">${ico('pin', 12)}</button>` : ''}
        ${c.pinned ? '' : `<button class="ibtn dim" data-cdel="${c.id}" title="Remove">${ico('x', 12)}</button>`}
      </div>`).join('') : `<div class="empty">${ico('clip', 14)} Copy something (Ctrl+C) and find it here. Click to paste it.</div>`;
  } else {
    const q = norm($('[data-esearch]', t).value.trim());
    const recent = S.cfg.emojiRecent || [];
    list.className = 'clist emojis';
    let html = '';
    if (q) {
      const found = Object.values(EMOJI).join(' ').split(' ').filter((e) => norm(EMOJI_WORDS[e] || '').includes(q));
      html = found.length ? found.map((e) => `<button class="emo" data-emo="${e}">${e}</button>`).join('') : '<div class="empty">No emoji for this word</div>';
    } else {
      if (recent.length) html += `<div class="sgroup">Recent</div>${recent.map((e) => `<button class="emo" data-emo="${e}">${e}</button>`).join('')}`;
      for (const [cat, list2] of Object.entries(EMOJI)) html += `<div class="sgroup">${cat}</div>${list2.split(' ').map((e) => `<button class="emo" data-emo="${e}">${e}</button>`).join('')}`;
    }
    list.innerHTML = html;
  }
}
function wireClips() {
  const t = tabEl.clipboard;
  $$('[data-csub]', t).forEach((b) => { b.onclick = () => { clipSub = b.dataset.csub; renderClips(); if (clipSub === 'emoji') $('[data-esearch]', t).focus(); }; });
  $('[data-esearch]', t).addEventListener('input', renderClips);
  $('[data-cclear]', t).onclick = () => api.clipClear();
  $('.clist', t).addEventListener('click', (e) => {
    const pin = e.target.closest('[data-cpin]');
    if (pin) {
      const c = S.clipShown[+pin.dataset.cpin], pins = S.cfg.clipPins || [];
      saveCfg({ clipPins: c.pinned ? pins.filter((x) => x !== c.text) : [c.text, ...pins].slice(0, 20) }).then(renderClips);
      return;
    }
    const del = e.target.closest('[data-cdel]');
    if (del) { api.clipRemove(+del.dataset.cdel); return; }
    const emo = e.target.closest('[data-emo]');
    if (emo) {
      const em = emo.dataset.emo;
      saveCfg({ emojiRecent: [em, ...(S.cfg.emojiRecent || []).filter((x) => x !== em)].slice(0, 16) });
      api.clipUse({ kind: 'text', text: em }, true);
      return;
    }
    const c = e.target.closest('[data-ci]');
    if (c) api.clipUse(S.clipShown[+c.dataset.ci], true); // back to the clipboard and pasted into the previous app
  });
}

// ================================================================ virtual desktops
api.on('desktops', (d) => { S.desktops = d; renderDesks(); });
function renderDesks() {
  const d = S.desktops, show = d && d.names.length > 1;
  for (const box of [$('#desks'), $('#panelDesks')]) {
    box.hidden = !show;
    if (!show) { box.innerHTML = ''; continue; }
    box.innerHTML = d.names.map((n, i) => `<button class="desk${i === d.cur ? ' on' : ''}" data-desk="${i}"></button>`).join('') + `<button class="desk add" data-desknew>${ico('plus', 9)}</button>`;
  }
}
for (const box of [$('#desks'), $('#panelDesks')]) box.addEventListener('click', (e) => {
  const b = e.target.closest('[data-desk]');
  if (b) api.helper('desktopgo', { index: +b.dataset.desk });
  if (e.target.closest('[data-desknew]')) api.helper('desktopnew');
});

// ================================================================ accent color from the wallpaper
let accentWall = '';
async function applyAccent() {
  const root = document.documentElement.style;
  if (S.cfg.accent !== 'wallpaper') { accentWall = ''; root.removeProperty('--accent'); root.removeProperty('--accent-bg'); root.removeProperty('--blue'); return; }
  const wall = await api.helper('wallget').catch(() => '');
  if (!wall || wall === accentWall) return;
  accentWall = wall;
  const src = await api.wallThumb(wall);
  if (!src) return;
  const img = new Image();
  img.onload = () => {
    const c = document.createElement('canvas'); c.width = c.height = 32;
    const x = c.getContext('2d'); x.drawImage(img, 0, 0, 32, 32);
    const d = x.getImageData(0, 0, 32, 32).data;
    // the most vivid and frequent color (no grays or near-blacks)
    const bins = new Map();
    for (let i = 0; i < d.length; i += 4) {
      const [h, sat, l] = rgb2hsl(d[i], d[i + 1], d[i + 2]);
      if (sat < 0.25 || l < 0.15 || l > 0.9) continue;
      const k = Math.round(h / 15);
      const b = bins.get(k) || { n: 0, h: 0, s: 0 };
      b.n += sat; b.h += h * sat; b.s += sat * sat;
      bins.set(k, b);
    }
    const best = [...bins.values()].sort((a, b) => b.n - a.n)[0];
    if (!best) return;
    const col = `hsl(${Math.round(best.h / best.n)}, ${Math.round(Math.min(0.85, Math.max(0.55, best.s / best.n)) * 100)}%, 56%)`;
    root.setProperty('--accent', col); root.setProperty('--accent-bg', col); root.setProperty('--blue', col);
  };
  img.src = src;
}
function rgb2hsl(r, g, b) {
  r /= 255; g /= 255; b /= 255;
  const mx = Math.max(r, g, b), mn = Math.min(r, g, b), l = (mx + mn) / 2;
  if (mx === mn) return [0, 0, l];
  const dd = mx - mn, sat = l > 0.5 ? dd / (2 - mx - mn) : dd / (mx + mn);
  const h = mx === r ? (g - b) / dd + (g < b ? 6 : 0) : mx === g ? (b - r) / dd + 2 : (r - g) / dd + 4;
  return [h * 60, sat, l];
}

// ================================================================ external calendars (secret iCal address from Google or Outlook)
S.events = [];
async function loadEvents() {
  const urls = (S.cfg.icsUrls || []).filter(Boolean);
  if (!urls.length) { S.events = []; return; }
  const texts = await api.ics(urls).catch(() => []);
  const from = new Date(); from.setDate(from.getDate() - 14);
  const to = new Date(); to.setDate(to.getDate() + 120);
  S.events = texts.flatMap((t) => parseICS(t, from, to)).sort((a, b) => a.start - b.start);
  renderDate();
  if (S.mode === 'panel' && S.tab === 'calendar') renderCalendar();
}
function icsDate(v, params) {
  const m = v.match(/^(\d{4})(\d{2})(\d{2})(?:T(\d{2})(\d{2})(\d{2})(Z)?)?/);
  if (!m) return null;
  const allDay = /VALUE=DATE/.test(params) || !m[4];
  if (allDay) return { d: new Date(+m[1], m[2] - 1, +m[3]), allDay };
  return { d: m[7] ? new Date(Date.UTC(+m[1], m[2] - 1, +m[3], +m[4], +m[5], +m[6])) : new Date(+m[1], m[2] - 1, +m[3], +m[4], +m[5], +m[6]), allDay };
}
function parseICS(text, from, to) {
  const lines = text.replace(/\r?\n[ \t]/g, '').split(/\r?\n/);
  const out = [];
  let ev = null;
  for (const line of lines) {
    if (line === 'BEGIN:VEVENT') { ev = { ex: new Set() }; continue; }
    if (line === 'END:VEVENT' && ev) {
      if (ev.start) {
        const dur = (ev.end ? ev.end.d - ev.start.d : 3600000);
        const push = (d) => { if (d >= from && d <= to && !ev.ex.has(+d)) out.push({ title: ev.title || 'Event', start: d, end: new Date(+d + dur), allDay: ev.start.allDay }); };
        if (ev.rrule) {
          const r = Object.fromEntries(ev.rrule.split(';').map((x) => x.split('=')));
          const step = +(r.INTERVAL || 1), until = r.UNTIL ? icsDate(r.UNTIL, '').d : to;
          let count = +(r.COUNT || 9999), d = new Date(ev.start.d);
          const days = r.BYDAY ? r.BYDAY.split(',').map((x) => ['SU', 'MO', 'TU', 'WE', 'TH', 'FR', 'SA'].indexOf(x.slice(-2))) : null;
          for (let guard = 0; d <= until && d <= to && count > 0 && guard < 2000; guard++) {
            if (r.FREQ === 'WEEKLY' && days) {
              const wk = new Date(d); wk.setDate(d.getDate() - d.getDay());
              for (const wd of days) { const x = new Date(wk); x.setDate(wk.getDate() + wd); if (x >= ev.start.d && x <= until && count > 0) { push(x); count--; } }
              d.setDate(d.getDate() + 7 * step);
            } else {
              push(new Date(d)); count--;
              if (r.FREQ === 'DAILY') d.setDate(d.getDate() + step);
              else if (r.FREQ === 'WEEKLY') d.setDate(d.getDate() + 7 * step);
              else if (r.FREQ === 'MONTHLY') d.setMonth(d.getMonth() + step);
              else if (r.FREQ === 'YEARLY') d.setFullYear(d.getFullYear() + step);
              else break;
            }
          }
        } else push(ev.start.d);
      }
      ev = null; continue;
    }
    if (!ev) continue;
    const i = line.indexOf(':'), head = line.slice(0, i), val = line.slice(i + 1);
    const [name, ...params] = head.split(';');
    if (name === 'SUMMARY') ev.title = val.replace(/\\([,;\\])/g, '$1').replace(/\\n/gi, ' ');
    else if (name === 'DTSTART') ev.start = icsDate(val, params.join(';'));
    else if (name === 'DTEND') ev.end = icsDate(val, params.join(';'));
    else if (name === 'RRULE') ev.rrule = val;
    else if (name === 'EXDATE') val.split(',').forEach((v) => { const x = icsDate(v, params.join(';')); if (x) ev.ex.add(+x.d); });
  }
  return out;
}
const eventsOn = (day) => S.events.filter((e) => sameDay(e.start, day) || (e.allDay && e.start <= day && e.end > day));

// ================================================================ startup
(async function init() {
  S.cfg = await loadCfg();
  const st = await api.state();
  S.windows = st.windows || []; S.tray = st.tray || []; S.media = st.media; S.primary = st.primary; S.clips = st.clips || []; S.desktops = st.desktops;
  api.on('cfg', (c) => {
    const relayout = c.layout !== S.cfg.layout || !!c.snapEdge !== !!S.cfg.snapEdge;
    S.cfg = c;
    renderApps();
    applyAccent();
    if (relayout) { shellW = 0; applyLayout(); }
  });
  buildTabs();
  wireClips();
  renderDesks();
  applyAccent();
  loadEvents();
  setInterval(() => { if (S.mode !== 'panel') api.trimMemory(); }, 10 * 60000);
  setInterval(applyAccent, 30000); // the wallpaper can change (slideshow, other apps)
  setInterval(loadEvents, 15 * 60000);
  selectTab('home');
  shell.classList.add('instant');
  applyLayout();
  requestAnimationFrame(() => requestAnimationFrame(() => shell.classList.remove('instant')));
  renderDate(); renderNotch(); renderTray(); renderApps();
  if (S.media) { setArtColor(S.media.thumb); loadLyrics(S.media); }
  api.helper('volget').then((v) => { if (v) { S.vol = v.vol; S.mute = v.mute; } }).catch(() => {});
  setInterval(() => { tickMedia(); tickTimer(); }, 250);
  setInterval(() => {
    renderDate();
    if (!S.media) renderNotch();
    if (S.mode === 'panel' && (S.tab === 'home' || S.tab === 'monitor')) pollStats();
  }, 1500);
  setInterval(() => { if (S.mode === 'panel' && (S.tab === 'home' || S.tab === 'controls')) pollControls(); }, 4000);
  setInterval(() => { if (S.mode === 'panel' && S.tab === 'controls') renderMixMini(); }, 2000);
  // toasts and reminders only from the main dock (so they don't repeat on multiple screens)
  setInterval(pollNotifs, 2000);
  pollNotifs();
  if (S.primary) { setInterval(checkReminders, 20000); checkReminders(); }
})();
