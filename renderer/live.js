// Live features of the dock: the Dynamic Island, icons that ask for attention, unread badges,
// progress bars, Stacks (folders in the dock) and the audio visualizer.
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
let islShape = '';
function islandRender(o) {
  // same kind of content as now (volume steps, the timer): only the values change, so the bar glides instead of jumping
  const shape = [o.art, o.icon, o.tone, !!o.sub, o.bar != null, !!o.right, !!o.compact].join('|');
  if (shape === islShape && island.classList.contains('show')) {
    $('.isl-t b', islIn).textContent = o.title || '';
    const pic = $('.isl-art', islIn); if (pic && pic.src !== o.art) pic.src = o.art;
    if (o.sub) $('.isl-t span', islIn).textContent = o.sub;
    if (o.bar != null) { $('.isl-bar b', islIn).style.width = Math.round(o.bar * 100) + '%'; $('.isl-pct', islIn).textContent = Math.round(o.bar * 100); }
    if (o.right) $('.isl-r', islIn).textContent = o.right;
    return;
  }
  islShape = shape;
  const icon = o.art ? `<img class="isl-art" src="${o.art}" alt="">` : `<span class="isl-ic${o.tone ? ' ' + o.tone : ''}">${ico(o.icon || 'bell', 18)}</span>`;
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
  return { live: true, compact: true, icon: 'clock', tone: 'orange', title: fmtClock(l), bar: T.total ? 1 - T.left / T.total : null };
}
setInterval(() => {
  if (!islOn()) return;
  if (S.mode === 'panel') { if (island.classList.contains('show')) { island.classList.remove('show'); document.body.classList.remove('isl-up'); } return; }
  if (!islCur || islCur.live) islandHide(); // keeps the timer up to date, or puts it away
  else island.style.bottom = islandBottom() + 'px';
}, 500);

// volume (keys, wheel, any app): replaces Windows' own pop-up
api.on('island:volume', (v) => {
  if (!(performance.now() - touched.vol < 300)) { S.vol = v.vol; S.mute = v.mute; } // not while the slider or the wheel is moving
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
  for (const e of S.events) {
    const s = +e.start, k = e.title + s;
    if (e.allDay || announced.has(k) || s <= now || s - now > 5 * 60000) continue;
    announced.add(k);
    const d = new Date(s);
    islandShow({ icon: 'calendar', tone: 'red', title: e.title, sub: `In ${Math.max(1, Math.round((s - now) / 60000))} min · ${pad(d.getHours())}:${pad(d.getMinutes())}`, ms: 8000 });
  }
  for (const r of S.cfg.reminders) {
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
    islandShow({ track: k, art: m.thumb || '', icon: 'music', tone: 'pink', title: m.title, sub: m.artist || prettyApp(m.app), ms: 3500 });
  } else if (k && islCur?.track === k && islCur.art !== (m.thumb || '')) { islCur.art = m.thumb || ''; islandRender(islCur); } // the cover came after the title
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
// Every icon, whatever its style, is prepared once at the exact size it is shown (see "sharp app icons" in common.js).
// Themed (like Pixel's): two tones of the accent on a round/square plate. Glyph and Outline (like Niagara Launcher):
// a white symbol, or just its outline, with no plate (black on Light glass).
// The symbol comes from the icon itself, and is drawn at 256 px before being shrunk, so its contour stays smooth.
const ICON_STYLES = ['themed', 'glyph', 'outline'];
const iconStyled = () => ICON_STYLES.includes(S.cfg?.iconTheme);
function accentHsl() {
  const c = document.createElement('canvas').getContext('2d');
  c.fillStyle = getComputedStyle(document.documentElement).getPropertyValue('--accent').trim() || '#0a84ff';
  const m = c.fillStyle.match(/^#(..)(..)(..)$/), [r, g, b] = m ? m.slice(1).map((x) => parseInt(x, 16)) : [10, 132, 255];
  const [h, s] = rgb2hsl(r, g, b), lo = Math.min(r, g, b), hi = Math.max(r, g, b);
  return [h, Math.min(1, s / 0.36 * Math.min(1, (hi - lo) / 60))]; // and how strong it is: 0 for a grey
}
function iconThemeKey() {
  if (!iconStyled()) return '';
  const mode = S.cfg.iconTheme;
  return `|${mode}|${mode === 'themed' ? accentHsl().map((v) => +v.toFixed(1)).join() : ''}|${S.cfg.theme === 'glasslight' ? 'light' : 'dark'}|${S.cfg.corners === 'square' ? 'square' : 'round'}`;
}
const iconSig = () => devicePixelRatio + iconThemeKey();
const srcIds = new Map(), sized = new Map();
const srcId = (src) => srcIds.get(src) || (srcIds.set(src, srcIds.size + 1), srcIds.size);
const sizedKey = (src, css, sig = iconSig()) => `${srcId(src)}|${css}|${sig}`;
const iconAt = (src, css) => (src && sized.get(sizedKey(src, css))) || src;
async function prepIcons(srcs, sizes) {
  const sig = iconSig(), key = iconThemeKey();
  if (sized.size > 1500) sized.clear();
  await Promise.all([...new Set(srcs.filter(Boolean))].map(async (s) => {
    const miss = sizes.filter((z) => !sized.has(sizedKey(s, z, sig)));
    if (!miss.length) return;
    try {
      let im = await pixelsOf(s);
      if (key) im = themeOne(im, key);
      for (const z of miss) sized.set(sizedKey(s, z, sig), resample(im, Math.round(z * devicePixelRatio)));
    } catch { for (const z of miss) sized.set(sizedKey(s, z, sig), s); }
  }));
}
// dock icons: one bitmap for the icon at rest, one for the top of the hover wave
const DOCK_ICON = 30;
const dockSizes = () => [DOCK_ICON, Math.round(DOCK_ICON * devicePixelRatio) * (1 + MAG) / devicePixelRatio];
const picHTML = (src) => { const [a, b] = dockSizes(); return `<span class="pic"><img class="lo" src="${iconAt(src, a)}" alt="" decoding="sync"><img class="hi" src="${iconAt(src, b)}" alt="" decoding="sync"></span>`; };

const canvas = (n) => { const c = document.createElement('canvas'); c.width = c.height = n; const x = c.getContext('2d', { willReadFrequently: true }); x.imageSmoothingQuality = 'high'; return [c, x]; };
// the icon's symbol as a canvas (white, with alpha) and the box it fills. Two kinds of icons: a plate with a sign on it (Discord,
// After Effects), where the sign is the symbol; anything else, whose silhouette is the symbol, with its contrasting parts cut out.
function iconSymbol(im) {
  const G = 192, [src, x0] = canvas(Math.max(im.width, im.height)), [c, x] = canvas(G);
  x0.putImageData(im, 0, 0); x.drawImage(src, 0, 0, G, G);
  const px = x.getImageData(0, 0, G, G), d = px.data;
  const lum = (i) => (0.2126 * d[i] + 0.7152 * d[i + 1] + 0.0722 * d[i + 2]) / 255;
  // Otsu threshold on the luminance of the opaque pixels
  const hist = new Array(64).fill(0); let n = 0;
  const box = [G, G, -1, -1], grow = (b, j) => { const a = j % G, y = (j / G) | 0; if (a < b[0]) b[0] = a; if (y < b[1]) b[1] = y; if (a > b[2]) b[2] = a; if (y > b[3]) b[3] = y; };
  for (let i = 0; i < d.length; i += 4) if (d[i + 3] > 128) { hist[Math.min(63, Math.floor(lum(i) * 64))]++; n++; grow(box, i / 4); }
  if (!n) throw new Error('empty icon');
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
  const light = n - dark, gap = light && dark ? (lSum / light - dSum / dark) / 64 : 0, minor = Math.min(light, dark) / n;
  const t0 = th / 64, minorIsLight = dark >= light; // the smaller group is the detail
  const detail = (i) => { const u = Math.min(1, Math.max(0, (lum(i) - t0) / 0.03 + 0.5)); return minorIsLight ? u : 1 - u; };
  // a plate: a compact shape with a sign that stays away from its border
  const bw = box[2] - box[0] + 1, bh = box[3] - box[1] + 1, inner = [G, G, -1, -1];
  let edge = 0, tot = 0;
  if (gap > 0.18 && minor > 0.05 && n / (bw * bh) > 0.7) {
    const mx = bw * 0.1, my = bh * 0.1;
    for (let j = 0, i = 0; j < G * G; j++, i += 4) {
      if (d[i + 3] < 128 || detail(i) < 0.5) continue;
      const a = j % G, y = (j / G) | 0; tot++; grow(inner, j);
      if (a < box[0] + mx || a > box[2] - mx || y < box[1] + my || y > box[3] - my) edge++;
    }
  }
  const sign = tot > 0 && edge / tot < 0.02;
  for (let i = 0; i < d.length; i += 4) {
    const k = sign ? detail(i) : gap > 0.18 ? 1 - detail(i) : 1;
    d[i] = d[i + 1] = d[i + 2] = 255; d[i + 3] *= k;
  }
  dropSpecks(d, G);
  x.putImageData(px, 0, 0);
  return { c, box: sign ? inner : box, sign };
}
// crumbs left by gradients and thin highlights: pieces too small to be part of the symbol, and pinholes in it
function dropSpecks(d, G) {
  const seen = new Uint8Array(G * G), min = G * G * 0.003;
  for (let s = 0; s < G * G; s++) {
    if (seen[s]) continue;
    const on = d[s * 4 + 3] > 100, part = [s]; seen[s] = 1;
    for (let h = 0; h < part.length; h++) {
      const j = part[h], x = j % G;
      for (const q of [x ? j - 1 : -1, x < G - 1 ? j + 1 : -1, j - G, j + G]) if (q >= 0 && q < G * G && !seen[q] && (d[q * 4 + 3] > 100) === on) { seen[q] = 1; part.push(q); }
    }
    if (part.length < min) for (const j of part) d[j * 4 + 3] = on ? 0 : 255;
  }
}
// distance of every inside pixel from the shape's border (exact, in two passes)
function insideDistance(al, N) {
  const INF = 1e9, g = new Float32Array(N * N), out = new Float32Array(N * N), v = new Int32Array(N), z = new Float32Array(N + 1);
  for (let x = 0; x < N; x++) {
    let k = INF; for (let y = 0; y < N; y++) { k = al[(y * N + x) * 4 + 3] > 128 ? k + 1 : 0; g[y * N + x] = Math.min(k, y + 1); }
    k = INF; for (let y = N - 1; y >= 0; y--) { k = al[(y * N + x) * 4 + 3] > 128 ? k + 1 : 0; g[y * N + x] = Math.min(g[y * N + x], k, N - y); }
  }
  for (let y = 0; y < N; y++) {
    const f = (q) => g[y * N + q] ** 2; let k = 0; v[0] = 0; z[0] = -INF; z[1] = INF;
    for (let q = 1; q < N; q++) {
      let s; do { s = (f(q) + q * q - f(v[k]) - v[k] * v[k]) / (2 * q - 2 * v[k]); } while (s <= z[k] && --k >= 0);
      v[++k] = q; z[k] = s; z[k + 1] = INF;
    }
    for (let q = 0, i = 0; q < N; q++) { while (z[i + 1] < q) i++; out[y * N + q] = Math.sqrt((q - v[i]) ** 2 + f(v[i])); }
  }
  return out;
}
function themeOne(im, key) { // ImageData → ImageData, 256×256
  const [, mode, , tone, shape] = key.split('|'), N = 256, light = tone === 'light', [h, q] = accentHsl();
  const { c, box, sign } = iconSymbol(im), bw = box[2] - box[0] + 1, bh = box[3] - box[1] + 1;
  const G = mode === 'themed' ? (sign ? 146 : 156) : 224, k = G / Math.max(bw, bh);
  const [s, sx] = canvas(N);
  sx.drawImage(c, box[0], box[1], bw, bh, (N - bw * k) / 2, (N - bh * k) / 2, bw * k, bh * k);
  const px = sx.getImageData(0, 0, N, N), d = px.data;
  if (mode === 'outline') { const dist = insideDistance(d, N), r = 10; for (let j = 0; j < N * N; j++) d[j * 4 + 3] *= Math.min(1, Math.max(0, r - dist[j] + 0.5)); }
  const [ir, ig, ib] = mode === 'themed' ? hsl2rgb(...(light ? [h, 55 * q, 28] : [h, 88 * q, 84])) : light ? [20, 20, 24] : [255, 255, 255];
  for (let i = 0; i < d.length; i += 4) { d[i] = ir; d[i + 1] = ig; d[i + 2] = ib; }
  sx.putImageData(px, 0, 0);
  const [, x] = canvas(N);
  if (mode === 'themed') {
    x.fillStyle = light ? `hsl(${h}, ${62 * q}%, 88%)` : `hsl(${h}, ${34 * q}%, 22%)`; x.beginPath();
    if (shape === 'square') x.roundRect(0, 0, N, N, 26); else x.arc(N / 2, N / 2, N / 2, 0, Math.PI * 2);
    x.fill();
  }
  x.drawImage(s, 0, 0);
  return x.getImageData(0, 0, N, N);
}
function hsl2rgb(h, s, l) {
  s /= 100; l /= 100;
  const k = (n) => (n + h / 30) % 12, a = s * Math.min(l, 1 - l);
  return [0, 8, 4].map((n) => Math.round(255 * (l - a * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1)))));
}
// the accent can change (wallpaper): redraw the icons
let themeKeySeen = '';
setInterval(() => { if (!S.cfg) return; const k = iconSig(); if (k !== themeKeySeen) { themeKeySeen = k; updateDock(); renderStacks(); } }, 3000);

// ================================================================ Stacks: folders in the dock
// One click shows a folder's latest files (pictures and videos as real thumbnails); files drag out of it into any app,
// and files dropped on a Stack are copied into its folder.
const stackIcons = new Map(), fileIcons = new Map();
async function renderStacks() {
  const list = S.cfg.stacks;
  for (const p of list) if (!stackIcons.get(p)) stackIcons.set(p, await api.fileIcon(p).catch(() => ''));
  for (let k; k !== iconSig();) { k = iconSig(); await prepIcons([...stackIcons.values()], dockSizes()); }
  for (const box of [$('#stacks'), $('#panelStacks')]) {
    box.innerHTML = '';
    box.hidden = !list.length;
    for (const p of list) {
      const ic = stackIcons.get(p);
      const s = el(`<div class="app stack">${ic ? picHTML(ic) : `<div class="ph">${ico('folder', 20)}</div>`}</div>`);
      s.title = p;
      s.onclick = () => openStack(s, p);
      s.oncontextmenu = (e) => { e.preventDefault(); openStack(s, p); };
      s.ondragover = (e) => { if (!e.dataTransfer.types.includes('Files')) return; e.preventDefault(); e.stopPropagation(); s.classList.add('drop-in'); };
      s.ondragleave = () => s.classList.remove('drop-in');
      s.ondrop = async (e) => {
        if (!e.dataTransfer.types.includes('Files')) return;
        e.preventDefault(); e.stopPropagation(); s.classList.remove('drop-in');
        const files = [...e.dataTransfer.files].map((f) => api.filePath(f)).filter(Boolean);
        if (files.length && await api.stackDrop(p, files)) { popKey = ''; openStack(s, p); } // show where they landed
      };
      box.appendChild(s);
    }
  }
  fit();
}
const THUMB = /\.(png|jpe?g|gif|webp|bmp|heic|avif|mp4|mov|mkv|webm|avi|pdf)$/i;
// a file's picture: a thumbnail for pictures, videos and PDFs, its icon otherwise; kept until the file changes
async function fileImage(f) {
  const k = f.path + '|' + f.mtime;
  if (!fileIcons.has(k)) fileIcons.set(k, (THUMB.test(f.path) && await api.fileThumb(f.path).catch(() => '')) || await api.fileIcon(f.path).catch(() => '') || '');
  return fileIcons.get(k);
}
async function openStack(s, p) {
  if (popKey === 'stack:' + p) { popHide(); return; } // pressed again: closes
  popHide(); popKey = 'stack:' + p;
  const mine = popSeq, { items, total } = await api.stackList(p);
  const pics = await Promise.all(items.map(fileImage));
  if (mine !== popSeq) return; // closed, or something else opened, while reading the folder
  if (fileIcons.size > 400) fileIcons.clear();
  popShow('stack', { name: p.split('\\').pop(), path: p, total, items: items.map((f, i) => ({ name: f.name, path: f.path, icon: pics[i], thumb: THUMB.test(f.path) })) }, anchorOf(s), false, 'stack:' + p);
}
// files dropped on the dock: folders become Stacks, programs are pinned
async function dropOnDock(paths) {
  const dirs = [];
  for (const p of paths) if (await api.isDir(p)) dirs.push(p);
  const add = dirs.filter((d) => !S.cfg.stacks.includes(d));
  if (add.length) await saveCfg({ stacks: [...S.cfg.stacks, ...add] }).then(renderStacks);
  addApps(paths.filter((p) => !dirs.includes(p)));
}
async function addStackFolder() {
  const dir = await withDialog(api.pickFolder);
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
  if (!want) $$('.pill .bars i').forEach((b) => { b.style.transform = ''; });
}
setInterval(meterCheck, 1000);
const lv = [0, 0, 0, 0];
api.on('peak', (p) => {
  if (!meterOn) return;
  const t = performance.now() / 1000, bars = $$('.pill .bars i');
  bars.forEach((b, i) => {
    const target = Math.min(1, p * 1.6 * (0.55 + 0.45 * Math.abs(Math.sin(t * (2.1 + i * 1.3) + i))));
    lv[i] = target > lv[i] ? target : lv[i] * 0.78 + target * 0.22; // fast attack, slow release
    b.style.transform = `scaleY(${(0.18 + lv[i] * 0.82).toFixed(3)})`;
  });
});
