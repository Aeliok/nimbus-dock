// The built-in Start
'use strict';

// ================================================================ built-in Start
// Same logic as the Windows Start menu: installed apps (Store apps included), without uninstallers,
// guides and links to documents or websites; most used first. Search scores every
// result (exact name, start of the name, start of a word, initials, letters in order) and takes into
// account how much you use each app. It finds only apps; the "Advanced" switch adds files, the main Windows Settings
// pages, commands, math, conversions and the web, and goes back off every time Start opens.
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

let startApps = null, startShown = [], startSel = 0, startAdv = false, startCatOpen = '', startDrawn = '', startTools = false;
// what the page shows, apart from the search
const startSig = () => JSON.stringify([S.cfg.startPins, S.cfg.startCats, S.cfg.startView]);
function setAdvanced(on) {
  startAdv = on; startSel = 0;
  const b = $('[data-adv]');
  b.setAttribute('aria-pressed', on); $('.sw', b).classList.toggle('on', on);
  $('[data-ssearch]').placeholder = SEARCH_HINT[+on];
}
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
  const id = b.dataset.id, size = +b.dataset.css || 36;
  let u = startIconCache.get(id) || await api.startIcon(id); // in the chosen icon style, like the dock's
  if (u) startIconCache.set(id, u);
  if (u) { for (let k; k !== iconSig();) { k = iconSig(); await prepIcons([u], [size]); } u = iconAt(u, size); }
  const si = $('.si', b) || b;
  if (u && si) si.innerHTML = `<img src="${u}" alt="">`;
}
const usage = (id) => S.cfg.startUsage[id] || { n: 0, t: 0 };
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
let startLoading = null, startLoadedAt = 0;
const loadStartApps = () => (startLoading ||= Promise.all([api.startApps(), api.startInfo()]).then(([apps, info]) => {
  const seen = new Set(), before = (startApps || []).map((a) => a.id).join('|');
  const list = (apps || []).filter(isRealApp).filter((a) => { const k = norm(a.name); if (seen.has(k)) return false; seen.add(k); return true; })
    .map((a) => ({ ...a, kind: 'app' })).sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base' }));
  if (!list.length && startApps) return false;
  startApps = list.length ? list : null; startLoadedAt = Date.now(); // empty: the helper wasn't ready, the next opening asks again
  $('[data-suser]').textContent = info.user;
  $('[data-sfolders]').innerHTML = info.folders.map((f) => `<button class="chip" data-open="${esc(f.path)}">${f.name}</button>`).join('');
  return before !== list.map((a) => a.id).join('|');
}).catch(() => false).finally(() => { startLoading = null; }));
// back to its first page
function resetStart() {
  $('[data-ssearch]').value = ''; startCatOpen = ''; startTools = false;
  $('.start-grid').scrollTop = 0;
  setAdvanced(false);
  COMMANDS.forEach((c) => { c.confirm = false; }); // a confirmation left halfway doesn't wait for next time
  drawStart();
}
async function renderStart() {
  setTimeout(() => $('[data-ssearch]').focus(), 40);
  resetStart();
  if (!startApps || Date.now() - startLoadedAt > 5 * 60000) { if (await loadStartApps()) drawStart(); }
}
// inside a category, or back to all of them ('')
function openCat(cat) {
  const from = startCatOpen;
  startCatOpen = cat; startSel = 0;
  drawStart(); $('.start-grid').scrollTop = 0;
  if (!cat) { const i = startShown.findIndex((x) => x.kind === 'cat' && x.name === from); if (i >= 0) { startSel = i; markStartSel(true); } } // back to where it was
  $('[data-ssearch]').focus();
}
// the first page, like Windows' Start: pinned apps, the most used ones, then all of them by category or from A to Z
function startHome() {
  const add = (it) => startShown.push(it) - 1, tile = (a) => startTile(a, add(a));
  const byCat = new Map(START_CATS.map((c) => [c, []]));
  const listed = startTools ? startApps : startApps.filter((a) => !isTool(a)), hiddenN = startApps.filter(isTool).length;
  for (const a of listed) byCat.get(startCat(a)).push(a);
  for (const l of byCat.values()) l.sort((a, b) => catRank(b) - catRank(a)); // what counts the same stays in alphabetical order
  if (startCatOpen && byCat.get(startCatOpen)?.length) return `<div class="sgroup"><button class="ibtn" data-cat="" title="Back">${ico('left', 17)}</button>${startCatOpen}</div>${byCat.get(startCatOpen).map(tile).join('')}`;
  startCatOpen = '';
  const pins = S.cfg.startPins.map((id) => startApps.find((a) => a.id === id)).filter(Boolean);
  const top = startApps.filter((a) => usage(a.id).n > 0 && !pins.includes(a)).sort((a, b) => usage(b.id).n - usage(a.id).n || usage(b.id).t - usage(a.id).t).slice(0, 9);
  let html = '';
  if (pins.length) html += `<div class="sgroup">Pinned</div>${pins.map((a) => tile(a).replace('data-si', 'data-pin data-si')).join('')}`;
  if (top.length) html += `<div class="sgroup">Most used</div>${top.map(tile).join('')}`;
  const az = S.cfg.startView === 'az';
  html += `<div class="sgroup">All apps<span class="grow"></span><span class="seg small">${[['category', 'Category'], ['az', 'A–Z']].map(([v, t]) => `<button data-sview="${v}" class="${(v === 'az') === az ? 'on' : ''}">${t}</button>`).join('')}</span></div>`;
  if (az) {
    const groups = new Map();
    for (const a of listed) { const c = (norm(a.name)[0] || '#').toUpperCase(), k = /[A-Z]/.test(c) ? c : '#'; if (!groups.has(k)) groups.set(k, []); groups.get(k).push(a); }
    const keys = [...groups.keys()].sort((a, b) => (a === '#' ? -1 : b === '#' ? 1 : a < b ? -1 : 1));
    html += keys.map((k) => `<div class="azg" data-az="${k}"><b>${k}</b><div>${groups.get(k).map((a) => startTile(a, add(a), 24)).join('')}</div></div>`).join('');
    $('.start-rail').innerHTML = keys.map((k) => `<button data-letter="${k}">${k}</button>`).join('');
  } else {
    html += `<div class="cats">${[...byCat].filter(([, l]) => l.length).map(([c, l]) => {
      const all = l.length <= 4, shown = l.slice(0, all ? 4 : 3), rest = l.slice(3, 7);
      const icons = shown.map((a) => `<button class="sapp cic" data-si="${add(a)}" data-id="${esc(a.id)}" title="${esc(a.name)}"><span class="si">${esc(a.name[0])}</span></button>`).join('');
      const more = all ? '' : `<button class="sapp cic cmore" data-si="${add({ kind: 'cat', name: c })}" title="All of ${c}">${rest.map((a) => `<span class="mi" data-id="${esc(a.id)}" data-css="17"></span>`).join('')}</button>`;
      return `<div class="cat"><div class="cbox" data-cat="${c}">${icons}${more}</div><button class="cname" data-cat="${c}">${c}<span class="sub">${l.length}</span></button></div>`;
    }).join('')}</div>`;
  }
  if (hiddenN) html += `<div class="sgroup tools"><span class="sub">${startTools ? `${hiddenN} system tools shown` : `${hiddenN} system tools are left out: the search finds them`}</span><button class="chip" data-tools>${startTools ? 'Hide' : 'Show'}</button></div>`;
  return html;
}
const TAGS = { setting: 'Settings', command: 'Command', file: 'File', folder: 'Folder', calc: 'Enter to copy' };
function startTile(it, i, css = 36) {
  const icon = it.kind === 'app' || it.kind === 'file' || it.kind === 'folder' ? esc(it.name[0])
    : ico({ setting: 'settings', command: 'zap', calc: 'calc' }[it.kind] || 'search', 24);
  const data = it.kind === 'app' ? `data-id="${esc(it.id)}" data-css="${css}"` : it.kind === 'file' || it.kind === 'folder' ? `data-path="${esc(it.path)}"` : '';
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

let startFiles = { q: '', list: [] }, filesT = 0, startHtml = ''; // what the grid holds now
function drawStart() {
  if (!startApps) return;
  const raw = $('[data-ssearch]').value.trim(), q = norm(raw), grid = $('.start-grid');
  let html = '';
  if (!q) {
    startShown = []; html = startHome();
  } else {
    const first = [];
    // math and conversions first
    const val = startAdv ? calc(raw) : null;
    if (val != null) first.push({ kind: 'calc', name: '= ' + fmtNum(val), value: fmtNum(val) });
    const conv = startAdv ? convert(q) : null;
    if (conv?.text) first.push({ kind: 'calc', name: conv.text, value: conv.text });
    if (conv?.fx) {
      const [v, from, to] = conv.fx, key = `${from}${to}`;
      if (fxRates.has(key)) { const r = fxRates.get(key); if (r) first.push({ kind: 'calc', name: `${fmtNum(+(v * r).toFixed(2))} ${to}`, value: fmtNum(+(v * r).toFixed(2)) }); }
      else { fxRates.set(key, 0); api.fx(from, to).then((r) => { fxRates.set(key, r || 0); if (r && norm($('[data-ssearch]').value.trim()) === q) drawStart(); }).catch(() => fxRates.delete(key)); }
    }
    const scored = [];
    for (const a of startApps) { const sc = matchScore(a.name, q); if (sc >= 0) scored.push([sc + Math.min(usage(a.id).n, 30) * 6, a]); }
    for (const st of startAdv ? [...WIN_SETTINGS, ...COMMANDS] : []) { const sc = Math.max(matchScore(st.name, q, false), matchScore(st.words, q, false) - 100); if (sc >= 0) scored.push([sc - 150, st]); }
    scored.sort((x, y) => y[0] - x[0]);
    const files = startAdv && startFiles.q === q ? startFiles.list.map((f) => ({ kind: f.folder ? 'folder' : 'file', name: f.name, path: f.path })) : [];
    startShown = [...first, ...scored.slice(0, 24).map((x) => x[1]), ...files, ...(startAdv ? [{ kind: 'web', name: `Search the web for "${raw}"` }] : [])];
    html = startShown.map((it, i) => startTile(it, i)).join('') || '<div class="empty">No apps found. Turn on Advanced to search files, settings and the web.</div>';
    // files and folders from the Windows index, as soon as they arrive
    if (startAdv && startFiles.q !== q && q.length >= 2 && !first.length && !conv) {
      clearTimeout(filesT);
      filesT = setTimeout(async () => {
        const list = await api.filesFind(raw).catch(() => []);
        startFiles = { q, list };
        if (norm($('[data-ssearch]').value.trim()) === q && list.length) drawStart();
      }, 180);
    }
  }
  const keepSel = startSel;
  startDrawn = startSig(); $('.start-rail').hidden = !!q || !!startCatOpen || S.cfg.startView !== 'az';
  const same = html + iconSig();
  if (same !== startHtml) { startHtml = same; grid.innerHTML = html; }
  $$('[data-id]', grid).filter((b) => !$('img', b)).forEach((b) => (startIconCache.has(b.dataset.id) ? loadStartIcon(b) : startIconObs.observe(b)));
  $$('.sapp[data-path]', grid).forEach((b) => api.fileIcon(b.dataset.path).then((u) => crisp(u, 36)).then((u) => { if (u) $('.si', b).innerHTML = `<img src="${u}" alt="">`; }));
  startSel = Math.max(0, Math.min(keepSel, startShown.length - 1));
  markStartSel(startSel > 0);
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
  // by where things are on the page, whatever the layout: the nearest one that way
  const box = new Map(tiles.map((b) => [b, b.getBoundingClientRect()])), c = box.get(cur), mid = (r) => r.left + r.width / 2;
  const nearest = (list, far) => list.reduce((a, b) => (!a || far(box.get(b)) < far(box.get(a)) ? b : a), null);
  let next = null;
  if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
    const d = e.key === 'ArrowRight' ? 1 : -1;
    next = nearest(tiles.filter((b) => Math.abs(box.get(b).top - c.top) < 4 && (mid(box.get(b)) - mid(c)) * d > 2), (r) => Math.abs(mid(r) - mid(c))) || tiles[pos + d]; // at the end of a row: the next one
  } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    const d = e.key === 'ArrowDown' ? 1 : -1, there = tiles.filter((b) => (box.get(b).top - c.top) * d > 4);
    const row = nearest(there, (r) => Math.abs(r.top - c.top));
    if (row) next = nearest(there.filter((b) => Math.abs(box.get(b).top - box.get(row).top) < 4), (r) => Math.abs(mid(r) - mid(c)));
  } else if (e.key === 'Backspace' && startCatOpen && !$('[data-ssearch]').value) { e.preventDefault(); openCat(''); return;
  } else if (e.key === 'Enter') {
    e.preventDefault();
    if (e.repeat) return; // the key held down
    const it = startShown[startSel];
    if (it && ($('[data-ssearch]').value.trim() || it.kind === 'app' || it.kind === 'cat')) runStart(it);
    return;
  } else return;
  e.preventDefault();
  if (next) { startSel = +next.dataset.si; markStartSel(true); }
}
function runStart(it) {
  if (!it) return;
  if (it.kind === 'cat') { openCat(it.name); return; }
  if (it.kind === 'calc') { api.clipUse({ kind: 'text', text: it.value }, false); it.copied = true; drawStart(); return; }
  if (it.kind === 'command' && it.needConfirm) { // important actions: press Enter twice, not in one go
    if (!it.confirm) { it.confirm = true; it.confirmAt = performance.now(); drawStart(); return; }
    if (performance.now() - it.confirmAt < CONFIRM_MS) return;
  }
  if (it.kind === 'app') {
    const u = { ...S.cfg.startUsage };
    u[it.id] = { n: usage(it.id).n + 1, t: Date.now() };
    saveCfg({ startUsage: u });
    api.startLaunch(it.id);
  } else if (it.kind === 'setting') api.open(it.target);
  else if (it.kind === 'file' || it.kind === 'folder') api.open(it.path);
  else if (it.kind === 'command') { it.confirm = false; it.run(); if (it.stay) return; }
  else api.open('https://www.google.com/search?q=' + encodeURIComponent($('[data-ssearch]').value.trim()));
  closePanel();
}
