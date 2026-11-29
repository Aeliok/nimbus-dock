// Popup above the dock: app name, window previews, app menu, tray apps
'use strict';
let cfg, kind = null, data = null, leaveT = 0, trimT = 0;
const pop = $('#pop');
const force = reportSize(pop, (sz) => requestAnimationFrame(() => { api.popSize(sz); sendThumbs(); })); // shown only after the new content has been painted

// live window previews: Windows draws them (DWM thumbnails) into the boxes; a one-off capture only if that isn't available
async function sendThumbs() {
  const boxes = kind === 'previews' ? $$('.pv-img[data-thumb]') : [];
  const items = boxes.map((b) => { const r = b.getBoundingClientRect(); return { hwnd: +b.dataset.thumb, l: r.left, t: r.top, r: r.right, b: r.bottom }; });
  if (await api.popThumbs(items) || !items.length) return;
  const shots = await api.previews(items.map((i) => i.hwnd)).catch(() => ({}));
  for (const b of boxes) if (b.isConnected && shots[b.dataset.thumb]) b.innerHTML = `<img src="${shots[b.dataset.thumb]}" alt="">`;
}

function render() {
  if (kind === 'tip') pop.innerHTML = `<div class="popbox tip">${esc(data.text)}</div>`;
  else if (kind === 'previews') {
    pop.innerHTML = `<div class="popbox pvs">${data.wins.map((w) => `<div class="pv${w.active ? ' active' : ''}" data-hw="${w.hwnd}">
        <div class="row pv-head"><span class="ellip grow">${esc(w.title)}</span><button class="pv-x" data-close="${w.hwnd}">${ico('x', 11)}</button></div>
        <div class="pv-img" data-thumb="${w.hwnd}">${data.icon ? `<img class="pv-ic" src="${data.icon}" alt="">` : ''}</div></div>`).join('')}</div>`;
  } else if (kind === 'menu') {
    const n = data.hwnds.length;
    pop.innerHTML = `<div class="popbox menu">
      ${data.recent?.length ? `<div class="mh">Recent</div>${data.recent.map((f, i) => `<button data-file="${i}" title="${esc(f.path)}">${ico('file', 13)}<span class="ellip">${esc(f.name)}</span></button>`).join('')}<hr>` : ''}
      ${data.actions?.length ? `${data.actions.map(([label], i) => `<button data-run="${i}">${ico('zap', 13)}${esc(label)}</button>`).join('')}<hr>` : ''}
      <button data-act="new">${ico('plus', 13)}${n ? 'New window' : 'Open'}</button>
      <button data-act="pin">${ico('pin', 13)}${data.pinned ? 'Unpin from dock' : 'Pin to dock'}</button>
      ${n ? `<button class="danger" data-act="close">${ico('x', 13)}${n > 1 ? `Close all windows (${n})` : 'Close window'}</button>` : ''}</div>`;
  } else if (kind === 'tray') {
    const cols = Math.min(Math.max(data.length, 1), 6);
    pop.innerHTML = `<div class="popbox trayg" style="grid-template-columns:repeat(${cols}, 32px)">${data.map((t) => `<button class="ti" data-id="${esc(t.id)}" title="${esc(t.tip)}"><img src="${t.icon}" alt=""></button>`).join('')}</div>`;
  }
  force();
}
api.on('pop', (p) => { kind = p.kind; data = p.data; clearTimeout(leaveT); render(); });
// Peek preview: resting on a thumbnail for a moment shows the window on the desktop
let peekT = 0, peeking = 0;
pop.addEventListener('mouseover', (e) => {
  const pv = e.target.closest('[data-hw]'), hw = pv ? +pv.dataset.hw : 0;
  if (hw === peeking) return;
  clearTimeout(peekT);
  if (peeking) { peeking = 0; api.peek(0, false); }
  if (hw) peekT = setTimeout(() => { peeking = hw; api.peek(hw, true); }, 450);
});
pop.addEventListener('mouseleave', () => { clearTimeout(peekT); if (peeking) { peeking = 0; api.peek(0, false); } });
api.on('pop:clear', () => { api.popThumbs([]); clearTimeout(trimT); trimT = setTimeout(api.trimMemory, 8000); clearTimeout(peekT); peeking = 0; kind = null; pop.innerHTML = ''; requestAnimationFrame(() => requestAnimationFrame(api.popCleared)); });
api.on('tray', (t) => { if (kind === 'tray') { data = t; render(); } }); // the tray updates while it's open

pop.addEventListener('click', (e) => {
  const x = e.target.closest('[data-close]');
  if (x) {
    api.helper('winclose', { hwnds: [+x.dataset.close] });
    data.wins = data.wins.filter((w) => w.hwnd !== +x.dataset.close);
    data.wins.length ? render() : api.popHide();
    return;
  }
  const f = e.target.closest('[data-file]');
  if (f) { api.open(data.recent[+f.dataset.file].path); api.popHide(); return; }
  const r = e.target.closest('[data-run]');
  if (r) { api.appsRun(data.exe, data.actions[+r.dataset.run][1]); api.popHide(); return; }
  const pv = e.target.closest('[data-hw]');
  if (pv) {
    // end Peek first, otherwise turning it off afterwards undoes the activation
    clearTimeout(peekT);
    if (peeking) { peeking = 0; api.peek(0, false); }
    api.helper('winact', { hwnd: +pv.dataset.hw, toggle: false });
    api.popHide();
    return;
  }
  const act = e.target.closest('[data-act]')?.dataset.act;
  if (act) {
    if (act === 'new') api.launch(data.path);
    if (act === 'close') api.helper('winclose', { hwnds: data.hwnds });
    if (act === 'pin') {
      api.cfgSet({ pinned: data.pinned
        ? cfg.pinned.filter((p) => p.path.toLowerCase() !== data.path.toLowerCase())
        : [...cfg.pinned, { name: data.name, path: data.path }] });
    }
    api.popHide();
    return;
  }
  const t = e.target.closest('.ti');
  if (t) { api.helper('trayclick', { id: t.dataset.id, button: 'left' }); api.popHide(); }
});
pop.addEventListener('dblclick', (e) => { const t = e.target.closest('.ti'); if (t) api.helper('trayclick', { id: t.dataset.id, button: 'double' }); });
// right click on a tray icon: the app's menu opens and the popup stays
pop.addEventListener('contextmenu', (e) => {
  e.preventDefault();
  const t = e.target.closest('.ti');
  if (t) api.helper('trayclick', { id: t.dataset.id, button: 'right' });
});
// menus and tray (which don't auto-close) close if the mouse stays away for a while
document.addEventListener('mouseleave', () => { clearTimeout(leaveT); leaveT = setTimeout(() => api.popHide(), 2500); });
document.addEventListener('mouseenter', () => clearTimeout(leaveT));

(async () => { cfg = await loadCfg(); api.on('cfg', (c) => { cfg = c; }); })();
