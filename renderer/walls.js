// Wallpapers, and the accent colour taken from them
'use strict';

// ================================================================ wallpapers
const filteredWalls = () => S.walls.filter((w) => w.name.toLowerCase().includes(S.wallFilter));
// the list comes from the last Refresh (see wall:scan): opening the tab doesn't touch the folder
async function loadWalls() {
  const [index, cur] = await Promise.all([api.wallIndex(), api.helper('wallget').catch(() => '')]);
  S.walls = index.items || [];
  S.wallIndexed = !!index.items;
  S.wallCur = cur || '';
  wallDir();
  renderWalls(true);
  wallToCurrent();
}
const wallInUse = (w) => w.path.toLowerCase() === S.wallCur.toLowerCase();
// a grid that scrolls down or sideways, as chosen above it
function wallDir() {
  const v = S.cfg.wallScroll || 'vertical';
  $('.wgrid').classList.toggle('across', v === 'horizontal');
  $$('[data-wdir] button').forEach((b) => b.classList.toggle('on', b.dataset.v === v));
}
function wallToCurrent() { $('.wgrid .cur')?.scrollIntoView({ block: 'center', inline: 'center' }); }
function renderWalls(rebuild) {
  const list = filteredWalls(), grid = $('.wgrid');
  if (rebuild || grid.dataset.f !== S.wallFilter) {
    grid.dataset.f = S.wallFilter;
    grid.innerHTML = list.length ? '' : `<div class="empty">${S.walls.length ? 'No results' : S.wallIndexed ? 'No images in this folder' : 'Press Refresh to read the folder'}</div>`;
    for (const w of list) {
      const d = el(`<button class="wall" aria-label="${esc(w.name.replace(/\.\w+$/, ''))}"><img decoding="async" draggable="false" src="${esc(w.thumb)}" alt=""><span class="ok">${ico('check', 14)}</span></button>`);
      d._w = w; grid.appendChild(d);
    }
    if (!rebuild) grid.scrollTo(0, 0);
  }
  $$('.wall', grid).forEach((d) => d.classList.toggle('cur', wallInUse(d._w)));
  $('[data-wcount]').textContent = list.length ? `${list.length} wallpaper${list.length > 1 ? 's' : ''}` : '';
}
// one click and it's on the desktop; the dock's colours follow right away when they come from the wallpaper
function setWall(w) {
  if (!w || wallInUse(w)) return;
  const was = S.wallCur; S.wallCur = w.path; renderWalls();
  api.helper('wallset', { path: w.path }).then(() => { api.glassRefresh(); applyAccent(); }, () => { if (S.wallCur === w.path) { S.wallCur = was; renderWalls(); } });
}

async function scanWalls() {
  const b = $('[data-wscan]');
  b.disabled = true; b.classList.add('spin');
  const index = await api.wallScan().catch(() => null);
  b.disabled = false; b.classList.remove('spin');
  if (index) loadWalls(); else renderWalls();
}
api.on('wall:progress', ({ done, total }) => { const n = $('[data-wcount]'); if (n) n.textContent = `Reading ${done}/${total}…`; });

// ================================================================ accent color from the wallpaper
let accentWall = '';
async function applyAccent() {
  if (S.cfg.accent !== 'wallpaper') { accentWall = ''; localStorage.removeItem('accentBase'); localStorage.removeItem('accent'); sharedAccent(); api.accent('#2f7bff'); return; }
  const wall = await api.helper('wallget').catch(() => '');
  if (!wall || wall === accentWall) return;
  const src = await api.wallThumb(wall), d = src && await tinyPixels(src, 160).catch(() => null);
  if (!d) return; // not readable right now: tried again at the next round
  accentWall = wall;
  const c = wallColour(d), col = oklch2hex(0.64, c.c, c.h);
  // a very dark wallpaper gets darker surfaces: black when it has no colour either, as OLED themes do
  const base = c.light < 0.3 ? (0.14 * Math.min(1, c.c / 0.05)).toFixed(3) : '';
  localStorage.setItem('accentBase', base); localStorage.setItem('accent', col); sharedAccent(); api.accent(col);
}
// the wallpaper's colour, as the eye weighs it: how much of the picture a hue covers and how strong it is there (OKLCH).
// Few or faint coloured pixels give a faint colour; next to none, a plain grey
function wallColour(d) {
  const lin = (v) => ((v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4), n = d.length / 4;
  const hue = Array.from({ length: 36 }, () => [0, 0, 0, 0]); // for each 10° of hue: weight, its direction (a, b), chroma
  let light = 0, lit = 0;
  for (let i = 0; i < d.length; i += 4) {
    const r = lin(d[i]), g = lin(d[i + 1]), b = lin(d[i + 2]);
    const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b), m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b), s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
    const A = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, B = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s, C = Math.hypot(A, B);
    // black has no say: a picture on a black background would always come out grey
    const L = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, seen = Math.min(1, Math.max(0, (L - 0.12) / 0.2));
    light += L; lit += seen;
    const w = (C - 0.015) * seen; // below 0.015 it reads as grey
    if (w <= 0) continue;
    const q = hue[Math.floor(((Math.atan2(B, A) / Math.PI * 180 + 360) % 360) / 10) % 36];
    q[0] += w; q[1] += w * A / C; q[2] += w * B / C; q[3] += w * C;
  }
  let best = [0, 0, 0, 0]; // the strongest 50° of hue
  for (let k = 0; k < 36; k++) { const t = [0, 0, 0, 0]; for (let j = -2; j <= 2; j++) hue[(k + j + 36) % 36].forEach((v, x) => { t[x] += v; }); if (t[0] > best[0]) best = t; }
  // next to no colour in what is lit: a plain grey
  const amount = best[0] / Math.max(lit, n * 0.01), known = Math.min(1, Math.max(0, (amount - 0.0011) / 0.0011));
  return { h: (Math.atan2(best[2], best[1]) / Math.PI * 180 + 360) % 360, c: best[0] ? Math.min(0.16, Math.max(0.075, best[3] / best[0] * 1.15)) * known : 0, light: light / n, amount };
}

function oklch2hex(l, c, h) {
  for (; ; c = c < 0.004 ? 0 : c * 0.95) { // less chroma until the screen can show it
    const a = c * Math.cos(h * Math.PI / 180), b = c * Math.sin(h * Math.PI / 180);
    const L = (l + 0.3963377774 * a + 0.2158037573 * b) ** 3, M = (l - 0.1055613458 * a - 0.0638541728 * b) ** 3, S = (l - 0.0894841775 * a - 1.291485548 * b) ** 3;
    const v = [4.0767416621 * L - 3.3077115913 * M + 0.2309699292 * S, -1.2684380046 * L + 2.6097574011 * M - 0.3413193965 * S, -0.0041960863 * L - 0.7034186147 * M + 1.707614701 * S];
    if (c && v.some((x) => x < -0.0005 || x > 1.0005)) continue;
    return '#' + v.map((x) => { x = Math.min(1, Math.max(0, x)); return Math.round(255 * (x <= 0.0031308 ? 12.92 * x : 1.055 * x ** (1 / 2.4) - 0.055)).toString(16).padStart(2, '0'); }).join('');
  }
}
function rgb2hsl(r, g, b) {
  r /= 255; g /= 255; b /= 255;
  const mx = Math.max(r, g, b), mn = Math.min(r, g, b), l = (mx + mn) / 2;
  if (mx === mn) return [0, 0, l];
  const dd = mx - mn, sat = l > 0.5 ? dd / (2 - mx - mn) : dd / (mx + mn);
  const h = mx === r ? (g - b) / dd + (g < b ? 6 : 0) : mx === g ? (b - r) / dd + 2 : (r - g) / dd + 4;
  return [h * 60, sat, l];
}
