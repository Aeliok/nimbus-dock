// Shared by all Nimbus windows: utilities, icons, theme
'use strict';
const api = window.nimbus;
window.addEventListener('error', (e) => api.log(`${e.message} (${(e.filename || '').split('/').pop()}:${e.lineno})`));
window.addEventListener('unhandledrejection', (e) => api.log('promise: ' + (e.reason?.message || e.reason)));
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const el = (html) => { const t = document.createElement('template'); t.innerHTML = html.trim(); return t.content.firstElementChild; };
const esc = (s) => String(s ?? '').replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
const pad = (n) => String(n).padStart(2, '0');
const cap = (s) => (s ? s[0].toUpperCase() + s.slice(1) : s);
const DAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
const D3 = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];

// Thin line icons on a 24-unit grid. Straight lines run through the middle of a grid cell (x.5), so at 24 real pixels
// they fill exactly one row of the screen; ico() keeps the same line weight at every size.
const F = 'fill="currentColor" stroke="none"';
const SPK = '<path d="M4.5 9.5H7l4.5-4v13l-4.5-4H4.5a1 1 0 0 1-1-1v-3a1 1 0 0 1 1-1z"/>';
const CLD = 'M7 15.5a4 4 0 0 1-.5-7.96A5.7 5.7 0 0 1 17.4 8.6a3.5 3.5 0 0 1 .1 6.9z';
const P = {
  clip: '<rect x="5.5" y="4.5" width="13" height="16" rx="2.5"/><path d="M9.5 5.5a2 2 0 0 1 2-2h1a2 2 0 0 1 2 2v1h-5zM9 11.5h6M9 15.5h4"/>',
  pin: '<path d="M12 15.5v5M8.5 3.5h7M9.5 3.5v6l-3 3.5v2.5h11V13l-3-3.5v-6"/>',
  battery: '<rect x="2.5" y="7.5" width="16" height="9" rx="2.5"/><path d="M21.5 10.5v3M5.5 10.5v3M8.5 10.5v3"/>',
  headphones: '<path d="M4.5 17v-4.5a7.5 7.5 0 0 1 15 0V17"/><rect x="3.5" y="14.5" width="4" height="6" rx="1.8"/><rect x="16.5" y="14.5" width="4" height="6" rx="1.8"/>',
  file: '<path d="M13.5 3.5h-6a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2v-10zM13.5 3.5v5h5"/>',
  calc: '<rect x="4.5" y="3.5" width="15" height="17" rx="2.5"/><path d="M8 7.5h8M8.5 12v.5M12 12v.5M15.5 12v.5M8.5 16v.5M12 16v.5M15.5 16v.5"/>',
  zap: '<path d="M13 3.5 5 13.5h6l-1 7 8-10h-6z"/>',
  gpu: '<rect x="2.5" y="6.5" width="19" height="11" rx="2.5"/><circle cx="9" cy="12" r="2.5"/><path d="M14.5 10.5h4M14.5 13.5h4M6.5 17.5v2M17.5 17.5v2"/>',
  cpu: '<rect x="5.5" y="5.5" width="13" height="13" rx="2.5"/><rect x="9.5" y="9.5" width="5" height="5" rx="1"/><path d="M9.5 2.5v3M14.5 2.5v3M9.5 18.5v3M14.5 18.5v3M2.5 9.5h3M2.5 14.5h3M18.5 9.5h3M18.5 14.5h3"/>',
  ram: '<rect x="2.5" y="7.5" width="19" height="9" rx="2"/><path d="M6.5 10.5v3M10.5 10.5v3M14.5 10.5v3M18 10.5v3M6.5 16.5v2M12 16.5v2M17.5 16.5v2"/>',
  disk: '<path d="M4 13.5 6.6 6a2 2 0 0 1 1.9-1.5h7A2 2 0 0 1 17.4 6l2.6 7.5"/><rect x="3.5" y="13.5" width="17" height="6" rx="2"/><path d="M16.5 16.5h.5M7 16.5h5"/>',
  net: '<path d="M8.5 19.5v-14M4.5 9.5l4-4 4 4M15.5 4.5v14M11.5 14.5l4 4 4-4"/>',
  home: '<path d="M4.5 10.6 12 4l7.5 6.6v7.9a2 2 0 0 1-2 2h-11a2 2 0 0 1-2-2z"/><path d="M9.5 20.5v-5a1 1 0 0 1 1-1h3a1 1 0 0 1 1 1v5"/>',
  music: '<path d="M9.5 17.5v-11l10-2v11"/><circle cx="7" cy="17.5" r="2.5"/><circle cx="17" cy="15.5" r="2.5"/>',
  sliders: '<path d="M3.5 7.5h9M18.5 7.5h2M3.5 16.5h2M11.5 16.5h9"/><circle cx="15.5" cy="7.5" r="3"/><circle cx="8.5" cy="16.5" r="3"/>',
  activity: '<path d="M2.5 12.5h4l3-8 5 15 3-7h4"/>',
  calendar: '<rect x="3.5" y="5.5" width="17" height="15" rx="3"/><path d="M3.5 10.5h17M8.5 3.5v4M15.5 3.5v4"/>',
  cloud: '<path d="M7 18.5a4.5 4.5 0 0 1-.6-8.96A6 6 0 0 1 17.9 10.6a4 4 0 0 1-.4 7.9z"/>',
  image: '<rect x="3.5" y="4.5" width="17" height="15" rx="3"/><circle cx="8.5" cy="9.5" r="1.5"/><path d="m4 17.5 4.6-4.6a2 2 0 0 1 2.8 0l6.5 6.5M14.5 15.9l1.4-1.4a2 2 0 0 1 2.8 0l1.8 1.8"/>',
  power: '<path d="M12 3.5v8M7.3 6.3a7.5 7.5 0 1 0 9.4 0"/>',
  settings: '<circle cx="12" cy="12" r="3"/><path d="M12.22 2.5h-.44a2 2 0 0 0-2 2 2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0 2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73 2 2 0 0 1 1 1.72 2 2 0 0 1-1 1.73 2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73 2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73 2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2 2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0 2 2 0 0 0 2.73-.73l.22-.38a2 2 0 0 0-.73-2.73 2 2 0 0 1-1-1.73 2 2 0 0 1 1-1.72 2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73 2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73 2 2 0 0 0-2-2z"/>',
  wifi: `<path d="M3 9.1a13 13 0 0 1 18 0M6 11.9a8.7 8.7 0 0 1 12 0M9 14.7a4.4 4.4 0 0 1 6 0"/><circle cx="12" cy="18" r="1.3" ${F}/>`,
  bt: '<path d="m7.5 8 9 8-4.5 4V4l4.5 4-9 8"/>',
  moon: '<path d="M20 13.8A8 8 0 1 1 10.2 4a6.3 6.3 0 0 0 9.8 9.8z"/>',
  night: '<path d="M12 3.5a8.5 8.5 0 1 0 0 17z"/><path d="M12 3.5a8.5 8.5 0 0 1 0 17M15.5 9.5h3.5M15.5 14.5h3.5"/>',
  bell: '<path d="M6.5 10a5.5 5.5 0 0 1 11 0c0 4.6 2 6 2 7.5h-15c0-1.5 2-2.9 2-7.5zM10 20.4a2.3 2.3 0 0 0 4 0"/>',
  dnd: '<circle cx="12" cy="12" r="8.5"/><path d="M8.5 12h7"/>',
  crop: '<path d="M4.5 8.5v-2a2 2 0 0 1 2-2h2M15.5 4.5h2a2 2 0 0 1 2 2v2M19.5 15.5v2a2 2 0 0 1-2 2h-2M8.5 19.5h-2a2 2 0 0 1-2-2v-2M12 9v6M9 12h6"/>',
  monitor: '<rect x="3.5" y="4.5" width="17" height="12" rx="2.5"/><path d="M8.5 20.5h7M12 16.5v4"/>',
  rec: `<circle cx="12" cy="12" r="8.5"/><circle cx="12" cy="12" r="3.5" ${F}/>`,
  vol: `${SPK}<path d="M14.5 9.3a4 4 0 0 1 0 5.4M17.4 6.8a7.5 7.5 0 0 1 0 10.4"/>`,
  mute: `${SPK}<path d="m15.5 9.5 5 5M20.5 9.5l-5 5"/>`,
  sun: '<circle cx="12" cy="12" r="3.8"/><path d="M12 3v1.7M12 19.3V21M3 12h1.7M19.3 12H21M5.6 5.6l1.2 1.2M17.2 17.2l1.2 1.2M5.6 18.4l1.2-1.2M17.2 6.8l1.2-1.2"/>',
  play: `<path d="M7.5 5.2v13.6a1 1 0 0 0 1.5.86l11.2-6.8a1 1 0 0 0 0-1.72L9 4.34a1 1 0 0 0-1.5.86z" ${F}/>`,
  pause: `<rect x="6" y="4.5" width="4" height="15" rx="1.3" ${F}/><rect x="14" y="4.5" width="4" height="15" rx="1.3" ${F}/>`,
  prev: `<path d="M18.5 6.3v11.4a.9.9 0 0 1-1.4.75L8.6 12.75a.9.9 0 0 1 0-1.5l8.5-5.7a.9.9 0 0 1 1.4.75z" ${F}/><path d="M5.5 6v12"/>`,
  next: `<path d="M5.5 6.3v11.4a.9.9 0 0 0 1.4.75l8.5-5.7a.9.9 0 0 0 0-1.5l-8.5-5.7a.9.9 0 0 0-1.4.75z" ${F}/><path d="M18.5 6v12"/>`,
  shuffle: '<path d="M3.5 7.5h2.8a4 4 0 0 1 3.3 1.8l3.8 5.4a4 4 0 0 0 3.3 1.8h3.8M3.5 16.5h2.8a4 4 0 0 0 3.3-1.8l.4-.6M13 9.9l.4-.6a4 4 0 0 1 3.3-1.8h3.8M18 5l2.5 2.5L18 10M18 14l2.5 2.5L18 19"/>',
  repeat: '<path d="M4.5 11.5v-1a4 4 0 0 1 4-4h11M17 4l2.5 2.5L17 9M19.5 12.5v1a4 4 0 0 1-4 4h-11M7 20l-2.5-2.5L7 15"/>',
  lock: '<rect x="5.5" y="10.5" width="13" height="10" rx="2.5"/><path d="M8.5 10.5v-3a3.5 3.5 0 0 1 7 0v3M12 14.5v2"/>',
  restart: '<path d="M19.5 12a7.5 7.5 0 1 1-2.2-5.3l2.2 2.1M19.5 4.5v4.3h-4.3"/>',
  reset: '<path d="M4.5 12a7.5 7.5 0 1 0 2.2-5.3L4.5 8.8M4.5 4.5v4.3h4.3"/>',
  logout: '<path d="M10 20.5H6.5a2 2 0 0 1-2-2v-13a2 2 0 0 1 2-2H10M16 16.5l4.5-4.5L16 7.5M20.5 12h-11"/>',
  expand: '<path d="M14.5 4.5h5v5M19.5 4.5l-6 6M9.5 19.5h-5v-5M4.5 19.5l6-6"/>',
  left: '<path d="M14.5 17.5 9 12l5.5-5.5"/>',
  right: '<path d="M9.5 17.5 15 12 9.5 6.5"/>',
  up: '<path d="M6.5 14.5 12 9l5.5 5.5"/>',
  user: '<circle cx="12" cy="8.5" r="4"/><path d="M4.5 20.5a7.6 7.6 0 0 1 15 0"/>',
  folder: '<path d="M3.5 17.5v-11a2 2 0 0 1 2-2h3.5a2 2 0 0 1 1.7.9l1 1.6h6.8a2 2 0 0 1 2 2v8.5a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z"/>',
  search: '<circle cx="11" cy="11" r="6.5"/><path d="m20 20-4.3-4.3"/>',
  x: '<path d="m17.5 6.5-11 11M6.5 6.5l11 11"/>',
  clock: '<circle cx="12" cy="12" r="8.5"/><path d="M12 7v5l3.2 2"/>',
  brush: '<path d="M20 4.5c-4 1-8 5-9.5 8.5l1.5 1.5C15.5 13 19 9 20 4.5zM9.5 14a3 3 0 0 0-3 3c0 1.5-1 2.5-2.5 2.5 1 1 2.5 1.5 4 1.5a4 4 0 0 0 4-4z"/>',
  dock: '<rect x="3.5" y="4.5" width="17" height="15" rx="3"/><path d="M8 16.5h8"/>',
  snapl: `<rect x="3.5" y="5.5" width="17" height="13" rx="2.5"/><rect x="5.5" y="7.5" width="6" height="9" rx="1" ${F} opacity=".7"/>`,
  snapr: `<rect x="3.5" y="5.5" width="17" height="13" rx="2.5"/><rect x="12.5" y="7.5" width="6" height="9" rx="1" ${F} opacity=".7"/>`,
  snapmax: `<rect x="3.5" y="5.5" width="17" height="13" rx="2.5"/><rect x="5.5" y="7.5" width="13" height="9" rx="1" ${F} opacity=".7"/>`,
  snapnext: '<rect x="2.5" y="5.5" width="11" height="9" rx="2"/><path d="M16.5 9.5h3a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2h-7a2 2 0 0 1-2-2v0"/>',
  plus: '<path d="M12 5.5v13M5.5 12h13"/>',
  check: '<path d="m5 12.5 4.7 4.7L19 7.5"/>',
  widgets: '<rect x="4.5" y="4.5" width="6" height="6" rx="1.8"/><rect x="13.5" y="4.5" width="6" height="6" rx="1.8"/><rect x="4.5" y="13.5" width="6" height="6" rx="1.8"/><rect x="13.5" y="13.5" width="6" height="6" rx="1.8"/>',
  win: `<rect x="4" y="4" width="7" height="7" rx=".8" ${F}/><rect x="13" y="4" width="7" height="7" rx=".8" ${F}/><rect x="4" y="13" width="7" height="7" rx=".8" ${F}/><rect x="13" y="13" width="7" height="7" rx=".8" ${F}/>`,
  eth: '<rect x="4.5" y="7.5" width="15" height="12" rx="2.5"/><path d="M8.5 7.5v-3h7v3M8.5 19.5v-4M12 19.5v-4M15.5 19.5v-4"/>',
  cloudsun: '<path d="M8 17.5a3.5 3.5 0 0 1-.3-6.99A5 5 0 0 1 17.3 12a2.8 2.8 0 0 1-.3 5.5z" transform="translate(1.5 2)"/><path d="M5.8 11.3a3.8 3.8 0 0 1 6.3-3.9M8.9 2.5v1.3M2.7 9h1.3M4.5 4.6l.9.9M13.4 4.6l-.9.9"/>',
  rain: `<path d="${CLD}"/><path d="m8.5 18-1 2.5M12.5 18l-1 2.5M16.5 18l-1 2.5"/>`,
  snow: `<path d="${CLD}"/><path d="M8 18.5v.1M12 18.5v.1M16 18.5v.1M10 21v.1M14 21v.1"/>`,
  storm: `<path d="${CLD}"/><path d="m12.5 14-2.5 4h4l-2.5 4"/>`,
  fog: '<path d="M4.5 8.5h12M7.5 12.5h12M4.5 16.5h9M16.5 16.5h2"/>',
  drop: '<path d="M12 3.5c3 3.5 6 7 6 10.5a6 6 0 0 1-12 0c0-3.5 3-7 6-10.5z"/>',
  wind: '<path d="M3.5 9.5h10a2.5 2.5 0 1 0-2.4-3.2M3.5 13.5h14a2.7 2.7 0 1 1-2.6 3.5M3.5 17.5h7"/>',
  sunrise: '<path d="M3.5 18.5h17M6.5 15a5.5 5.5 0 0 1 11 0M12 3.5V7M9.5 5.7 12 3.5l2.5 2.2M4 11.5l1 .7M20 11.5l-1 .7"/>',
};
// The line is one full real pixel plus a soft edge (never less, or curves fade to grey), a touch more on the big icons. The box is a whole number of real pixels, and
// exactly 24 when it is close to that: then every straight line of the drawing falls on the screen's own grid.
const icoPx = (s) => { const n = Math.round(s * devicePixelRatio); return (Math.abs(n - 24) <= 4 ? 24 : n) / devicePixelRatio; };
const icoLine = (s) => { const k = devicePixelRatio; return (Math.max(1.5, 1.08 * k, (0.95 + Math.max(0, s - 18) * 0.022) * k) * 24 / (icoPx(s) * k)).toFixed(2); };
function ico(n, s = 16, extra = '') {
  let style = `width:${icoPx(s)}px;height:${icoPx(s)}px`;
  extra = extra.replace(/style="([^"]*)"/, (_, st) => { style += ';' + st; return ''; });
  return `<svg data-s="${s}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="${icoLine(s)}" stroke-linecap="round" stroke-linejoin="round" ${extra} style="${style}">${P[n] || ''}</svg>`;
}

// ---------------------------------------------------------------- sharp app icons
// The browser shrinks a big bitmap with a quick filter, on the fly: small icons come out soft or jagged. Here each icon is
// shrunk once, with a proper (Lanczos) filter, to the exact number of real pixels it covers, and then shown one to one.
const realPx = () => {
  document.documentElement.style.setProperty('--px', 1 / devicePixelRatio + 'px');
  for (const i of $$('svg[data-s]')) { i.style.width = i.style.height = icoPx(+i.dataset.s) + 'px'; i.setAttribute('stroke-width', icoLine(+i.dataset.s)); }
};
realPx();
window.addEventListener('resize', realPx); // the scale changed
async function pixelsOf(src) {
  const img = new Image(); img.src = src; await img.decode();
  const c = document.createElement('canvas'); c.width = img.naturalWidth; c.height = img.naturalHeight;
  const x = c.getContext('2d', { willReadFrequently: true }); x.drawImage(img, 0, 0);
  return x.getImageData(0, 0, c.width, c.height);
}
// a picture shrunk to n×n, to tell its colours
async function tinyPixels(src, n) {
  const img = new Image(); img.src = src; await img.decode();
  const c = document.createElement('canvas'); c.width = c.height = n;
  const x = c.getContext('2d', { willReadFrequently: true }); x.drawImage(img, 0, 0, n, n);
  return x.getImageData(0, 0, n, n).data;
}
function lanczos(from, to) { // for each output pixel: first input pixel and the weights of those it takes in
  const k = from / to, f = Math.max(1, k), r = 3 * f, out = [];
  const sinc = (v) => (v === 0 ? 1 : Math.sin(Math.PI * v) / (Math.PI * v));
  for (let i = 0; i < to; i++) {
    const c = (i + 0.5) * k - 0.5, a = Math.max(0, Math.ceil(c - r)), b = Math.min(from - 1, Math.floor(c + r)), w = [];
    let sum = 0;
    for (let j = a; j <= b; j++) { const v = (j - c) / f, q = sinc(v) * sinc(v / 3); w.push(q); sum += q; }
    out.push([a, w.map((q) => q / sum)]);
  }
  return out;
}
function resample(im, N) { // ImageData → PNG data URL fitting N×N
  const m = Math.max(im.width, im.height), W = Math.max(1, Math.round(N * im.width / m)), H = Math.max(1, Math.round(N * im.height / m)), s = im.data;
  const cx = lanczos(im.width, W), cy = lanczos(im.height, H), t = new Float32Array(W * im.height * 4);
  for (let y = 0; y < im.height; y++) for (let x = 0; x < W; x++) {
    const [a, w] = cx[x]; let r = 0, g = 0, b = 0, al = 0;
    for (let j = 0, p = (y * im.width + a) * 4; j < w.length; j++, p += 4) { const q = w[j] * s[p + 3]; r += s[p] * q; g += s[p + 1] * q; b += s[p + 2] * q; al += q; }
    const o = (y * W + x) * 4; t[o] = r; t[o + 1] = g; t[o + 2] = b; t[o + 3] = al; // premultiplied: no dark or light fringe
  }
  const c = document.createElement('canvas'); c.width = c.height = N;
  const ctx = c.getContext('2d'), out = ctx.createImageData(W, H), d = out.data;
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
    const [a, w] = cy[y]; let r = 0, g = 0, b = 0, al = 0;
    for (let j = 0, p = (a * W + x) * 4; j < w.length; j++, p += W * 4) { r += t[p] * w[j]; g += t[p + 1] * w[j]; b += t[p + 2] * w[j]; al += t[p + 3] * w[j]; }
    if (al <= 0.5) continue;
    const o = (y * W + x) * 4; d[o] = r / al; d[o + 1] = g / al; d[o + 2] = b / al; d[o + 3] = al;
  }
  ctx.putImageData(out, (N - W) >> 1, (N - H) >> 1);
  return c.toDataURL('image/png');
}
// an icon at the size it is shown (CSS px)
const crispCache = new Map();
async function crisp(src, css) {
  if (!src) return src;
  const N = Math.round(css * devicePixelRatio), k = N + src;
  if (!crispCache.has(k)) {
    if (crispCache.size > 300) crispCache.clear();
    crispCache.set(k, await pixelsOf(src).then((im) => resample(im, N)).catch(() => src));
  }
  return crispCache.get(k);
}
// images marked data-css="size": replaced by their sharp version
const sharpen = (root) => $$('img[data-css]', root).forEach(async (im) => { const u = await crisp(im.src, +im.dataset.css); if (u !== im.src) im.src = u; });

// Sends a value that changes quickly (a slider being dragged): the first at once, then only the newest one as soon as the
// previous has arrived. It keeps up with the hand without ever piling up.
function latest(fn, ms = 30) {
  let busy = false, next = null;
  return async (...a) => {
    next = a;
    if (busy) return;
    busy = true;
    while (next) { const v = next; next = null; await Promise.all([Promise.resolve(fn(...v)).catch(() => {}), new Promise((r) => setTimeout(r, ms))]); }
    busy = false;
  };
}

// theme, material and layout: classes on body, updated when settings change
function applyTheme(cfg) {
  const t = cfg.theme;
  document.body.className = `theme-${t}${t === 'glasslight' ? ' theme-glass' : ''} material-${cfg.material} layout-${cfg.layout}${cfg.snapEdge ? ' snap' : ''}${cfg.corners === 'square' ? ' square' : ''} ctl-${(cfg.controls || 'icons') === 'icons' ? cfg.iconTheme || 'original' : cfg.controls}`;
}
// the wallpaper's colour is worked out by the dock; menus and notifications (other windows) take it from there
function sharedAccent() {
  const c = localStorage.getItem('accent') || '', root = document.documentElement.style;
  const set = (k, v) => (v ? root.setProperty(k, v) : root.removeProperty(k));
  for (const k of ['--accent', '--accent-bg', '--blue']) set(k, c);
  set('--base-l', localStorage.getItem('accentBase')); // how light the themed surfaces are
}
async function loadCfg() {
  const cfg = await api.cfgGet();
  if (!$('#shell')) { sharedAccent(); window.addEventListener('storage', sharedAccent); }
  applyTheme(cfg);
  api.on('cfg', applyTheme);
  return cfg;
}
// report the content size to the main process (the window adapts)
function reportSize(node, fn) {
  let last = '';
  const go = () => {
    const w = Math.ceil(node.offsetWidth), h = Math.ceil(node.offsetHeight);
    if (w + 'x' + h !== last && w && h) { last = w + 'x' + h; fn({ w, h }); }
  };
  new ResizeObserver(go).observe(node);
  return () => { last = ''; go(); };
}
// slider fill + the percentage next to it, if the slider has one
function paintRange(r) {
  const v = (r.value - r.min) / (r.max - r.min);
  r.style.setProperty('--v', v);
  if (r.parentElement?.matches('.seek')) r.parentElement.style.setProperty('--v', v); // the wave drawn over it
  const pct = r.parentElement?.querySelector('.pct');
  if (pct) pct.textContent = r.value + '%';
}
function prettyApp(id = '') {
  const s = id.toLowerCase();
  if (s.includes('spotify')) return 'Spotify';
  if (s.includes('chrome')) return 'Chrome';
  if (s.includes('msedge')) return 'Edge';
  if (s.includes('firefox') || s.startsWith('308046b0af4a39cb')) return 'Firefox';
  if (s.includes('resona')) return 'Resona';
  return id.split('!')[0].replace(/_[a-z0-9]{13}$/i, '').split('\\').pop().replace(/\.exe$/i, '').split('.').filter(Boolean).pop() || id;
}
// notification from the Windows database → readable text
function parseNote(n) {
  const doc = new DOMParser().parseFromString(n.xml || '<toast/>', 'text/xml');
  const texts = [...doc.querySelectorAll('binding text')].map((t) => t.textContent.trim()).filter(Boolean);
  return { id: n.id, time: n.time, appId: n.app, app: prettyApp(n.app), title: texts[0] || '', body: texts.slice(1).join(' · ') };
}
function ago(ms) {
  const m = Math.round((Date.now() - ms) / 60000);
  if (m < 1) return 'now';
  if (m < 60) return m + ' min';
  if (m < 1440) return Math.round(m / 60) + ' h';
  const d = new Date(ms);
  return `${MONTHS[d.getMonth()].slice(0, 3)} ${d.getDate()}`;
}

// clicks Windows swallowed: the page tells Nimbus about every press it sees, and replays the ones it missed
let seenDown = null;
document.addEventListener('pointerdown', (e) => { api.down(); if (e.isTrusted) seenDown = { x: e.clientX, y: e.clientY, t: performance.now() }; }, true);
api.on('synthclick', ({ x, y, button }) => {
  // the page was only late (busy drawing) and got the press after all: not twice
  if (seenDown && performance.now() - seenDown.t < 450 && Math.hypot(seenDown.x - x, seenDown.y - y) < 6) return;
  const t = document.elementFromPoint(x, y);
  if (!t) return;
  const o = { bubbles: true, cancelable: true, clientX: x, clientY: y, button, view: window };
  if (button === 2) t.dispatchEvent(new MouseEvent('contextmenu', o));
  else if (button === 1) t.dispatchEvent(new MouseEvent('auxclick', o));
  else { t.dispatchEvent(new PointerEvent('pointerdown', o)); t.dispatchEvent(new MouseEvent('click', o)); }
});
