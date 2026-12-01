// Live features of the dock: the Dynamic Island, icons that ask for attention, unread badges,
// progress bars, Stacks (folders in the dock), the audio visualizer and Quick Look in the Shelf.
// Loaded after app.js: it uses its state (S) and helpers.
'use strict';

// ================================================================ Dynamic Island
// A black pill that grows for a moment when something happens (volume, timer, events, devices, new track).
// In Notch mode it grows out of the notch; in Floating mode it appears just above the dock.
const island = $('#island'), islIn = $('.isl-in', island);
let islT = 0, islCur = null;
const islOn = () => S.cfg && S.cfg.island !== false && S.primary;
function islandBottom() {
  const hidden = shell.classList.contains('hidden');
  if (S.cfg.layout === 'notch') return hidden ? 6 : gap();
  return hidden ? gap() + 6 : gap() + shellH + 10;
}
function islandRender(o) {
  const icon = o.art ? `<img class="isl-art" src="${o.art}" alt="">` : `<span class="isl-ic${o.tone ? ' ' + o.tone : ''}">${ico(o.icon || 'bell', 15)}</span>`;
  islIn.innerHTML = `${icon}<div class="isl-t"><b class="ellip">${esc(o.title || '')}</b>${o.sub ? `<span class="ellip">${esc(o.sub)}</span>` : ''}</div>`
    + (o.bar != null ? `<i class="isl-bar"><b style="width:${Math.round(o.bar * 100)}%"></b></i><span class="isl-pct">${Math.round(o.bar * 100)}</span>` : '')
    + (o.right ? `<span class="isl-r">${esc(o.right)}</span>` : '');
  island.classList.toggle('compact', !!o.compact);
}
function islandShow(o) {
  if (!islOn() || S.mode === 'panel') return;
  islCur = o;
  island.style.bottom = islandBottom() + 'px';
  islandRender(o);
  island.classList.add('show');
  document.body.classList.toggle('isl-up', S.cfg.layout === 'notch');
  clearTimeout(islT);
  islT = setTimeout(islandHide, o.ms || 3000);
}
function islandHide() {
  islCur = null;
  const live = liveActivity();
  if (live && islOn() && S.mode !== 'panel') { islCur = live; islandRender(live); island.style.bottom = islandBottom() + 'px'; return; }
  island.classList.remove('show');
  document.body.classList.remove('isl-up');
}
// long-running activity shown small while nothing else is (the timer)
function liveActivity() {
  const T = S.timer;
  if (!(T.mode === 'timer' && T.running)) return null;
  const l = Math.ceil(T.left);
  return { live: true, compact: true, icon: 'clock', tone: 'orange', title: `${l >= 3600 ? Math.floor(l / 3600) + ':' + pad(Math.floor((l % 3600) / 60)) : pad(Math.floor(l / 60))}:${pad(l % 60)}`, bar: T.total ? 1 - T.left / T.total : null };
}
setInterval(() => {
  if (!islOn()) return;
  if (S.mode !== 'panel') peekOpen = false;
  if (S.mode === 'panel') { if (island.classList.contains('show')) { island.classList.remove('show'); document.body.classList.remove('isl-up'); } return; }
  if (!islCur || islCur.live) islandHide(); // keeps the timer up to date, or puts it away
  else island.style.bottom = islandBottom() + 'px';
}, 500);

// volume (keys, wheel, any app): replaces Windows' own pop-up
api.on('island:volume', (v) => {
  S.vol = v.vol; S.mute = v.mute;
  islandShow({ icon: v.mute || !v.vol ? 'mute' : 'vol', title: v.mute ? 'Muted' : 'Volume', bar: v.mute ? 0 : v.vol / 100, ms: 1500 });
});
// timer finished
let timerWas = false;
setInterval(() => {
  const T = S.timer, run = T.mode === 'timer' && T.running;
  if (timerWas && !run && T.left <= 0) islandShow({ icon: 'clock', tone: 'orange', title: 'Time is up!', sub: 'Timer', ms: 6000 });
  timerWas = run;
}, 250);
// calendar events 5 minutes before, and reminders when they're due
const announced = new Set();
setInterval(() => {
  if (!islOn()) return;
  const now = Date.now();
  for (const e of S.events || []) {
    const s = +e.start, k = e.title + s;
    if (e.allDay || announced.has(k) || s <= now || s - now > 5 * 60000) continue;
    announced.add(k);
    const d = new Date(s);
    islandShow({ icon: 'calendar', tone: 'red', title: e.title, sub: `In ${Math.max(1, Math.round((s - now) / 60000))} min · ${pad(d.getHours())}:${pad(d.getMinutes())}`, ms: 8000 });
  }
  for (const r of S.cfg.reminders || []) {
    const k = 'r' + r.id;
    if (r.done || announced.has(k) || r.at > now || now - r.at > 60000) continue;
    announced.add(k);
    islandShow({ icon: 'bell', tone: 'orange', title: r.text, sub: 'Reminder', ms: 8000 });
  }
}, 15000);
// Bluetooth devices: connected, battery low
let btSeen = null;
const btLow = new Set();
async function pollBt() {
  if (!islOn()) return;
  const list = await api.helper('btbattery').catch(() => null);
  if (!Array.isArray(list)) return;
  const names = new Set(list.map((b) => b.name));
  if (btSeen) for (const b of list) if (!btSeen.has(b.name)) islandShow({ icon: 'headphones', tone: 'blue', title: b.name, sub: 'Connected', right: b.pct != null ? b.pct + '%' : '', ms: 4000 });
  for (const b of list) {
    if (b.pct != null && b.pct <= 15 && !btLow.has(b.name)) { btLow.add(b.name); if (btSeen) islandShow({ icon: 'battery', tone: 'red', title: b.name, sub: 'Battery low', right: b.pct + '%', ms: 6000 }); }
    if (b.pct > 25) btLow.delete(b.name);
  }
  btSeen = names;
}
setInterval(pollBt, 45000);
setTimeout(pollBt, 4000);
// new track (the notch already shows it, so only in Floating mode)
let lastTrack = null;
api.on('media', (m) => {
  const k = m ? m.title + '|' + m.artist : null;
  if (lastTrack !== null && k && k !== lastTrack && S.cfg.layout !== 'notch') {
    islandShow({ art: m.thumb || '', icon: 'music', tone: 'pink', title: m.title, sub: m.artist || prettyApp(m.app), ms: 3500 });
  }
  lastTrack = k || '';
  meterCheck();
});

// ================================================================ attention, badges, progress on the dock icons
S.attn = new Set(); S.prog = new Map(); S.seen = {};
const started = Date.now();
api.on('attention', (list) => { S.attn = new Set(list || []); updateDock(); });
api.on('progress', (list) => { S.prog = new Map((list || []).map((p) => [p.hwnd, p])); updateDock(); });
S.ovl = new Map();
api.on('overlays', (list) => { S.ovl = new Map((list || []).map((o) => [o.hwnd, o.icon])); updateDock(); });
const stem = (p) => base(p).replace(/\.(exe|lnk)$/, '');
function unreadFor(it) {
  const st = stem(it.wins[0]?.exe || it.path), nm = (it.name || '').toLowerCase().replace(/\s+/g, '');
  if (it.wins.some((w) => w.active)) S.seen[it.key] = Date.now(); // opening the app clears its badge
  const since = Math.max(started, S.seen[it.key] || 0);
  return (S.notifs || []).filter((n) => {
    if (n.time <= since) return false;
    const id = String(n.appId || '').toLowerCase();
    return (st.length > 2 && id.includes(st)) || (nm.length > 2 && id.replace(/\s+/g, '').includes(nm));
  }).length;
}
// called by updateDock for every icon
function decorateApp(a, it) {
  const attn = it.wins.some((w) => S.attn.has(w.hwnd));
  a.classList.toggle('attn', attn);
  // the app's own badge (Discord's unread count…) wins over the one counted from notifications
  const ov = it.wins.map((w) => S.ovl.get(w.hwnd)).find(Boolean);
  let oi = $('.badge-i', a);
  if (ov && !oi) oi = a.appendChild(el('<img class="badge-i" alt="">'));
  if (oi) { if (ov) { if (oi.getAttribute('src') !== ov) oi.src = ov; } else oi.remove(); }
  const n = ov ? 0 : unreadFor(it);
  let b = $('.badge-n', a);
  if (n && !b) b = a.appendChild(el('<span class="badge-n"></span>'));
  if (b) { if (n) b.textContent = n > 99 ? '99+' : n; else b.remove(); }
  const p = it.wins.map((w) => S.prog.get(w.hwnd)).find(Boolean);
  let bar = $('.prg', a);
  if (p && !bar) bar = a.appendChild(el('<i class="prg"><b></b></i>'));
  if (bar) {
    if (!p) bar.remove();
    else {
      bar.className = 'prg ' + ({ 1: 'busy', 4: 'err', 8: 'paused' }[p.state] || '');
      bar.firstChild.style.width = (p.state === 1 ? 100 : Math.max(3, p.value / 10)) + '%';
    }
  }
}

// ================================================================ icon styles
// Themed (like Pixel's): two tones of the accent on a round/square plate. Glyph and Outline (like Niagara Launcher):
// a white symbol, or just its outline, with no plate (black on Light glass). Apple (like macOS): every icon on the same
// squircle tile, the icons that already are a tile fill it.
// The symbol comes from the icon itself: its light parts become holes, its dark/colored parts the shape.
const themed = new Map();
const ICON_STYLES = ['themed', 'glyph', 'outline', 'apple'];
const iconStyled = () => ICON_STYLES.includes(S.cfg?.iconTheme);
function accentHsl() {
  const c = document.createElement('canvas').getContext('2d');
  c.fillStyle = getComputedStyle(document.documentElement).getPropertyValue('--accent').trim() || '#0a84ff';
  const m = c.fillStyle.match(/^#(..)(..)(..)$/), [r, g, b] = m ? m.slice(1).map((x) => parseInt(x, 16)) : [10, 132, 255];
  return rgb2hsl(r, g, b);
}
function iconThemeKey() {
  if (!iconStyled()) return '';
  const mode = S.cfg.iconTheme;
  return `|${mode}|${mode === 'themed' ? Math.round(accentHsl()[0]) : ''}|${S.cfg.theme === 'glasslight' ? 'light' : 'dark'}|${S.cfg.corners === 'square' ? 'square' : 'round'}`;
}
const shownIcon = (src) => (src && iconStyled() && themed.get(src + iconThemeKey())) || src;
async function themeIcons(srcs) {
  const key = iconThemeKey();
  await Promise.all([...new Set(srcs.filter(Boolean))].filter((s) => !themed.has(s + key)).map((s) => themeOne(s, key).then((u) => themed.set(s + key, u)).catch(() => themed.set(s + key, s))));
}
// the icon's shape as an alpha mask (0..255), size G: the icon's silhouette, with its minority contrasting parts
// cut out as holes (Spotify: green disc, waves cut out; Discord: blue plate, controller cut out)
function iconMask(img, G) {
  const s = document.createElement('canvas'); s.width = s.height = G;
  const sx = s.getContext('2d', { willReadFrequently: true }); sx.drawImage(img, 0, 0, G, G);
  const d = sx.getImageData(0, 0, G, G).data, m = new Uint8ClampedArray(G * G);
  const lum = (i) => (0.2126 * d[i] + 0.7152 * d[i + 1] + 0.0722 * d[i + 2]) / 255;
  // Otsu threshold on the luminance of the opaque pixels
  const hist = new Array(64).fill(0); let n = 0;
  for (let i = 0; i < d.length; i += 4) if (d[i + 3] > 128) { hist[Math.min(63, Math.floor(lum(i) * 64))]++; n++; }
  let best = 0, th = 32, sumAll = 0;
  for (let k = 0; k < 64; k++) sumAll += k * hist[k];
  for (let k = 0, wB = 0, sB = 0; k < 64; k++) {
    wB += hist[k]; if (!wB || wB === n) continue;
    sB += k * hist[k];
    const mB = sB / wB, mF = (sumAll - sB) / (n - wB), v = wB * (n - wB) * (mB - mF) ** 2;
    if (v > best) { best = v; th = k + 0.5; }
  }
  let dark = 0, dSum = 0, lSum = 0;
  for (let k = 0; k < 64; k++) { if (k < th) { dark += hist[k]; dSum += k * hist[k]; } else lSum += k * hist[k]; }
  const light = n - dark, gap = light && dark ? (lSum / light - dSum / dark) / 64 : 0;
  const t0 = th / 64, holesAreLight = dark >= light; // the smaller group is the detail
  for (let i = 0, j = 0; i < d.length; i += 4, j++) {
    let keep = 1;
    if (gap > 0.18) { const u = (lum(i) - t0) / 0.06; keep = holesAreLight ? 1 - Math.min(1, Math.max(0, u + 0.5)) : Math.min(1, Math.max(0, u + 0.5)); }
    m[j] = d[i + 3] * keep;
  }
  return m;
}
function erode(m, G, r) {
  const o = new Uint8ClampedArray(G * G);
  for (let y = 0; y < G; y++) for (let x = 0; x < G; x++) {
    let v = 255;
    for (let dy = -r; dy <= r && v; dy++) for (let dx = -r; dx <= r; dx++) {
      if (dx * dx + dy * dy > r * r) continue;
      const xx = x + dx, yy = y + dy;
      const a = xx < 0 || yy < 0 || xx >= G || yy >= G ? 0 : m[yy * G + xx];
      if (a < v) v = a;
    }
    o[y * G + x] = v;
  }
  return o;
}
function themeOne(src, key) {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => {
      const [, mode, , tone, shape] = key.split('|'), N = 96, light = tone === 'light';
      if (mode === 'apple') return resolve(appleTile(img, N));
      const G = mode === 'themed' ? 58 : 82, o = (N - G) / 2;
      let m = iconMask(img, G);
      if (mode === 'outline') { const e = erode(m, G, 4); m = m.map((v, i) => Math.max(0, v - e[i])); }
      const [h] = accentHsl();
      const [ir, ig, ib] = mode === 'themed' ? hsl2rgb(...(light ? [h, 55, 28] : [h, 85, 82])) : light ? [20, 20, 24] : [255, 255, 255];
      const s = document.createElement('canvas'); s.width = s.height = G;
      const sx = s.getContext('2d'), px = sx.createImageData(G, G);
      for (let j = 0; j < m.length; j++) { px.data[j * 4] = ir; px.data[j * 4 + 1] = ig; px.data[j * 4 + 2] = ib; px.data[j * 4 + 3] = m[j]; }
      sx.putImageData(px, 0, 0);
      const c = document.createElement('canvas'); c.width = c.height = N;
      const x = c.getContext('2d');
      if (mode === 'themed') {
        x.fillStyle = light ? `hsl(${h}, 62%, 88%)` : `hsl(${h}, 32%, 21%)`; x.beginPath();
        if (shape === 'square') x.roundRect(2, 2, N - 4, N - 4, 10); else x.arc(N / 2, N / 2, N / 2 - 2, 0, Math.PI * 2);
        x.fill();
      }
      x.drawImage(s, o, o);
      resolve(c.toDataURL('image/png'));
    };
    img.onerror = reject;
    img.src = src;
  });
}
// macOS's squircle: a superellipse, rounder than a rounded square
function squircle(x, cx, cy, r) {
  x.beginPath();
  for (let i = 0; i <= 96; i++) {
    const t = (i / 96) * Math.PI * 2, c = Math.cos(t), s = Math.sin(t);
    const px = cx + r * Math.sign(c) * Math.abs(c) ** 0.4, py = cy + r * Math.sign(s) * Math.abs(s) ** 0.4;
    i ? x.lineTo(px, py) : x.moveTo(px, py);
  }
  x.closePath();
}
function appleTile(img, N) {
  const G = 64, s = document.createElement('canvas'); s.width = s.height = G;
  const sx = s.getContext('2d', { willReadFrequently: true }); sx.drawImage(img, 0, 0, G, G);
  const d = sx.getImageData(0, 0, G, G).data;
  // the opaque part's box, how much of it is filled, and the icon's most vivid color
  let x0 = G, y0 = G, x1 = -1, y1 = -1, best = -1, hue = 220;
  for (let y = 0; y < G; y++) for (let x = 0; x < G; x++) {
    const i = (y * G + x) * 4;
    if (d[i + 3] < 200) continue;
    if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y;
    const [h, sat, l] = rgb2hsl(d[i], d[i + 1], d[i + 2]), v = sat * (1 - Math.abs(l - 0.5) / 0.5);
    if (v > best) { best = v; hue = h; }
  }
  let filled = 0;
  for (let y = y0; y <= y1; y++) for (let x = x0; x <= x1; x++) if (d[(y * G + x) * 4 + 3] >= 200) filled++;
  const bw = x1 - x0 + 1, bh = y1 - y0 + 1, tile = x1 >= 0 && bw > G * 0.8 && bh > G * 0.8 && filled / (bw * bh) > 0.84;
  const c = document.createElement('canvas'); c.width = c.height = N;
  const x = c.getContext('2d'), r = N / 2 - 5, cx = N / 2, cy = N / 2 - 1;
  // the tile's own shadow
  x.save(); x.shadowColor = 'rgba(0,0,0,.32)'; x.shadowBlur = 5; x.shadowOffsetY = 2;
  squircle(x, cx, cy, r); x.fillStyle = '#fff'; x.fill(); x.restore();
  x.save(); squircle(x, cx, cy, r); x.clip();
  if (tile) {
    // already a tile (most Store apps): it fills the squircle
    const k = img.naturalWidth / G;
    x.drawImage(img, x0 * k, y0 * k, bw * k, bh * k, cx - r - 1, cy - r - 1, 2 * r + 2, 2 * r + 2);
  } else {
    // a free-form icon: on a white tile with a hint of its own color, like macOS does with older icons
    const g = x.createLinearGradient(0, cy - r, 0, cy + r);
    g.addColorStop(0, `hsl(${hue}, ${best > 0.1 ? 30 : 0}%, 99%)`); g.addColorStop(1, `hsl(${hue}, ${best > 0.1 ? 22 : 0}%, 89%)`);
    x.fillStyle = g; x.fillRect(0, 0, N, N);
    const k = img.naturalWidth / G, side = Math.max(bw, bh) || G, size = r * 1.36;
    const w = (bw / side) * size, h = (bh / side) * size;
    x.shadowColor = 'rgba(0,0,0,.22)'; x.shadowBlur = 3; x.shadowOffsetY = 1.5;
    if (x1 >= 0) x.drawImage(img, x0 * k, y0 * k, bw * k, bh * k, cx - w / 2, cy - h / 2, w, h);
  }
  x.restore();
  // a thin light edge on top, as on macOS
  x.save(); squircle(x, cx, cy, r - 0.5); x.strokeStyle = 'rgba(255,255,255,.35)'; x.lineWidth = 1; x.stroke(); x.restore();
  return c.toDataURL('image/png');
}
function hsl2rgb(h, s, l) {
  s /= 100; l /= 100;
  const k = (n) => (n + h / 30) % 12, a = s * Math.min(l, 1 - l);
  return [0, 8, 4].map((n) => Math.round(255 * (l - a * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1)))));
}
// the accent can change (wallpaper): redraw the icons
let themeKeySeen = '';
setInterval(() => { const k = iconThemeKey(); if (k !== themeKeySeen) { themeKeySeen = k; updateDock(); renderStacks(); } }, 3000);

// ================================================================ Stacks: folders in the dock
const stackIcons = new Map();
async function renderStacks() {
  const list = S.cfg.stacks || [];
  for (const p of list) if (!stackIcons.has(p)) stackIcons.set(p, await api.fileIcon(p).catch(() => ''));
  if (iconStyled()) await themeIcons([...stackIcons.values()]);
  for (const box of [$('#stacks'), $('#panelStacks')]) {
    box.innerHTML = '';
    box.hidden = !list.length;
    for (const p of list) {
      const ic = shownIcon(stackIcons.get(p));
      const s = el(`<div class="app stack">${ic ? `<img src="${ic}" alt="">` : `<div class="ph">${ico('folder', 18)}</div>`}</div>`);
      s.onclick = () => openStack(s, p);
      s.oncontextmenu = (e) => { e.preventDefault(); openStack(s, p); };
      box.appendChild(s);
    }
  }
  fit();
}
async function openStack(s, p) {
  const items = await api.stackList(p);
  const icons = await Promise.all(items.map((f) => api.fileIcon(f.path).catch(() => '')));
  api.popShow('stack', { name: p.split('\\').pop(), path: p, items: items.map((f, i) => ({ name: f.name, path: f.path, icon: icons[i] || '' })) }, anchorOf(s), false);
}
let stacksSig = '';
api.on('cfg', (c) => { const sig = (c.stacks || []).join('|'); if (sig !== stacksSig) { stacksSig = sig; renderStacks(); } }); // removed from the Stack popup
// files dropped on the dock: folders become Stacks, programs are pinned
async function dropOnDock(paths) {
  const dirs = [];
  for (const p of paths) if (await api.isDir(p)) dirs.push(p);
  const add = dirs.filter((d) => !(S.cfg.stacks || []).includes(d));
  if (add.length) await saveCfg({ stacks: [...(S.cfg.stacks || []), ...add] }).then(renderStacks);
  addApps(paths.filter((p) => !dirs.includes(p)));
}
async function addStackFolder() {
  api.hold('input', true);
  const dir = await api.pickFolder();
  api.hold('input', false);
  if (dir) dropOnDock([dir]);
}

// ================================================================ audio visualizer in the notch
let meterOn = false;
function meterCheck() {
  const want = !!(S.primary && S.media?.playing && S.cfg.layout === 'notch' && S.mode === 'bar' && !shell.classList.contains('hidden'));
  if (want === meterOn) return;
  meterOn = want;
  api.helper('meter', { on: want }).catch(() => {});
  $('.pill').classList.toggle('live', want);
  if (!want) $$('.pill .bars i').forEach((b) => { b.style.height = ''; });
}
setInterval(meterCheck, 1000);
const lv = [0, 0, 0, 0];
api.on('peak', (p) => {
  if (!meterOn) return;
  const t = performance.now() / 1000, bars = $$('.pill .bars i');
  bars.forEach((b, i) => {
    const target = Math.min(1, p * 1.6 * (0.55 + 0.45 * Math.abs(Math.sin(t * (2.1 + i * 1.3) + i))));
    lv[i] = target > lv[i] ? target : lv[i] * 0.78 + target * 0.22; // fast attack, slow release
    b.style.height = Math.round(18 + lv[i] * 82) + '%';
  });
});

// ================================================================ Quick Look in the Shelf (Space)
let peekPath = '', peekOpen = false;
async function quickLook(p, node) {
  if (peekOpen && peekPath === p) { closeLook(); return; }
  const info = await api.filePeek(p);
  if (!info) return;
  peekOpen = true; peekPath = p;
  api.popShow('peek', { ...info, name: p.split('\\').pop(), path: p, icon: await api.fileIcon(p).catch(() => '') }, anchorOf(node), false);
}
function closeLook() { if (!peekOpen) return; peekOpen = false; peekPath = ''; api.popHide(); }
document.addEventListener('keydown', (e) => {
  if (S.mode !== 'panel' || S.tab !== 'shelf') return;
  if (e.key === 'Escape' && peekOpen) { e.stopImmediatePropagation(); closeLook(); return; }
  if (e.key !== ' ' || e.target.tagName === 'INPUT') return;
  const it = $('.shelf .sitem:hover') || $('.shelf .sitem.sel');
  if (!it) return;
  e.preventDefault();
  quickLook(it.dataset.path, it);
}, true);

// first render once app.js has loaded the settings
(function start() { if (S.cfg && S.primary != null) { stacksSig = (S.cfg.stacks || []).join('|'); renderStacks(); } else setTimeout(start, 100); })();
