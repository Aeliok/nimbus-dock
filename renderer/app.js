// Nimbus — the shell: dock (Floating) or pill (Notch) that morphs into the panel.
// The page's files share their names (plain scripts, in the order of index.html): state in S, settings in S.cfg, always complete
// (main.js checks them). Here: the state, the shell's shape, the notch, the panel and its tabs; each tab's work is in its own file.
'use strict';
const fmtTime = (s) => { s = Math.max(0, Math.floor(s || 0)); return `${Math.floor(s / 60)}:${pad(s % 60)}`; };
const fmtGB = (b) => (b / 1073741824).toFixed(1) + ' GB';
const fmtRate = (b) => (b > 1048576 ? (b / 1048576).toFixed(1) + ' MB/s' : b > 1024 ? Math.round(b / 1024) + ' KB/s' : Math.round(b) + ' B/s');
const fmtClock = (s) => (s >= 3600 ? Math.floor(s / 3600) + ':' + pad(Math.floor((s % 3600) / 60)) : pad(Math.floor(s / 60))) + ':' + pad(s % 60);
const sameDay = (a, b) => a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();
const timeOf = (ms) => { const d = new Date(ms); return `${pad(d.getHours())}:${pad(d.getMinutes())}`; };

const S = {
  cfg: null, mode: 'bar', tab: 'home', calSub: 'cal',
  windows: [], tray: [], exe: [], dockSig: '',
  media: null, mediaAt: 0, lyrics: null, lyricsKey: '', seeking: false,
  stats: null, netPrev: null, cpuHist: Array(40).fill(0), gpuHist: Array(40).fill(0), netHist: Array(40).fill(0), netRate: { rx: 0, tx: 0 },
  radios: { wifi: null, bt: null }, dark: null, vol: 50, mute: false, bright: null, ssid: '', res: '',
  weather: null, weatherAt: 0, weatherErr: '', place: '',
  walls: [], wallCur: '', wallFilter: '', wallIndexed: false,
  events: [], monthOffset: 0, selDay: new Date(),
  timer: { mode: 'timer', total: 600, left: 600, running: false, endAt: 0, swStart: 0, swAcc: 0 },
  remDraft: { allDay: false, mins: ((new Date().getHours() + 1) % 24) * 60 },
  notifs: [], lastToastId: null,
};
const shell = $('#shell');
// A setting changes here at once and is saved in the background; what is still being saved stays on top of what comes back,
// so two quick changes never undo each other.
const saving = [];
const withSaving = (c) => Object.assign({}, c, ...saving);
function saveCfg(patch) {
  saving.push(patch); S.cfg = { ...S.cfg, ...patch };
  const done = (c) => { saving.splice(saving.indexOf(patch), 1); if (c) S.cfg = withSaving(c); };
  return api.cfgSet(patch).then(done, (e) => { done(); throw e; });
}
// when each thing was last changed by hand: a reading of Windows' state started before that is old news
const touched = {}, touch = (k) => { touched[k] = performance.now(); };
const sendVol = latest((v) => api.helper('volset', { v })), sendBright = latest((v) => api.helper('brightset', { v }), 50);
const sendAppVol = new Map();
async function withDialog(fn) { api.hold('dialog', true); try { return await fn(); } finally { api.hold('dialog', false); } }

// ---- the one popup (menu, previews, tray, folder): which is open, and whether something newer happened meanwhile
let popKey = '', popSeq = 0, popWait = 0;
const chevs = () => $$('.chev').forEach((x) => x.classList.toggle('open', popKey === 'tray'));
function popShow(kind, data, anchor, auto, key = kind) { popKey = key; popSeq++; popWait++; chevs(); api.popShow(kind, data, anchor, auto); }
function popHide() { popKey = ''; popSeq++; chevs(); api.popHide(); }
api.on('pop:opened', () => { popWait = Math.max(0, popWait - 1); });
api.on('pop:closed', () => { if (popWait) return; popKey = ''; popSeq++; chevs(); }); // unless another is already on its way

// ---- double clicks: when the first press opens or closes the panel, the second would land on whatever has just come under
// the mouse (an app, a slider, a button). The same for a press on the notch that hovering has just opened.
let modeAt = -1e9, openedBy = '';
for (const type of ['mousedown', 'click']) document.addEventListener(type, (e) => {
  const dt = performance.now() - modeAt;
  if (e.isTrusted && ((e.detail > 1 && dt < 500) || (openedBy === 'hover' && S.mode === 'panel' && dt < 350))) { e.preventDefault(); e.stopImmediatePropagation(); }
}, true);

// ================================================================ shell shape
// The window is fixed along the bottom of the screen: the dock and panel change shape and slide via CSS only.
// The main process receives the visible rectangle (during the animation, the union of both shapes),
// which it uses to let clicks through outside the dock and to place popups and notifications.
let shellW = 0, shellH = 0, settleT = 0;
const gap = () => (S.cfg?.snapEdge ? 0 : 8);
const rectOf = (w, h) => ({ x: Math.round((innerWidth - w) / 2), y: Math.round(innerHeight - gap() - h), w, h });
// Start's search box: simple, advanced
const SEARCH_HINT = ['Search apps', 'Apps, files, settings, math (2*48), conversions (10 usd to eur)'];
function activeFace() {
  if (S.mode === 'panel') return $('#panel');
  return S.cfg.layout === 'notch' ? $('#notch') : $('#dock');
}
function fit() {
  if (!S.cfg) return;
  // whole real pixels (an even number across: the shape is centred), so its edges are never between two pixels
  const cs = getComputedStyle(activeFace()), k = devicePixelRatio;
  const w = Math.ceil(parseFloat(cs.width) * k / 2 - 0.05) * 2 / k, h = Math.ceil(parseFloat(cs.height) * k - 0.05) / k;
  if (!w || !h || (w === shellW && h === shellH)) return;
  api.shellRect(rectOf(Math.max(w, shellW), Math.max(h, shellH)), false, S.mode);
  shellW = w; shellH = h;
  shell.style.width = w + 'px';
  shell.style.height = h + 'px';
  clearTimeout(settleT);
  settleT = setTimeout(settle, 600); // settle anyway if the animation doesn't start (same size)
}
function settle() {
  api.shellRect(rectOf(shellW, shellH), true, S.mode);
  reportMinRects();
}
window.addEventListener('resize', () => { if (!S.cfg) return; fit(); settle(); placeGlass(); updateDock(); }); // screen or scale changed
api.on('hidden', (h) => { shell.classList.toggle('hidden', h); if (h) popHide(); });

// Liquid Glass: the wallpaper is drawn behind the shell at the exact spot it occupies on the desktop, then blurred in CSS.
// The blurred layer hangs from the shell's bottom centre, which never moves (the shell grows and shrinks around it),
// so it's placed once: nothing is recomputed or repainted while the dock morphs.
let glass = null;
api.on('glass', (g) => {
  glass = g;
  const bg = $('.bg');
  bg.classList.toggle('wallglass', !!g);
  if (g) bg.style.setProperty('--wall', `url("${g.url}")`);
  placeGlass();
});
function placeGlass() {
  if (!glass) return;
  const bg = $('.bg');
  const k = Math.max(glass.dw / glass.iw, glass.dh / glass.ih), w = glass.iw * k, h = glass.ih * k; // wallpaper "fill" mode
  const x0 = (glass.dw - w) / 2 - glass.left, y0 = (glass.dh - h) / 2 - glass.top; // its top-left corner in this window
  bg.style.setProperty('--gw', w + 'px');
  bg.style.setProperty('--gh', h + 'px');
  bg.style.setProperty('--gx', (x0 - innerWidth / 2) + 'px');
  bg.style.setProperty('--gy', (y0 - (innerHeight - gap() - h)) + 'px');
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
  if (m !== S.mode) modeAt = performance.now();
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
  if (!S.cfg) return; // still starting
  api.log(`openPanel ${tab} ${how} (mode ${S.mode})`);
  popHide();
  if (S.mode !== 'panel' || how !== 'hover') api.hold('sticky', how !== 'hover');
  if (S.mode !== 'panel') openedBy = how;
  if (tab) selectTab(tab);
  if (S.mode !== 'panel') setMode('panel');
}
let trimT = 0;
function closePanel() {
  if (S.mode !== 'panel') return;
  api.log('closePanel from ' + (new Error().stack.split('\n')[2] || '').trim());
  if (document.activeElement !== document.body) document.activeElement?.blur();
  setMode('bar');
  restsOnPill = overPill();
  clearTimeout(trimT); trimT = setTimeout(api.trimMemory, 8000); // free the panel's images once it's been closed for a while
  setTimeout(() => { if (S.mode !== 'panel') resetStart(); }, 700); // ready for the next opening, once the closing animation is over
}
// The first time a tab is drawn the graphics card has to prepare for it, and the opening animation stuttered: a few seconds
// after Nimbus starts each tab is drawn once, too faint to be seen, while the dock is at rest
async function warmPanel() {
  const p = $('#panel'), rest = () => S.mode === 'bar' && !shell.classList.contains('hidden') && !shell.matches(':hover');
  const frames = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(r))));
  const left = Object.keys(tabEl);
  while (left.length) {
    if (!rest()) { await new Promise((r) => setTimeout(r, 1000)); continue; }
    const id = left.shift();
    p.classList.add('warm');
    Object.entries(tabEl).forEach(([k, t]) => t.classList.toggle('on', k === id));
    await frames();
    // gone at once, without the closing animation
    p.style.transition = 'none'; p.classList.remove('warm'); void getComputedStyle(p).visibility; p.style.transition = '';
    Object.entries(tabEl).forEach(([k, t]) => t.classList.toggle('on', k === S.tab));
    await new Promise((r) => setTimeout(r, 120));
  }
}
api.on('openPanel', (tab) => openPanel(tab));
api.on('closePanel', closePanel);
api.on('panelkey', (tab) => { if (S.mode === 'panel' && S.tab === tab) closePanel(); else openPanel(tab); }); // Win+A, N, V, S: again to close, as in Windows
api.on('startkey', () => { if (S.mode === 'panel' && S.tab === 'start') closePanel(); else openPanel('start'); });
document.addEventListener('keydown', (e) => { if (e.key === 'Escape') closePanel(); });
$('#panel').addEventListener('pointerdown', () => api.hold('sticky', true)); // using a panel opened by hover keeps it open
// while typing in a field the panel doesn't close when the mouse leaves
document.addEventListener('focusin', (e) => { if ((e.target.tagName === 'INPUT' && e.target.type !== 'range') || e.target.tagName === 'TEXTAREA') api.hold('input', true); });
document.addEventListener('focusout', (e) => { if (e.target.tagName === 'INPUT' || e.target.tagName === 'TEXTAREA') api.hold('input', false); });

// Notch: hovering the pill opens the panel
// (not when the panel has just closed under the mouse: that would open it again at once)
let notchT = 0, mouseAt = null, restsOnPill = false;
const overPill = () => { const p = $('.pill'); return !!mouseAt && S.cfg.layout === 'notch' && Math.abs(mouseAt.x - innerWidth / 2) < p.offsetWidth / 2 + 6 && mouseAt.y > innerHeight - gap() - p.offsetHeight - 6; };
document.addEventListener('mousemove', (e) => { mouseAt = { x: e.clientX, y: e.clientY }; if (restsOnPill && !overPill()) restsOnPill = false; }, { capture: true, passive: true });
document.documentElement.addEventListener('mouseleave', () => { mouseAt = null; restsOnPill = false; clearTimeout(notchT); });
$('.pill').addEventListener('click', () => { clearTimeout(notchT); if (S.mode === 'bar') openPanel('home'); });
$('.pill').addEventListener('mouseenter', () => { clearTimeout(notchT); if (restsOnPill) return; notchT = setTimeout(() => { if (S.mode === 'bar') openPanel('home', 'hover'); }, 180); });
$('.pill').addEventListener('mouseleave', () => clearTimeout(notchT));

// rectangle of an element to place popups: above the bar (dock) or above the element (panel)
function anchorOf(node) {
  const r = node.getBoundingClientRect();
  const top = S.mode === 'bar' ? shell.getBoundingClientRect().top : node.closest('.pdock, .card')?.getBoundingClientRect().top ?? r.top;
  return { x: r.left, w: r.width, top };
}

// ================================================================ Notch
function renderNotch() {
  const pill = $('.pill'), m = S.media, now = new Date();
  pill.classList.toggle('has-media', !!m);
  pill.classList.toggle('playing', !!m?.playing);
  pill.classList.toggle('noart', !m?.thumb);
  if (m?.thumb && $('.pill-art').src !== m.thumb) $('.pill-art').src = m.thumb;
  $('.pill-text').innerHTML = m
    ? `<b>${esc(m.title)}</b>${m.artist ? ` <i>· ${esc(m.artist)}</i>` : ''}`
    : `<b>${pad(now.getHours())}:${pad(now.getMinutes())}</b> <i>· ${D3[now.getDay()]}, ${MONTHS[now.getMonth()].slice(0, 3)} ${now.getDate()}</i>`;
}

// ================================================================ panel: tabs
const TABS_L = [['start', 'win', 'Start'], ['home', 'home', 'Home'], ['controls', 'sliders', 'Controls'], ['monitor', 'activity', 'System'], ['calendar', 'calendar', 'Calendar'], ['weather', 'cloud', 'Weather'], ['walls', 'image', 'Wallpaper']];
const TABS_R = [['clipboard', 'clip', 'Clipboard'], ['notifs', 'bell', 'Notifications'], ['power', 'power', 'Power'], ['settings', 'settings', 'Settings']];
for (const [list, box] of [[TABS_L, '#tabsLeft'], [TABS_R, '#tabsRight']]) {
  for (const [id, icon, title] of list) {
    const b = el(`<button data-tab="${id}">${ico(icon, 24)}<span>${title}</span></button>`);
    b.onclick = (e) => { if (S.tab !== id) selectTab(id); else if (e.detail < 2) closePanel(); }; // the open tab's button closes the panel (not the second half of a double click)
    $(box).appendChild(b);
  }
}
const body = $('#body');
const tabEl = {};
function selectTab(id) {
  S.tab = id;
  $$('.tabs button').forEach((b) => b.classList.toggle('on', b.dataset.tab === (id === 'music' ? 'home' : id))); // the big player is part of Home
  Object.entries(tabEl).forEach(([k, t]) => t.classList.toggle('on', k === id));
  refreshTab();
}

const seekHTML = '<div class="seekrow"><span class="t" data-pos>0:00</span><span class="seek grow"><i class="wave"><b></b></i><input type="range" class="thin" min="0" max="1000" value="0" data-seek aria-label="Position"></span><span class="t" data-dur>0:00</span></div>';
const ctlHTML = `<div class="pctl">
    <button class="ibtn dim" data-m="shuffle" data-shuf title="Shuffle">${ico('shuffle', 17)}</button>
    <button class="ibtn" data-m="prev" title="Previous">${ico('prev', 19)}</button>
    <button class="ibtn play" data-m="toggle" data-pp title="Play or pause">${ico('play', 21)}</button>
    <button class="ibtn" data-m="next" title="Next">${ico('next', 19)}</button>
    <button class="ibtn dim" data-m="repeat" data-rep title="Repeat">${ico('repeat', 17)}</button>
  </div>`;
const volHTML = `<div class="slider-wrap"><input type="range" min="0" max="100" data-vol aria-label="Volume">${ico('vol', 15)}<span class="pct"></span></div>`;
function buildTabs() {
  // Home: the player in the middle; the day on its left, the PC on its right
  tabEl.home = el(`<div class="tab home">
    <div class="hcol">
      <div class="card h-date" data-goto="calendar"><span class="dn" data-dn></span><div class="col grow" style="gap:1px"><span class="wd ellip" data-wd></span><span class="sub ellip" data-next></span></div></div>
      <div class="card h-weather" data-goto="weather"><span data-wnow><span class="sub">Weather…</span></span><div class="col grow" style="gap:1px"><b class="ellip" data-wcond></b><span class="sub ellip" data-wmm></span></div></div>
    </div>
    <div class="card player">
      <div class="row toplay" data-goto="music" style="gap:14px" title="Big player and lyrics"><div class="art ph" data-art>${ico('music', 30)}</div>
        <div class="col grow" style="gap:2px"><div class="ptitle ellip" data-title>Nothing playing</div><div class="partist ellip" data-artist></div><div class="sub ellip" data-src></div></div><span class="ibtn dim">${ico('expand', 17)}</span></div>
      ${seekHTML}${ctlHTML}
    </div>
    <div class="hcol">
      <div class="card">
        <div class="h-tog">
          <button class="tog" data-radio="wifi" title="Wi-Fi">${ico('wifi', 17)}</button>
          <button class="tog" data-radio="bt" title="Bluetooth">${ico('bt', 17)}</button>
          <button class="tog" data-dark title="Dark mode">${ico('moon', 17)}</button>
          <button class="tog" data-mute title="Sound">${ico('vol', 17)}</button>
          <button class="tog" data-goto="controls" title="All controls">${ico('sliders', 17)}</button>
        </div>
        ${volHTML}
      </div>
      <div class="card" data-goto="monitor">
        <div class="h-stat"><span class="lbl">CPU</span><div class="meter" style="--c:var(--s-cpu)"><i data-cpum></i></div><b data-cpu>–</b></div>
        <div class="h-stat"><span class="lbl">RAM</span><div class="meter" style="--c:var(--s-ram)"><i data-ramm></i></div><b data-ram>–</b></div>
        <div class="h-stat"><span class="lbl">Net</span><span class="sub ellip" data-net style="grid-column:span 2">–</span></div>
      </div>
    </div>
  </div>`);

  tabEl.music = el(`<div class="tab music">
    <div class="card player"><button class="ibtn mback" data-goto="home" title="Back to Home">${ico('left', 17)}</button><div class="art ph" data-art title="Open the app that is playing">${ico('music', 48)}</div>
      <div class="col grow" style="gap:14px">
        <div class="col" style="gap:3px"><div class="ptitle ellip" data-title>Nothing playing</div><div class="partist ellip" data-artist></div><span class="src" data-src></span></div>
        ${seekHTML}${ctlHTML}
      </div></div>
    <div class="card lyrics" hidden>${[0, 1, 2, 3].map((i) => `<div class="${i ? '' : 'cur'}" data-l${i}></div>`).join('')}</div>
  </div>`);

  const tile = (attr, icon, title, sub, more = '') => `<div class="tile" role="button" ${attr}><span class="tog">${ico(icon, 17)}</span><span class="ellip"><b class="ellip">${title}</b><span class="sub" data-sub>${sub}</span></span>${more}</div>`;
  tabEl.controls = el(`<div class="tab">
    <div class="ctl-main">
      <div class="ctl-grid">
        ${tile('data-radio="wifi"', 'wifi', 'Wi-Fi', '–', `<button class="ibtn more" data-wifilist title="Choose a network">${ico('right', 15)}</button>`)}
        ${tile('data-radio="bt"', 'bt', 'Bluetooth', '–', `<button class="ibtn more" data-open="ms-settings:bluetooth" title="Devices">${ico('right', 15)}</button>`)}
        ${tile('data-eth', 'eth', 'Ethernet', '–')}
        ${tile('data-dark', 'moon', 'Dark mode', '–')}
        ${tile('data-night', 'night', 'Night light', '–', `<button class="ibtn more" data-open="ms-settings:nightlight" title="Strength and schedule">${ico('right', 15)}</button>`)}
        ${tile('data-dnd', 'dnd', 'Do not disturb', '–', `<button class="ibtn more" data-open="ms-settings:notifications" title="Notification settings">${ico('right', 15)}</button>`)}
        ${tile('data-open="ms-screenclip:"', 'crop', 'Screenshot', 'Pick an area')}
        ${tile('data-rec', 'rec', 'Record', 'Screen video')}
        ${tile('data-open="ms-settings:display"', 'monitor', 'Display', '–')}
      </div>
      <div class="batts" data-batts></div>
    </div>
    <div class="card ctl-side">
      <div class="row thead"><b class="grow">Sound</b><button class="chip" data-audio>Output and mixer</button></div>
      ${volHTML}
      <div class="mix-mini" data-mixmini></div>
      <div class="col" data-brightwrap style="gap:8px;margin-top:auto"><b>Brightness</b><div class="slider-wrap"><input type="range" min="0" max="100" data-bright aria-label="Brightness">${ico('sun', 15)}<span class="pct"></span></div></div>
    </div>
    <div class="wifi-view">
      <div class="row thead"><button class="ibtn" data-wifiback title="Back">${ico('left', 17)}</button><b class="grow">Wi-Fi networks</b><button class="chip" data-open="ms-settings:network-wifi">Windows settings</button></div>
      <div class="wifi-list"></div>
    </div>
    <div class="audio-view">
      <div class="row thead"><button class="ibtn" data-audioback title="Back">${ico('left', 17)}</button><b class="grow">Sound</b><button class="chip" data-open="ms-settings:apps-volume">Windows mixer</button></div>
      <div class="audio-cols">
        <div class="col" style="gap:8px"><span class="lbl">Play through</span><div class="out-list"></div></div>
        <div class="col" style="gap:8px"><span class="lbl">Volume of each app</span><div class="mix-list"></div></div>
      </div>
    </div>
  </div>`);

  tabEl.start = el(`<div class="tab"><div class="start">
    <label class="txt start-search">${ico('search', 17)}<input placeholder="${SEARCH_HINT[0]}" data-ssearch spellcheck="false"><button class="adv" data-adv aria-pressed="false" title="Also search files, settings, commands, math and the web"><span>Advanced</span><i class="sw"></i></button></label>
    <div class="start-body"><div class="start-grid"></div><div class="start-rail" hidden></div></div>
    <div class="row start-foot">
      <span class="avatar">${ico('user', 17)}</span><b data-suser></b><span class="grow"></span>
      <span class="row" data-sfolders style="gap:2px"></span>
    </div>
  </div></div>`);

  const mon = (id, icon, title, gauge) => `<div class="card mon" data-mon="${id}" style="--c:var(--s-${id})"><span class="lbl">${ico(icon, 17)}${title}</span><div class="big" data-v>–</div><div class="sub" data-s></div>${gauge ? '<div class="gauge"><div class="row sub"><span>Used</span><b data-g></b></div><div class="meter"><i></i></div></div>' : ''}</div>`;
  tabEl.monitor = el(`<div class="tab monitor">${mon('cpu', 'cpu', 'Processor')}${mon('gpu', 'gpu', 'Graphics')}${mon('ram', 'ram', 'Memory', true)}${mon('disk', 'disk', 'Disk', true)}${mon('net', 'net', 'Network')}</div>`);
  tabEl.calendar = el('<div class="tab"></div>');
  tabEl.weather = el('<div class="tab"></div>');
  tabEl.walls = el(`<div class="tab"><div class="walls">
    <div class="row">
      <label class="txt">${ico('search', 15)}<input placeholder="Search wallpapers" data-wsearch spellcheck="false"></label><span class="sub" data-wcount></span><span class="grow"></span>
      <div class="seg small" data-wdir title="Which way the wallpapers scroll"><button data-v="vertical">Vertical</button><button data-v="horizontal">Horizontal</button></div>
      <button class="chip" data-wscan title="Read the folder again">Refresh</button>
      <button class="chip" data-wfolder>Choose folder</button>
    </div>
    <div class="wgrid"></div>
  </div></div>`);
  tabEl.clipboard = el(`<div class="tab"><div class="clips">
    <div class="row thead"><div class="seg small" data-cseg><button data-csub="clips">Copied</button><button data-csub="emoji">Emoji</button></div><span class="grow"></span>
      <label class="txt csearch" data-esearchw>${ico('search', 15)}<input placeholder="Search emoji" data-esearch spellcheck="false"></label>
      <button class="chip" data-cclear>Clear all</button></div>
    <div class="clist"></div>
  </div></div>`);
  tabEl.notifs = el(`<div class="tab"><div class="notifs">
    <div class="row thead"><b class="grow">Notifications</b><button class="chip" data-dnd>Do not disturb</button><button class="chip" data-open="ms-settings:notifications">Settings</button><button class="chip" data-nclear>Clear all</button></div>
    <div class="nlist"></div>
  </div></div>`);
  tabEl.power = el('<div class="tab"></div>');
  tabEl.settings = el('<div class="tab"><div class="set"></div></div>');
  Object.values(tabEl).forEach((t) => body.appendChild(t));
  wireTabs();
}

function wireTabs() {
  body.addEventListener('click', (e) => {
    const t = e.target;
    const m = t.closest('[data-m]');
    if (m) { mediaPress(m.dataset.m); return; }
    const g = t.closest('[data-goto]');
    if (g) { selectTab(g.dataset.goto); return; }
    if (t.closest('[data-wifilist]')) { tabEl.controls.classList.add('wifi'); renderWifi(); return; } // inside the Wi-Fi tile
    const o = t.closest('[data-open]');
    if (o) { api.open(o.dataset.open); closePanel(); return; }
    const r = t.closest('[data-radio]');
    if (r) { toggleRadio(r.dataset.radio); return; }
    if (t.closest('[data-dark]')) { setDark(!S.dark); return; }
    if (t.closest('[data-dnd]')) { flip('dnd'); return; }
    if (t.closest('[data-night]')) { flip('night'); return; }
    if (t.closest('[data-mute]')) { S.mute = !S.mute; touch('vol'); api.helper('mute', { m: S.mute }); renderToggles(); return; }
    if (t.closest('[data-rec]')) { closePanel(); setTimeout(() => api.helper('keys', { vks: [0x5b, 0x12, 0x52] }), 250); return; }
    if (t.closest('[data-eth]')) { api.open('ms-settings:network-ethernet'); closePanel(); return; }
    if (t.closest('[data-wifiback]')) { tabEl.controls.classList.remove('wifi'); return; }
    if (t.closest('[data-audio]')) { tabEl.controls.classList.add('audio'); renderAudio(); return; }
    if (t.closest('[data-audioback]')) { tabEl.controls.classList.remove('audio'); return; }
    const out = t.closest('[data-out]');
    if (out) { api.helper('setoutput', { id: out.dataset.out }).then(renderAudio); return; }
    const sm = t.closest('[data-smute]');
    if (sm) {
      const m = sm.matches('.on, [data-on]');
      sm._at = Date.now();
      if (sm.closest('[data-mixmini]')) { sm.classList.toggle('muted', m); sm.toggleAttribute('data-on', !m); } else { sm.classList.toggle('on', !m); sm.innerHTML = ico(m ? 'mute' : 'vol', 17); }
      api.helper('sessionmute', { pid: +sm.dataset.smute, m }).catch(() => {});
      return;
    }
    const net = t.closest('[data-ssid]');
    if (net) { connectWifi(net); return; }
    if (t.closest('[data-nclear]')) { dismissNotifs(S.notifs.map((n) => n.id)); return; }
    const nx = t.closest('[data-ndis]');
    if (nx) { dismissNotifs([+nx.dataset.ndis]); return; }
    const nc = t.closest('[data-napp]');
    if (nc) { api.startLaunch(nc.dataset.napp); closePanel(); return; }
    const sa = t.closest('[data-si]');
    if (sa) { runStart(startShown[+sa.dataset.si]); return; }
    const sc = t.closest('[data-cat]');
    if (sc) { openCat(sc.dataset.cat); return; }
    if (t.closest('[data-tools]')) { startTools = !startTools; const y = $('.start-grid').scrollTop; drawStart(); $('.start-grid').scrollTop = y; $('[data-ssearch]').focus(); return; }
    const sv = t.closest('[data-sview]');
    if (sv) { saveCfg({ startView: sv.dataset.sview }); drawStart(); $('[data-ssearch]').focus(); return; }
    const sl = t.closest('[data-letter]');
    if (sl) { const g = $('.start-grid'), h = $(`[data-az="${sl.dataset.letter}"]`, g); if (h) g.scrollTo({ top: h.offsetTop - g.offsetTop, behavior: 'smooth' }); }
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
      popShow('startctx', { name: it.name, path: p, id: it.id || '', pinned, inStart: S.cfg.startPins.includes(it.id), cat: it.kind === 'app' ? startCat(it) : '', cats: START_CATS, file: /^[a-z]:\\/i.test(p) }, anchorOf(sa), false);
      return;
    }
    const r = e.target.closest('[data-radio]');
    if (r) { e.preventDefault(); api.open(r.dataset.radio === 'bt' ? 'ms-settings:bluetooth' : 'ms-settings:network-wifi'); closePanel(); }
  });
  $$('[data-vol]').forEach((v) => v.addEventListener('input', () => {
    S.vol = +v.value; paintRange(v); touch('vol');
    sendVol(S.vol);
  }));
  $$('[data-bright]').forEach((v) => v.addEventListener('input', () => {
    S.bright = +v.value; paintRange(v); touch('bright');
    sendBright(S.bright);
  }));
  for (const seek of $$('[data-seek]')) {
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
    for (const type of ['pointerup', 'pointercancel', 'blur']) seek.addEventListener(type, () => setTimeout(() => { S.seeking = false; }, 0)); // let go where it was: no change, but it's over
  }

  // Start: type, pick with the arrow keys, Enter opens
  const ss = $('[data-ssearch]');
  ss.addEventListener('input', () => { startSel = 0; startCatOpen = ''; COMMANDS.forEach((c) => { c.confirm = false; }); drawStart(); });
  ss.addEventListener('keydown', startKeys);
  $('[data-adv]').onclick = () => { setAdvanced(!startAdv); drawStart(); ss.focus(); };
  $('.start-grid').addEventListener('mousemove', (e) => { const b = e.target.closest('[data-si]'); if (b && +b.dataset.si !== startSel) { startSel = +b.dataset.si; markStartSel(false); } });

  // pinned apps: dragged into the order one likes. The tile follows the mouse, the others make room
  const sg = $('.start-grid'); let drag = null;
  sg.addEventListener('dragstart', (e) => e.preventDefault());
  sg.addEventListener('pointerdown', (e) => { const b = e.target.closest('[data-pin]'); if (b && e.button === 0) drag = { b, x: e.clientX, y: e.clientY, on: false }; });
  sg.addEventListener('pointermove', (e) => {
    if (!drag) return;
    const { b } = drag;
    if (!drag.on) {
      if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 6) return;
      drag.on = true; const r = b.getBoundingClientRect(); drag.dx = drag.x - r.left; drag.dy = drag.y - r.top;
      sg.setPointerCapture(e.pointerId); b.classList.add('lifted'); // the press now belongs to the grid: letting go opens nothing
    }
    const pins = $$('[data-pin]', sg), was = new Map(pins.map((p) => [p, p.getBoundingClientRect()]));
    const over = pins.find((p) => { const r = was.get(p); return p !== b && !p.getAnimations().length && e.clientX > r.left && e.clientX < r.right && e.clientY > r.top && e.clientY < r.bottom; });
    if (over) {
      if (pins.indexOf(over) > pins.indexOf(b)) over.after(b); else over.before(b);
      for (const p of pins) if (p !== b) { const o = was.get(p), n = p.getBoundingClientRect(); if (o.left !== n.left || o.top !== n.top) p.animate([{ transform: `translate(${o.left - n.left}px, ${o.top - n.top}px)` }, { transform: 'none' }], { duration: 180, easing: 'cubic-bezier(.2, .8, .2, 1)' }); }
    }
    b.style.transform = ''; const home = b.getBoundingClientRect();
    b.style.transform = `translate(${e.clientX - drag.dx - home.left}px, ${e.clientY - drag.dy - home.top}px)`;
  });
  const drop = () => {
    if (!drag) return;
    const { b, on } = drag; drag = null;
    if (!on) return;
    const from = b.style.transform; b.style.transform = ''; b.classList.remove('lifted');
    b.animate([{ transform: from }, { transform: 'none' }], { duration: 180, easing: 'cubic-bezier(.2, .8, .2, 1)' });
    const ids = $$('[data-pin]', sg).map((p) => p.dataset.id);
    saveCfg({ startPins: [...ids, ...S.cfg.startPins.filter((x) => !ids.includes(x))] }); startDrawn = startSig(); // already in place: nothing to draw
  };
  for (const type of ['pointerup', 'pointercancel', 'lostpointercapture']) sg.addEventListener(type, drop);

  // wallpapers
  $('[data-wsearch]').addEventListener('input', (e) => { S.wallFilter = e.target.value.toLowerCase(); renderWalls(); });
  $('[data-wdir]').addEventListener('click', (e) => { const v = e.target.closest('button')?.dataset.v; if (v && v !== S.cfg.wallScroll) { saveCfg({ wallScroll: v }); wallDir(); wallToCurrent(); } });
  $('[data-wfolder]').onclick = async () => {
    const f = await withDialog(api.pickFolder);
    if (f) { await saveCfg({ wallFolder: f }); scanWalls(); }
  };
  $('[data-wscan]').onclick = scanWalls;
  const wg = $('.wgrid');
  // the wheel moves it, down or sideways, like something with a weight on a spring: it picks up speed, keeps it from one
  // notch to the next and slows down to a stop, a little in every frame whatever the screen's rate
  let goal = null, at = 0, speed = 0, last = 0, stillT = 0;
  const prop = () => (S.cfg.wallScroll === 'horizontal' ? 'scrollLeft' : 'scrollTop');
  const halt = () => { goal = null; speed = 0; clearTimeout(stillT); wg.classList.remove('moving'); };
  const glide = (now) => {
    if (goal == null) return;
    const dt = Math.min(.034, Math.max(.001, (now - last) / 1000)), k = 13, off = at - goal, c = speed + k * off, e = Math.exp(-k * dt);
    last = now; at = goal + (off + c * dt) * e; speed = (speed - k * c * dt) * e;
    if (Math.abs(at - goal) < .4 && Math.abs(speed) < 12) { wg[prop()] = goal; goal = null; speed = 0; stillT = setTimeout(halt, 90); return; }
    wg[prop()] = at; requestAnimationFrame(glide);
  };
  wg.addEventListener('wheel', (e) => {
    if (e.ctrlKey) return;
    e.preventDefault();
    const side = prop() === 'scrollLeft', end = side ? wg.scrollWidth - wg.clientWidth : wg.scrollHeight - wg.clientHeight, d = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
    const idle = goal == null; if (idle) { at = wg[prop()]; speed = 0; }
    goal = Math.max(0, Math.min(end, (goal ?? at) + d * (e.deltaMode ? 38 : 1.15)));
    clearTimeout(stillT); wg.classList.add('moving'); // the tiles passing under the mouse don't light up one after the other
    if (idle) { last = performance.now(); requestAnimationFrame(glide); }
  }, { passive: false });
  wg.addEventListener('pointerdown', halt);
  wg.addEventListener('click', (e) => { const b = (e.target === wg ? document.elementFromPoint(e.clientX, e.clientY) : e.target)?.closest('.wall'); if (b) setWall(b._w); });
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
  if (t === 'notifs') { renderNotifs(); markNotifsSeen(); api.helper('dndget').then((v) => { S.dnd = v; renderToggles(); }).catch(() => {}); }
  if (t !== 'controls') tabEl.controls.classList.remove('wifi', 'audio');
  if (t === 'walls') loadWalls();
  if (t === 'power') renderPower();
  if (t === 'settings') renderSettings();
  if (t === 'clipboard') renderClips();
  renderMedia();
  renderDate();
}
