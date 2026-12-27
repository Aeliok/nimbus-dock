// Popup above the dock: app name, window previews, app menu, tray apps
'use strict';
let cfg, kind = null, data = null, leaveT = 0, trimT = 0;
const pop = $('#pop');
const force = reportSize(pop, (sz) => requestAnimationFrame(() => { api.popSize(sz); sendThumbs(); })); // shown only after the new content has been painted

// live window previews: Windows draws them (DWM thumbnails) into the boxes; a one-off capture only if that isn't available
async function sendThumbs() {
  const box = pop.firstElementChild;
  if (box) await Promise.all(box.getAnimations().map((a) => a.finished.catch(() => {}))); // the box lands first: its thumbnails go exactly where it stops
  if (pop.firstElementChild !== box || closing) return; // replaced or closed meanwhile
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
        <div class="pv-head ellip">${esc(w.title)}</div>
        <div class="pv-img" data-thumb="${w.hwnd}">${data.icon ? `<img class="pv-ic" data-css="40" src="${data.icon}" alt="">` : ''}</div></div>`).join('')}</div>`;
  } else if (kind === 'menu') {
    const n = data.hwnds.length;
    pop.innerHTML = `<div class="popbox menu">
      ${data.recent?.length ? `<div class="mh">Recent</div>${data.recent.map((f, i) => `<button data-file="${i}" title="${esc(f.path)}">${ico('file', 17)}<span class="ellip">${esc(f.name)}</span></button>`).join('')}<hr>` : ''}
      ${data.actions?.length ? `${data.actions.map(([label], i) => `<button data-run="${i}">${ico('zap', 17)}${esc(label)}</button>`).join('')}<hr>` : ''}
      ${data.snapHw ? `<div class="snaps">${[['left', 'snapl', 'Left half'], ['right', 'snapr', 'Right half'], ['max', 'snapmax', 'Maximize'], ['next', 'snapnext', 'Other screen']].map(([w, i, t]) => `<button data-snap="${w}" title="${t}">${ico(i, 20)}</button>`).join('')}</div><hr>` : ''}
      <button data-act="new">${ico('plus', 17)}${n ? 'New window' : 'Open'}</button>
      <button data-act="pin">${ico('pin', 17)}${data.pinned ? 'Unpin from dock' : 'Pin to dock'}</button>
      ${n ? `<button class="danger" data-act="close">${ico('x', 17)}${n > 1 ? `Close all windows (${n})` : 'Close window'}</button>` : ''}</div>`;
  } else if (kind === 'startctx') {
    pop.innerHTML = data.moving ? `<div class="popbox menu"><div class="mh">Move to</div>${data.cats.map((c) => `<button data-tocat="${c}">${ico(c === data.cat ? 'check' : '', 17)}${c}</button>`).join('')}</div>` : `<div class="popbox menu">
      ${data.id ? `<button data-sc="start">${ico('win', 17)}${data.inStart ? 'Unpin from Start' : 'Pin to Start'}</button>` : ''}
      <button data-sc="pin">${ico('pin', 17)}${data.pinned ? 'Unpin from dock' : 'Pin to dock'}</button>
      <button data-sc="open">${ico('plus', 17)}Open</button>
      ${data.cat ? `<button data-sc="move">${ico('widgets', 17)}Move to…<span class="grow"></span><span class="sub">${data.cat}</span></button>` : ''}
      ${data.file ? `<button data-sc="loc">${ico('folder', 17)}Open file location</button>` : ''}</div>`;
  } else if (kind === 'stack') {
    pop.innerHTML = `<div class="popbox stackp">
      <div class="row stk-h"><b class="ellip grow">${esc(data.name)}${data.total > data.items.length ? ` <span class="sub">${data.items.length} of ${data.total}</span>` : ''}</b><button class="chip" data-sopen>${ico('folder', 15)} Open</button><button class="chip" data-sremove title="Remove from the dock">${ico('x', 15)}</button></div>
      <div class="stk-grid">${data.items.length ? data.items.map((f, i) => `<button class="stk" data-si="${i}" draggable="true" title="${esc(f.name)}">${f.icon ? `<img${f.thumb ? ' class="th"' : ' data-css="36"'} src="${f.icon}" alt="">` : ico('file', 28)}<span>${esc(f.name)}</span></button>`).join('') : '<div class="sub">Empty folder</div>'}</div></div>`;
  } else if (kind === 'tray') {
    const cols = Math.min(Math.max(data.length, 1), 6);
    pop.innerHTML = `<div class="popbox trayg" style="grid-template-columns:repeat(${cols}, 34px)">${data.map((t) => `<button class="ti" data-id="${esc(t.id)}" title="${esc(t.tip)}"><img data-css="20" src="${t.icon}" alt=""></button>`).join('')}</div>`;
  }
  sharpen(pop);
  force();
}
let closing = 0; // the popup is fading out
const pvSig = (d) => d.wins.map((w) => w.hwnd + ':' + w.title + ':' + !!w.active).join('|');
api.on('pop', (p) => {
  const prev = kind === 'previews' ? data : null, fresh = kind === null;
  clearTimeout(closing); closing = 0;
  clearTimeout(leaveT);
  // the app's recent files arrived with the mouse already on its menu: nothing moves under the finger
  if (kind === 'menu' && p.kind === 'menu' && data.path === p.data.path && pop.matches(':hover')) return;
  // the same app's previews again (its windows changed a little, or just a refresh): leave them alone if nothing changed
  if (prev && p.kind === 'previews' && prev.path === p.data.path) {
    if (pvSig(prev) === pvSig(p.data)) return;
    kind = p.kind; data = p.data; render(); return;
  }
  const swap = !!prev && p.kind === 'previews'; // another app: the old previews must not show at the new place
  if (swap) api.popThumbs([]);
  kind = p.kind; data = p.data;
  render();
  if (swap || fresh) pop.firstElementChild?.classList.add(swap ? 'swap' : 'in'); // a refresh of what's already open doesn't play again
});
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
api.on('pop:clear', () => {
  clearTimeout(trimT); trimT = setTimeout(api.trimMemory, 8000); clearTimeout(peekT); peeking = 0; kind = null;
  pop.firstElementChild?.classList.add('out');
  clearTimeout(closing);
  closing = setTimeout(() => { closing = 0; api.popThumbs([]); pop.innerHTML = ''; requestAnimationFrame(() => requestAnimationFrame(() => { if (kind === null) api.popCleared(); })); }, 130);
});
api.on('tray', (t) => { if (kind === 'tray') { data = t; render(); } }); // the tray updates while it's open

const togglePin = () => api.cfgSet({ pinned: data.pinned ? cfg.pinned.filter((p) => p.path.toLowerCase() !== data.path.toLowerCase()) : [...cfg.pinned, { name: data.name, path: data.path }] });
pop.addEventListener('click', (e) => {
  const f = e.target.closest('[data-file]');
  if (f) { api.open(data.recent[+f.dataset.file].path); api.popHide(); return; }
  const r = e.target.closest('[data-run]');
  if (r) { api.appsRun(data.exe, data.actions[+r.dataset.run][1]); api.popHide(); return; }
  const pv = e.target.closest('[data-hw]');
  if (pv) {
    // the helper brings the window forward and only then ends Peek (no flash of the other windows)
    clearTimeout(peekT); peeking = 0;
    api.helper('winact', { hwnd: +pv.dataset.hw, toggle: false });
    api.popHide();
    return;
  }
  const sc = e.target.closest('[data-sc]')?.dataset.sc;
  if (sc === 'move') { data = { ...data, moving: true }; render(); return; }
  const to = e.target.closest('[data-tocat]')?.dataset.tocat;
  if (to) { api.cfgSet({ startCats: { ...cfg.startCats, [data.id]: to } }); api.popHide(); return; }
  if (sc) {
    if (sc === 'start') api.cfgSet({ startPins: data.inStart ? cfg.startPins.filter((x) => x !== data.id) : [...cfg.startPins, data.id] });
    if (sc === 'pin') togglePin();
    if (sc === 'open') (data.id ? api.startLaunch(data.id) : api.launch(data.path));
    if (sc === 'loc') api.showInFolder(data.path);
    api.popHide();
    return;
  }
  const sn = e.target.closest('[data-snap]');
  if (sn) { api.helper('winsnap', { hwnd: data.snapHw, where: sn.dataset.snap }); api.popHide(); return; }
  const si = e.target.closest('[data-si]');
  if (si) { api.open(data.items[+si.dataset.si].path); api.popHide(); return; }
  if (e.target.closest('[data-sopen]')) { api.open(data.path); api.popHide(); return; }
  if (e.target.closest('[data-sremove]')) { api.cfgSet({ stacks: cfg.stacks.filter((x) => x !== data.path) }); api.popHide(); return; }
  const act = e.target.closest('[data-act]')?.dataset.act;
  if (act) {
    if (act === 'new') api.launch(data.path);
    if (act === 'close') api.helper('winclose', { hwnds: data.hwnds });
    if (act === 'pin') togglePin();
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
// files in a Stack can be dragged out (into Explorer, After Effects, a chat…)
pop.addEventListener('dragstart', (e) => { const s = e.target.closest('[data-si]'); if (s) { e.preventDefault(); api.fileDrag(data.items[+s.dataset.si].path); } });
// menus and tray (which don't auto-close) close if the mouse stays away for a while
document.addEventListener('mouseleave', () => { clearTimeout(leaveT); leaveT = setTimeout(() => api.popHide(), 2500); });
document.addEventListener('mouseenter', () => clearTimeout(leaveT));

(async () => { cfg = await loadCfg(); api.on('cfg', (c) => { cfg = c; }); })();
