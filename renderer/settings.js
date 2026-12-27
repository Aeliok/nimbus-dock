// Power, settings, updates
'use strict';

// ================================================================ power
let confirmT = 0, confirmAt = 0;
const CONFIRM_MS = 450;
const shutAt = () => {
  const { at = 0, asked = 0 } = JSON.parse(localStorage.shutdown || '{}');
  return at > Date.now() && !(S.stats && Date.now() - asked > S.stats.uptime * 1000) ? at : 0;
};
function renderPower() {
  const box = tabEl.power;
  const acts = [['shutdown', 'power', 'Shut down', true], ['restart', 'restart', 'Restart', true], ['sleep', 'moon', 'Sleep'], ['lock', 'lock', 'Lock'], ['logout', 'logout', 'Sign out', true]];
  const off = shutAt(), up = S.stats ? uptimeStr(S.stats.uptime) : '…';
  box.innerHTML = `<div class="card pw">${acts.map(([a, i, l]) => `<button class="pwb" data-pw="${a}"><span class="c">${ico(i, 26)}</span><span>${l}</span></button>`).join('')}</div>
    <div class="card pw-info"><div><b>Shut down later</b><div class="sub">${off ? `The PC turns off at ${timeOf(off)}` : 'The PC turns off by itself'}</div></div>
      <div class="row">${off ? '<button class="chip blue" data-pwc>Cancel</button>' : [30, 60, 120].map((m) => `<button class="chip" data-pws="${m}">${m < 60 ? m + ' min' : m / 60 + ' h'}</button>`).join('')}</div>
      <div class="sub">On for ${up}</div></div>`;
  $$('[data-pw]', box).forEach((b) => {
    const needConfirm = acts.find((x) => x[0] === b.dataset.pw)[3];
    b.onclick = () => {
      if (needConfirm && !b.classList.contains('confirm')) {
        $$('.pwb.confirm').forEach((x) => { x.classList.remove('confirm'); x.lastChild.textContent = x.dataset.l; });
        b.dataset.l = b.lastChild.textContent;
        b.classList.add('confirm'); b.lastChild.textContent = 'Confirm';
        confirmAt = performance.now();
        clearTimeout(confirmT); confirmT = setTimeout(renderPower, 3000);
        return;
      }
      if (needConfirm && performance.now() - confirmAt < CONFIRM_MS) return;
      clearTimeout(confirmT);
      closePanel();
      api.power(b.dataset.pw);
    };
  });
  $$('[data-pws]', box).forEach((b) => { b.onclick = () => { api.power('schedule', +b.dataset.pws); localStorage.shutdown = JSON.stringify({ at: Date.now() + b.dataset.pws * 60000, asked: Date.now() }); renderPower(); }; });
  $('[data-pwc]', box)?.addEventListener('click', () => { api.power('cancel'); localStorage.removeItem('shutdown'); renderPower(); });
  if (!S.stats) pollStats().then(() => S.stats && S.tab === 'power' && renderPower()); // only once they're there: it would go round for ever
}

// ================================================================ settings
// settings in four sections; the Windows one has Safe mode, which turns off everything Nimbus changes in Windows
const SET_SECS = [['look', 'Look', 'brush'], ['dock', 'Dock', 'dock'], ['windows', 'Windows', 'win'], ['general', 'General', 'settings']];
function renderSettings() {
  const c = S.cfg, sec = S.setSec || 'look', safe = !!c.safeMode;
  const line = (l, sub, body, cls = '') => `<div class="setr ${cls}"><div class="n">${l}${sub ? `<span class="sub">${sub}</span>` : ''}</div>${body}</div>`;
  const seg = (key, l, opts, sub) => line(l, sub, `<div class="seg" data-key="${key}">${opts.map(([v, o]) => `<button data-v="${v}" class="${String(c[key]) === String(v) ? 'on' : ''}">${o}</button>`).join('')}</div>`);
  const sw = (key, l, sub, cls) => line(l, sub, `<button class="sw ${c[key] !== false ? 'on' : ''}" data-sw="${key}" aria-label="${l}"></button>`, cls);
  const off = safe ? 'off' : '';
  const html = {
    look: seg('layout', 'Layout', [['floating', 'Floating'], ['notch', 'Notch']])
      + seg('theme', 'Theme', [['nimbus', 'Nimbus'], ['glass', 'Dark glass'], ['glasslight', 'Light glass']])
      + seg('material', 'Material', [['solid', 'Solid'], ['smoked', 'Smoked glass'], ['album', 'Album art']])
      + seg('iconTheme', 'App icons', [['original', 'Original'], ['themed', 'Themed'], ['glyph', 'Glyph'], ['outline', 'Outline']])
      + seg('controls', 'Buttons and sliders', [['icons', 'Like icons'], ['original', 'Original'], ['themed', 'Themed'], ['glyph', 'Glyph'], ['outline', 'Outline']])
      + seg('accent', 'Accent color', [['blue', 'Blue'], ['wallpaper', 'From wallpaper']])
      + seg('corners', 'Corners', [['rounded', 'Rounded'], ['square', 'Square']])
      + seg('scale', 'Size', [[0.9, '90%'], [1, '100%'], [1.15, '115%'], [1.3, '130%']]),
    dock: seg('visibility', 'Show the dock', [['smart', 'Hide behind apps'], ['always', 'Always'], ['hover', 'On hover']])
      + line('Apps and folders', 'You can also drag them onto the dock', '<div class="row"><button class="chip" data-addapp>Add app</button><button class="chip" data-addstack>Add folder</button></div>')
      + sw('island', 'Dynamic Island', 'Volume, timer, events, devices') + sw('snapEdge', 'Attach to the screen edge') + sw('reserveSpace', 'Keep maximized windows above the dock') + sw('multiMonitor', 'A dock on every screen'),
    windows: sw('safeMode', 'Safe mode', 'Nimbus changes nothing in Windows: taskbar, Start, keys, volume pop-up and banners come back. Turn it on if something misbehaves.')
      + sw('hideTaskbar', 'Replace the Windows taskbar', '', off) + sw('kbHook', 'Windows key opens Nimbus', '', off) + sw('explorerHook', 'Windows key in games and admin apps too', 'A small hook inside Explorer', off)
      + sw('winKeys', 'Win+S, Win+A, Win+N, Win+V open Nimbus', '', off) + sw('osd', 'Replace the Windows volume pop-up', '', off) + sw('nimbusBanners', 'Notifications in Nimbus popups', '', off) + sw('clickRescue', 'Catch clicks Windows misses', '', off)
      + line('Nimbus', '<span data-hstat>…</span>', '<div class="row"><button class="chip" data-hlog>Open log</button><button class="chip" data-restart>Restart</button><button class="chip" data-quit>Quit</button></div>'),
    general: sw('autostart', 'Ready when Windows starts', 'In place of the taskbar, from sign-in')
      + line('Weather city', 'Empty: found automatically', `<input class="txt" data-city value="${esc(c.city)}" placeholder="E.g. Milan">`)
      + line('Calendars', 'Secret iCal addresses from Google or Outlook, one per line', `<textarea class="txt" data-ics rows="2" spellcheck="false" placeholder="https://calendar.google.com/calendar/ical/…/basic.ics">${esc(c.icsUrls.join('\n'))}</textarea>`)
      + line('Settings backup', '<span data-cmsg></span>', '<div class="row"><button class="chip" data-cexp>Export</button><button class="chip" data-cimp>Import</button></div>')
      + line('Updates', '<span data-ustat>…</span>', '<button class="chip" data-uact hidden></button>'),
  };
  const box = $('.set'), at = box.dataset.sec === sec ? $('.setl', box)?.scrollTop || 0 : 0;
  box.dataset.sec = sec;
  box.innerHTML = `<nav class="side">${SET_SECS.map(([id, l, i]) => `<button data-sec="${id}" class="${id === sec ? 'on' : ''}">${ico(i, 17)}${l}</button>`).join('')}</nav><div class="card setl">${html[sec]}</div>`;
  $('.setl', box).scrollTop = at;
  $$('.set [data-sec]').forEach((b) => { b.onclick = () => { S.setSec = b.dataset.sec; renderSettings(); }; });
  const on = (sel, fn) => { const x = $(sel); if (x) fn(x); };
  api.helperRunning().then((run) => on('[data-hstat]', (x) => { x.textContent = !run ? 'Not active' : safe ? 'Safe mode' : 'Active'; }));
  if (sec === 'general') api.updateGet().then(renderUpdate);
  on('[data-hlog]', (x) => { x.onclick = async () => api.open(await api.logPath()); });
  $$('.set [data-key]').forEach((sg) => sg.addEventListener('click', (e) => {
    const b = e.target.closest('button');
    if (!b) return;
    const key = sg.dataset.key;
    saveCfg({ [key]: key === 'scale' ? +b.dataset.v : b.dataset.v }); renderSettings();
  }));
  $$('.set [data-sw]').forEach((b) => { b.onclick = () => { saveCfg({ [b.dataset.sw]: S.cfg[b.dataset.sw] === false }); renderSettings(); }; });
  on('[data-city]', (city) => city.addEventListener('change', () => saveCfg({ city: city.value.trim() }).then(() => loadWeather(true))));
  on('[data-addapp]', (x) => { x.onclick = async () => addApps(await withDialog(api.pickApps)); });
  on('[data-quit]', (x) => { x.onclick = () => api.quit(); });
  on('[data-addstack]', (x) => { x.onclick = () => addStackFolder(); });
  on('[data-restart]', (x) => { x.onclick = () => api.restart(); });
  on('[data-ics]', (ics) => ics.addEventListener('change', () => saveCfg({ icsUrls: ics.value.split(/\s+/).filter((u) => /^(https?|webcal):\/\//i.test(u)) }).then(loadEvents)));
  on('[data-cexp]', (x) => { x.onclick = async () => { const ok = await withDialog(api.cfgExport), n = $('[data-cmsg]'); if (n) n.textContent = ok ? 'Saved' : ''; }; });
  on('[data-cimp]', (x) => { x.onclick = async () => { const ok = await withDialog(api.cfgImport), n = $('[data-cmsg]'); if (!ok && n) n.textContent = 'Nothing imported'; }; });
}

// ================================================================ updates
api.on('update', renderUpdate);
function renderUpdate(u) {
  const st = $('[data-ustat]'), b = $('[data-uact]');
  if (!st || !u) return;
  const txt = {
    idle: `Version ${u.version}`, source: `Version ${u.version} · runs from its folder, no automatic updates`, local: `Version ${u.version} · installed on this PC`, checking: 'Checking…', latest: `Version ${u.version} · up to date`,
    download: `Downloading ${u.next}… ${u.pct || 0}%`, ready: `${u.next} is ready`, error: `Version ${u.version} · check failed`,
  };
  st.textContent = txt[u.state] || `Version ${u.version}`;
  st.title = u.msg || '';
  b.hidden = ['checking', 'download', 'source', 'local'].includes(u.state); // source: nothing it could check
  b.textContent = u.state === 'ready' ? 'Restart and update' : 'Check';
  b.onclick = () => (u.state === 'ready' ? api.updateInstall() : api.updateCheck());
}
