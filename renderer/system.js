// Controls (radios, theme, sound, Wi-Fi) and the PC's statistics
'use strict';

// ================================================================ system controls
async function pollControls() {
  const asked = performance.now() - 300, still = (k) => !(touched[k] > asked); // changed by hand meanwhile: keep that
  const [radios, dark, vol, bright, ssid, res, dnd, night] = await Promise.all([
    api.helper('radios').catch(() => S.radios),
    api.helper('themeget').catch(() => S.dark),
    api.helper('volget').catch(() => null),
    api.helper('brightget').catch(() => null),
    api.wifiSsid().catch(() => ''),
    api.displayInfo().catch(() => ''),
    api.helper('dndget').catch(() => null),
    api.helper('nightget').catch(() => null),
  ]);
  if (still('radios') && !radioBusy.size) S.radios = radios || S.radios;
  if (still('dark')) S.dark = dark;
  if (still('dnd')) S.dnd = dnd;
  if (still('night')) S.night = night;
  if (vol && still('vol')) { S.vol = vol.vol; S.mute = vol.mute; }
  if (still('bright')) S.bright = typeof bright === 'number' ? bright : null;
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
  const bat = hasLaptopBattery() ? `<span class="qbat${laptopBat.charging ? ' chg' : ''}">${ico('battery', 18)}${Math.round(laptopBat.level * 100)}%</span>` : '';
  $('#quickBtn').innerHTML = ico('wifi', 17) + ico(S.mute ? 'mute' : 'vol', 17) + bat;
}
async function renderBatteries() {
  const box = $('[data-batts]');
  if (!box) return;
  const bt = (await api.helper('btbattery').catch(() => [])) || [];
  const items = bt.map((d) => [/mouse|mx |g\d{3}/i.test(d.name) ? 'zap' : 'headphones', d.name, d.pct, false]);
  if (hasLaptopBattery()) items.unshift(['battery', 'This PC', Math.round(laptopBat.level * 100), laptopBat.charging]);
  box.innerHTML = items.map(([i, n, p, c]) => `<span class="batt${p <= 20 ? ' low' : ''}" title="${esc(n)}">${ico(i, 16)}<span class="ellip">${esc(n)}</span><b>${p}%${c ? ' ⚡' : ''}</b></span>`).join('');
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
  for (const k of ['dnd', 'night']) set(`.tile[data-${k}]`, S[k], S[k] == null ? 'Settings' : S[k] ? 'On' : 'Off');
  $$('.chip[data-dnd]').forEach((b) => b.classList.toggle('on', !!S.dnd));
  set('[data-eth]', S.stats?.ethernet, S.stats?.ethernet ? 'Connected' : 'Not connected');
  $$('[data-open="ms-settings:display"] [data-sub]').forEach((s) => { s.textContent = S.res; });
  $$('[data-mute]').forEach((b) => { b.classList.toggle('on', !S.mute); b.innerHTML = ico(S.mute ? 'mute' : 'vol', 17); });
  paintQuick();
  $$('[data-vol]').forEach((v) => { if (document.activeElement !== v) { v.value = S.vol; paintRange(v); } });
  $$('[data-brightwrap]').forEach((w) => { w.hidden = S.bright == null; });
  $$('[data-bright]').forEach((v) => { if (S.bright != null && document.activeElement !== v) { v.value = S.bright; paintRange(v); } });
}
// pressed again while Windows is still switching: one order at a time, until what Windows has is what was asked last
const radioBusy = new Set();
async function toggleRadio(kind) {
  if (S.radios[kind] == null) return;
  S.radios = { ...S.radios, [kind]: !S.radios[kind] }; touch('radios'); renderToggles();
  if (radioBusy.has(kind)) return;
  radioBusy.add(kind);
  let r, on;
  do { on = S.radios[kind]; r = await api.helper('radioset', { kind, on }).catch(() => null); } while (S.radios[kind] !== on);
  radioBusy.delete(kind); touch('radios');
  S.radios = { ...S.radios, [kind]: r ? r[kind] : !on };
  if (kind === 'wifi') setTimeout(pollControls, 3000);
  renderToggles();
}
// Do not disturb and Night light: at once here, then as Windows says. Where Windows doesn't offer them, its own page opens
const sendFlip = { dnd: latest((on) => settleFlip('dnd', on)), night: latest((on) => settleFlip('night', on)) };
async function settleFlip(k, on) {
  const r = await api.helper(k + 'set', { on }).catch(() => null);
  if (S[k] === on) { S[k] = r ?? !on; touch(k); renderToggles(); }
}
function flip(k) {
  if (S[k] == null) { api.open(k === 'dnd' ? 'ms-settings:notifications' : 'ms-settings:nightlight'); closePanel(); return; }
  S[k] = !S[k]; touch(k); renderToggles(); sendFlip[k](S[k]);
}
const sendDark = latest((dark) => api.helper('themeset', { dark }));
function setDark(on) {
  S.dark = on; touch('dark'); renderToggles();
  sendDark(on);
}

// ================================================================ audio: output and per-app volume
async function renderAudio() {
  const [outs, sess] = await Promise.all([api.helper('outputs').catch(() => []), api.helper('sessions').catch(() => [])]);
  $('.out-list').innerHTML = (outs || []).map((o) => `<button class="net ${o.def ? 'on' : ''}" data-out="${esc(o.id)}">${ico('vol', 17)}<span class="grow ellip">${esc(o.name)}</span>${o.def ? ico('check', 16) : ''}</button>`).join('')
    || '<div class="empty">No outputs</div>';
  const icons = await Promise.all((sess || []).map((x) => (x.exe ? api.fileIcon(x.exe).then((u) => crisp(u, 22)) : null)));
  const mix = $('.mix-list');
  mix.innerHTML = (sess || []).map((x, i) => `<div class="mix">
      ${icons[i] ? `<img src="${icons[i]}" alt="">` : ico('music', 18)}<span class="ellip mix-n">${esc(x.name)}</span>
      <div class="slider-wrap grow"><input type="range" class="thin" min="0" max="100" value="${x.vol}" data-svol="${x.pid}"><span class="pct thin-pct"></span></div>
      <button class="ibtn dim ${x.mute ? '' : 'on'}" data-smute="${x.pid}">${ico(x.mute ? 'mute' : 'vol', 17)}</button></div>`).join('')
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
    const icons = await Promise.all(sess.map((x) => (x.exe ? api.fileIcon(x.exe).then((u) => crisp(u, 20)).catch(() => '') : '')));
    box.innerHTML = sess.map((x, i) => `<div class="mixm">
      <button class="mixm-ic${x.mute ? ' muted' : ''}" data-smute="${x.pid}" ${x.mute ? '' : 'data-on'}>${icons[i] ? `<img src="${icons[i]}" alt="">` : ico('music', 17)}</button>
      <div class="col grow mixm-c"><span class="mixm-n ellip">${esc(x.name)}</span>
      <div class="slider-wrap"><input type="range" class="thin" min="0" max="100" value="${x.vol}" data-svol="${x.pid}"><span class="pct thin-pct"></span></div></div></div>`).join('');
    box.hidden = !sess.length;
  }
  for (const x of sess) {
    const r = $(`[data-svol="${x.pid}"]`, box), b = $(`[data-smute="${x.pid}"]`, box);
    if (r && document.activeElement !== r && Date.now() - (r._at || 0) > 1500) r.value = x.vol;
    if (r) paintRange(r);
    if (b && Date.now() - (b._at || 0) > 1500) { b.classList.toggle('muted', x.mute); b.toggleAttribute('data-on', !x.mute); }
  }
  fit();
}
// app sliders (Controls and the Audio page): changing one sets that app's volume
document.addEventListener('input', (e) => {
  const r = e.target.closest?.('[data-svol]');
  if (!r) return;
  paintRange(r); r._at = Date.now();
  const pid = +r.dataset.svol;
  if (!sendAppVol.has(pid)) sendAppVol.set(pid, latest((v) => api.helper('sessionvol', { pid, v })));
  sendAppVol.get(pid)(+r.value);
});
// mouse wheel over any volume or brightness slider moves it
document.addEventListener('wheel', (e) => {
  const r = e.target.closest?.('.slider-wrap')?.querySelector('input[type=range][data-vol], input[type=range][data-svol], input[type=range][data-bright]');
  if (!r) return;
  e.preventDefault(); e.stopPropagation();
  r.value = Math.max(0, Math.min(100, +r.value + (e.deltaY < 0 ? 2 : -2)));
  r.dispatchEvent(new Event('input', { bubbles: true }));
}, { passive: false, capture: true });

// ================================================================ Wi-Fi networks
async function renderWifi() {
  const box = $('.wifi-list');
  box.innerHTML = '<div class="empty">Looking for networks…</div>';
  const nets = await api.wifiList();
  box.innerHTML = nets.length ? nets.map((n) => `<button class="net ${n.ssid === S.ssid ? 'on' : ''}" data-ssid="${esc(n.ssid)}" data-saved="${n.saved ? 1 : 0}">
      ${ico('wifi', 18, `style="opacity:${0.35 + n.signal / 150}"`)}<span class="grow ellip">${esc(n.ssid)}</span>
      <span class="sub">${n.ssid === S.ssid ? 'Connected' : n.open ? 'Open' : n.saved ? 'Saved' : ''} ${n.open ? '' : ico('lock', 14)}</span></button>`).join('')
    : '<div class="empty">No networks found (is Wi-Fi off?)</div>';
}
async function connectWifi(b) {
  if (b.dataset.saved !== '1') { api.open('ms-settings:network-wifi'); closePanel(); return; } // new networks ask Windows for the password
  $('.sub', b).textContent = 'Connecting…';
  await api.wifiConnect(b.dataset.ssid);
  setTimeout(() => { pollControls().then(renderWifi); }, 3500);
}

// ================================================================ statistics
let statsAt = -1e9;
async function pollStats() {
  if (performance.now() - statsAt < 700) { renderStats(); return; } // too soon after the last one: the measure would be made of noise
  statsAt = performance.now();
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
function spark(vals, max, id) {
  const w = 170, h = 76, n = vals.length - 1;
  const pts = vals.map((v, i) => `${((i / n) * w).toFixed(1)},${(h - 3 - Math.min(1, v / (max || 1)) * (h - 10)).toFixed(1)}`).join(' ');
  return `<svg class="spark" viewBox="0 0 ${w} ${h}" preserveAspectRatio="none"><defs><linearGradient id="g-${id}" x1="0" y1="0" x2="0" y2="1"><stop stop-color="var(--c)" stop-opacity=".32"/><stop offset="1" stop-color="var(--c)" stop-opacity="0"/></linearGradient></defs><polygon points="0,${h} ${pts} ${w},${h}" fill="url(#g-${id})"/><polyline points="${pts}" fill="none" stroke="var(--c)" stroke-width="1.3" stroke-linejoin="round" vector-effect="non-scaling-stroke"/></svg>`;
}
const uptimeStr = (sec) => { const h = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60); return h ? `${h} h ${m} min` : `${m} min`; };
function renderStats() {
  const s = S.stats;
  if (!s) return;
  const ramPct = (s.memUsed / s.memTotal) * 100;
  $$('[data-cpu]').forEach((x) => { x.textContent = s.cpu + ' %'; });
  $$('[data-cpum]').forEach((x) => { x.style.width = s.cpu + '%'; });
  $$('[data-ram]').forEach((x) => { x.textContent = `${Math.round(ramPct)} %`; });
  $$('[data-ramm]').forEach((x) => { x.style.width = ramPct + '%'; });
  $$('[data-net]').forEach((x) => { x.textContent = `↓ ${fmtRate(S.netRate.rx)}   ↑ ${fmtRate(S.netRate.tx)}`; });
  const mon = (id, v, sub, extra) => {
    const c = $(`[data-mon="${id}"]`);
    if (!c) return;
    $('[data-v]', c).textContent = v;
    $('.sub[data-s]', c).textContent = sub; // not the icon, whose size is also a data-s
    if (typeof extra === 'number') { $('[data-g]', c).textContent = Math.round(extra) + '%'; $('.meter i', c).style.width = extra + '%'; return; }
    $('svg.spark', c)?.remove();
    c.insertAdjacentHTML('beforeend', extra);
  };
  mon('cpu', s.cpu + ' %', 'Up for ' + uptimeStr(s.uptime), spark(S.cpuHist, 100, 'cpu'));
  $('[data-mon="gpu"]').hidden = !(s.gpu >= 0);
  if (s.gpu >= 0) mon('gpu', s.gpu + ' %', s.vramTotal ? `VRAM ${fmtGB(s.vramUsed)} of ${fmtGB(s.vramTotal)}` : `VRAM ${fmtGB(s.vramUsed)} used`, spark(S.gpuHist, 100, 'gpu'));
  mon('ram', fmtGB(s.memUsed), 'used of ' + fmtGB(s.memTotal), ramPct);
  if (s.diskTotal) mon('disk', fmtGB(s.diskFree), `free on ${s.drive} (${fmtGB(s.diskTotal)})`, 100 - (s.diskFree / s.diskTotal) * 100);
  mon('net', '↓ ' + fmtRate(S.netRate.rx), '↑ ' + fmtRate(S.netRate.tx) + ' up', spark(S.netHist, Math.max(...S.netHist, 1024), 'net'));
}
