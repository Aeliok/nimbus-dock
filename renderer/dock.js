// The row of apps: hover wave, order, clicks, dragging, tray, virtual desktops
'use strict';

// ================================================================ dock
$('#startBtn').innerHTML = ico('win', 19);
$('#quickBtn').innerHTML = ico('wifi', 17) + ico('vol', 17);
$('#notifBtn').innerHTML = ico('bell', 18);
for (const b of $$('.chev')) b.innerHTML = ico('up', 17);
$('#panelDesktop').innerHTML = ico('monitor', 17);
$('#startBtn').onclick = () => openPanel('start');
$('#startBtn').oncontextmenu = (e) => { e.preventDefault(); api.helper('keys', { vks: [0x5b] }); }; // Windows Start
$('#quickBtn').onclick = () => openPanel('controls');
$('#notifBtn').onclick = () => openPanel('notifs');
$('#notifBtn').oncontextmenu = (e) => { e.preventDefault(); api.helper('keys', { vks: [0x5b, 0x4e] }); }; // Windows notification center
$('#dockClock').onclick = () => openPanel('calendar');
$('#desktopBtn').onclick = () => api.helper('keys', { vks: [0x5b, 0x44] });
$('#panelDesktop').onclick = () => { closePanel(); api.helper('keys', { vks: [0x5b, 0x44] }); };
// tray apps behind an arrow, like Windows: it turns while the tray is open
for (const b of $$('.chev')) b.onclick = () => {
  if (popKey === 'tray') popHide(); else popShow('tray', S.tray, anchorOf(b), false);
};
// a click anywhere else in the dock or panel closes the open popup (the buttons that toggle one handle it themselves)
document.addEventListener('pointerdown', (e) => { if (!e.target.closest?.('.chev, .stack')) popHide(); }, true);
for (const b of $$('.bar > button')) b.addEventListener('mouseenter', () => { if (b.id !== 'trayBtn') popHide(); });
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
  S.mute = false; touch('vol');
  sendVol(S.vol);
  if (S.cfg.island === false) popShow('tip', { text: `Volume ${S.vol}%` }, anchorOf(e.target.closest('button, .sep, #apps') || $('#quickBtn')), true); // otherwise the island shows it
}, { passive: true });

// Hover: the icons swell like a wave that follows the pointer (as on macOS) instead of each one jumping up on its own.
// Every icon is a critically damped spring: it speeds up and lands softly, never overshoots, and keeps its momentum when
// the pointer changes direction. Only `scale` and `translate` change, so the page is never laid out again.
const MAG = 0.22, REACH = 58, PUSH = 2, STIFF = 24; // peak growth, wave radius (px), room made by the neighbours (px), spring speed
function magnifier(zone) {
  const springs = new Map(); // icon → { cx, s, sv, t, tv }
  let px = 0, inside = false, pressed = null, raf = 0, last = 0, measured = 0;
  const measure = () => {
    measured = performance.now();
    const list = $$('.app', zone);
    for (const a of springs.keys()) if (!a.isConnected) springs.delete(a);
    for (const a of list) {
      const st = springs.get(a) || { s: 0, sv: 0, t: 0, tv: 0 }, r = a.getBoundingClientRect();
      st.cx = r.left + r.width / 2 - st.t;
      springs.set(a, st);
    }
  };
  const step = (now) => {
    const dt = Math.min(0.032, Math.max(0.001, (now - last) / 1000)); last = now;
    const e = Math.exp(-STIFF * dt);
    let busy = false;
    for (const [a, st] of springs) {
      const d = inside ? (px - st.cx) / REACH : 1, near = Math.abs(d) < 1;
      const s1 = near ? MAG * (Math.cos(Math.PI * d) + 1) / 2 * (pressed === a ? 0.25 : 1) : 0;
      const t1 = near ? -PUSH * Math.sin(Math.PI * d) : 0;
      let k = (st.sv + STIFF * (st.s - s1)) * dt;
      const s = s1 + (st.s - s1 + k) * e; st.sv = (st.sv - STIFF * k) * e;
      k = (st.tv + STIFF * (st.t - t1)) * dt;
      const t = t1 + (st.t - t1 + k) * e; st.tv = (st.tv - STIFF * k) * e;
      st.s = s; st.t = t;
      const still = Math.abs(s - s1) < 0.0005 && Math.abs(t - t1) < 0.02 && Math.abs(st.sv) < 0.01 && Math.abs(st.tv) < 0.4;
      if (still) { st.s = s1; st.t = t1; st.sv = st.tv = 0; } else busy = true;
      a.style.scale = st.s ? (1 + st.s).toFixed(4) : '';
      a.style.translate = st.t ? st.t.toFixed(2) + 'px' : '';
      a.classList.toggle('mag', st.s > 0.02); // the bitmap made for the bigger size
      a.style.willChange = still ? '' : 'scale, translate'; // at rest the icon is drawn again at its real size: sharp
    }
    raf = busy ? requestAnimationFrame(step) : 0;
  };
  const wake = () => { if (!raf) { last = performance.now(); raf = requestAnimationFrame(step); } };
  const leave = () => { if (!inside && !pressed) return; inside = false; pressed = null; wake(); };
  zone.addEventListener('pointermove', (e) => {
    if (S.dragging) return;
    if (!inside || performance.now() - measured > 300) measure(); // the row may have moved or changed meanwhile
    inside = true; px = e.clientX; wake();
  });
  zone.addEventListener('pointerleave', leave);
  document.documentElement.addEventListener('pointerleave', leave);
  zone.addEventListener('dragstart', leave);
  zone.addEventListener('pointerdown', (e) => { pressed = e.target.closest('.app'); if (pressed) wake(); });
  document.addEventListener('pointerup', () => { if (pressed) { pressed = null; wake(); } });
  document.addEventListener('pointercancel', leave);
}
for (const zone of [$('.bar'), $('.pdock')]) magnifier(zone);

// Icons added, removed or reordered: the others slide from where they were to where they are now
function slideFrom(zone) {
  if (!zone.offsetWidth || !zone.closest('.face')?.classList.contains('on') || !$('.app', zone)) return () => {};
  const row = $('#apps, #panelApps', zone);
  const nodes = () => [...zone.children, ...$$('.app', row)];
  const left = (n) => n.getBoundingClientRect().left - (parseFloat(n.style.translate) || 0);
  const mid = (n) => { const r = n.getBoundingClientRect(); return n.classList.contains('app') ? r.left + r.width / 2 - (parseFloat(n.style.translate) || 0) : left(n); };
  const before = new Map(nodes().map((n) => [n, mid(n)]));
  return () => {
    const all = nodes();
    for (const n of all) for (const an of n.getAnimations()) if (an.id === 'slide') an.cancel();
    const by = new Map(all.map((n) => [n, before.has(n) ? before.get(n) - mid(n) : null]));
    const rowBy = by.get(row) || 0;
    for (const [n, d] of by) {
      if (d == null) { n.animate([{ opacity: 0, transform: 'scale(.5)' }, { opacity: 1, transform: 'none' }], { duration: 340, easing: 'cubic-bezier(.2, .8, .2, 1)' }); continue; }
      const dx = n.parentElement === row ? d - rowBy : d; // the icons ride along with their row
      if (Math.abs(dx) > 0.5) n.animate([{ transform: `translateX(${dx}px)` }, { transform: 'none' }], { id: 'slide', duration: 360, easing: 'cubic-bezier(.3, .7, .1, 1)' });
    }
  };
}

// dock items: pinned apps + open unpinned apps (grouped by executable)
const iconCache = new Map();
const base = (p) => (p || '').split('\\').pop().toLowerCase(), stem = (p) => base(p).replace(/\.(exe|lnk)$/, '');
const appName = (exe) => cap((exe || '').split('\\').pop().replace(/\.exe$/i, '')) || 'App';
// Windows lists the windows from the last one used. The dock doesn't follow that: every app keeps the place where it first
// appeared (also when it is closed and opened again, and after a restart), and so do the windows of an app.
let appOrder = []; try { appOrder = JSON.parse(localStorage.appOrder || '[]'); } catch { }
if (!Array.isArray(appOrder)) appOrder = [];
let winOrder = [];
function placed(windows) {
  const open = new Set(windows.map((w) => w.hwnd));
  winOrder = winOrder.filter((h) => open.has(h));
  let added = false;
  for (const w of windows) {
    if (!winOrder.includes(w.hwnd)) winOrder.push(w.hwnd);
    const k = base(w.exe);
    if (k && !appOrder.includes(k)) { appOrder.push(k); added = true; }
  }
  if (added) try { localStorage.appOrder = JSON.stringify(appOrder); } catch { }
  return windows.map((w, z) => ({ ...w, z })) // z: 0 is the last one used
    .sort((a, b) => appOrder.indexOf(base(a.exe)) - appOrder.indexOf(base(b.exe)) || winOrder.indexOf(a.hwnd) - winOrder.indexOf(b.hwnd));
}
const lastUsed = (wins) => wins.reduce((a, b) => (b.z < a.z ? b : a));
function dockItems() {
  const groups = new Map();
  for (const w of placed(S.windows)) {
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
  if (!S.cfg) return; // still starting
  // getting the icons ready takes a moment: what is drawn is always the state at the end of it, never the one before
  const paths = () => dockItems().map((it) => it.path).join('|');
  for (let ready; ready !== paths();) {
    ready = paths();
    const list = ready ? ready.split('|') : [], missing = [...new Set(list)].filter((p) => !iconCache.has(p));
    if (missing.length) {
      missing.forEach((p) => iconCache.set(p, null));
      const icons = await api.appIcons(missing);
      missing.forEach((p, i) => { iconCache.set(p, icons[i]); if (!icons[i]) setTimeout(() => iconCache.delete(p), 30000); }); // none: asked again later
      S.dockSig = '';
    }
    for (let k; k !== iconSig();) { k = iconSig(); await prepIcons(list.map((p) => iconCache.get(p)), dockSizes()); } // again if the accent or the scale changed meanwhile
  }
  const items = dockItems();
  // apps live in the dock and, in Notch mode, in the strip at the bottom of the panel
  const boxes = [$('#apps'), $('#panelApps')];
  const sig = items.map((it) => it.key + (iconCache.get(it.path) ? '+' : '')).join('|') + iconSig();
  if (sig !== S.dockSig) {
    S.dockSig = sig;
    for (const box of boxes) {
      const slide = slideFrom(box.parentElement);
      // icons that stay keep their element (and whatever animation they are in); only the differences change
      const old = new Map($$('.app', box).map((a) => [a._key, a])), row = [];
      $$('.run-sep', box).forEach((x) => x.remove());
      items.forEach((it, i) => {
        if (!it.pinned && i > 0 && items[i - 1].pinned) row.push(el('<div class="sep run-sep"></div>'));
        const ic = iconCache.get(it.path);
        const pic = ic ? picHTML(ic) : `<div class="ph">${esc(it.name[0] || '?')}</div>`;
        const kept = old.get(it.key);
        if (kept) {
          old.delete(it.key);
          if (kept._pic !== pic) { kept._pic = pic; kept.firstElementChild.replaceWith(el(pic)); }
          row.push(kept);
          return;
        }
        const a = el(`<div class="app">${pic}</div>`);
        a._key = it.key; a._pic = pic;
        a.onclick = (e) => clickApp(a, e);
        // middle click: closes the app's windows (like the Windhawk mod); launches it if it isn't open
        a.onauxclick = (e) => {
          if (e.button !== 1) return;
          const hw = a._item.wins.map((w) => w.hwnd);
          if (hw.length) { api.helper('winclose', { hwnds: hw }); popHide(); } else launch(a);
        };
        a.oncontextmenu = (e) => { e.preventDefault(); showAppMenu(a); };
        a.onmouseenter = () => hoverApp(a);
        a.onmouseleave = () => hoverApp(null);
        wireDrag(a);
        row.push(a);
      });
      for (const a of old.values()) { if (hoverFor === a) hoverApp(null); a.remove(); }
      row.forEach((n, i) => { if (box.children[i] !== n) box.insertBefore(n, box.children[i] || null); });
      slide();
    }
  }
  boxes.forEach((box) => $$('.app', box).forEach((a, i) => {
    const it = items[i];
    a._item = it;
    a.classList.toggle('run', it.wins.length > 0);
    decorateApp(a, it);
    a.classList.toggle('multi', it.wins.length > 1);
    a.classList.toggle('active', it.wins.some((w) => w.active));
  }));
  requestAnimationFrame(markOverflow);
  if (popKey === 'previews' && hoverFor?.isConnected && hoverFor._item.wins.length) showHover(hoverFor); // windows opened or closed while you look at the previews
  reportMinRects();
}
let realWins = [], activeT = 0;
const withActive = (list, hwnd) => { const w = list.find((x) => x.hwnd === hwnd); return [...(w ? [{ ...w, active: true }] : []), ...list.filter((x) => x !== w).map((x) => ({ ...x, active: false }))]; };
let pressed = null; // the window just asked for (0: minimized)
const settleWins = (ms) => { clearTimeout(activeT); activeT = setTimeout(() => { pressed = null; S.windows = realWins; updateDock(); }, ms); };
api.on('windows', (list) => {
  realWins = list || [];
  if (pressed && performance.now() - pressed.at < 300) { S.windows = withActive(realWins, pressed.hwnd); settleWins(300); }
  else { clearTimeout(activeT); pressed = null; S.windows = realWins; }
  updateDock();
});
// the icon answers the press at once; Windows confirms a moment later (or, if nothing happened, it goes back)
function markActive(hwnd) {
  pressed = { hwnd, at: performance.now() };
  S.windows = withActive(S.windows, hwnd);
  updateDock(); settleWins(1200);
}

// app name or previews of its windows, on hover
let hoverT = 0, hoverFor = null, lastPreview = 0;
function hoverApp(a) {
  clearTimeout(hoverT);
  if (hoverFor && lastPreview) lastPreview = Date.now(); // leaving an app whose previews were showing
  hoverFor = a;
  if (a && !a._item.wins.length && lastPreview) popHide(); // no windows: no previews (and no label)
  if (a && !S.dragging && a._item.wins.length) hoverT = setTimeout(() => showHover(a), Date.now() - lastPreview < 600 ? 0 : 140);
}
function showHover(a) {
  if (!a.isConnected) return;
  const it = a._item;
  lastPreview = Date.now();
  if (!it.wins.length) return; // no labels on the dock: only previews of open windows
  popShow('previews', {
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
    S.dragging = true; popHide(); api.hold('input', true);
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
bar.addEventListener('dragover', (e) => { if (!e.dataTransfer.types.includes('Files')) return; e.preventDefault(); $('#dock').classList.add('drop'); });
bar.addEventListener('dragleave', () => $('#dock').classList.remove('drop'));
bar.addEventListener('drop', (e) => {
  if (!e.dataTransfer.types.includes('Files')) return;
  e.preventDefault();
  $('#dock').classList.remove('drop');
  dropOnDock([...e.dataTransfer.files].map((f) => api.filePath(f)));
});
// files dropped on the notch go where they'd go on the dock
$('.pill').addEventListener('dragover', (e) => { if (e.dataTransfer.types.includes('Files')) e.preventDefault(); });
$('.pill').addEventListener('drop', (e) => {
  if (!e.dataTransfer.types.includes('Files')) return;
  e.preventDefault();
  dropOnDock([...e.dataTransfer.files].map((f) => api.filePath(f)));
});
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
    if (S.mode !== 'bar' || !S.cfg) return;
    const box = (n) => { const r = n.getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom].map(Math.round); };
    const items = [];
    if (S.cfg.layout === 'floating') $$('#apps .app').forEach((a) => (a._item?.wins || []).forEach((w) => items.push({ hwnd: w.hwnd, rect: box(a) })));
    api.minRects(items, box(shell));
  }, 300);
}

// a minimized window has just gone into its icon: it takes the hit
api.on('landed', (hwnd) => {
  const a = $$('#apps .app').find((x) => x._item?.wins.some((w) => w.hwnd === hwnd)), n = S.mode !== 'bar' ? null : a || (S.cfg.layout === 'notch' ? $('.pill') : null);
  if (n) (n.querySelector('.pic') || n).animate([{ transform: 'none' }, { transform: a ? 'translateY(2px) scale(.88)' : 'scale(.97)', offset: 0.3 }, { transform: a ? 'translateY(-1px) scale(1.07)' : 'scale(1.015)', offset: 0.65 }, { transform: 'none' }], { duration: 340, easing: 'ease-out' });
});

function launch(a) {
  a.classList.remove('launch'); void a.offsetWidth; a.classList.add('launch');
  api.launch(a._item.path);
}
function clickApp(a, e) {
  clearTimeout(hoverT); // pressed before its previews came up: they aren't needed any more
  const { wins } = dockItems().find((it) => it.key === a._item.key) || a._item;
  if (!wins.length || e.shiftKey) { if (!(e.detail > 1)) launch(a); return; } // a double click opens it once
  const ai = wins.findIndex((w) => w.active);
  if (ai >= 0 && wins.length > 1) { const { hwnd } = wins[(ai + 1) % wins.length]; api.helper('winact', { hwnd, toggle: false }); markActive(hwnd); }
  else { const { hwnd } = ai >= 0 ? wins[ai] : lastUsed(wins); api.helper('winact', { hwnd, toggle: true }); markActive(ai >= 0 ? 0 : hwnd); }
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
  const data = { name: it.name, path: it.path, icon: iconCache.get(it.path) || '', pinned: it.pinned, hwnds: it.wins.map((w) => w.hwnd), snapHw: (it.wins.find((w) => w.active) || (it.wins.length ? lastUsed(it.wins) : null))?.hwnd || 0, recent: [], actions: [] };
  popShow('menu', data, anchor, false);
  const mine = popSeq, info = await api.appsRecent(it.wins[0]?.exe || it.path).catch(() => null);
  if (!info || mine !== popSeq) return; // closed, or another one opened, while looking for the recent files
  data.recent = info.files;
  data.exe = info.exe;
  data.actions = (ACTIONS.find(([re]) => re.test(info.exe))?.[1] || []).filter(([, args]) => args[0]);
  if (data.recent.length || data.actions.length) popShow('menu', data, anchor, false);
}

// tray apps: in the dock behind the ^ button, in the Notch panel directly in the strip
api.on('tray', (list) => { S.tray = list || []; renderTray(); });
function renderTray() {
  for (const b of $$('.chev')) b.hidden = !S.tray.length;
}

// ================================================================ virtual desktops
api.on('desktops', (d) => { S.desktops = d; renderDesks(); });
function renderDesks() {
  const d = S.desktops, show = d && d.names.length > 1;
  for (const box of [$('#desks'), $('#panelDesks')]) {
    box.hidden = !show;
    if (!show) { box.innerHTML = ''; continue; }
    box.innerHTML = d.names.map((n, i) => `<button class="desk${i === d.cur ? ' on' : ''}" data-desk="${i}"></button>`).join('') + `<button class="desk add" data-desknew>${ico('plus', 12)}</button>`;
  }
}
for (const box of [$('#desks'), $('#panelDesks')]) box.addEventListener('click', (e) => {
  const b = e.target.closest('[data-desk]');
  if (b) api.helper('desktopgo', { index: +b.dataset.desk });
  if (e.target.closest('[data-desknew]')) api.helper('desktopnew');
});
