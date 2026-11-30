// Popup above the dock: app name, window previews, app menu, tray apps
'use strict';
let cfg, kind = null, data = null, leaveT = 0, trimT = 0;
const pop = $('#pop');
const force = reportSize(pop, (sz) => requestAnimationFrame(() => { api.popSize(sz); sendThumbs(); })); // shown only after the new content has been painted

// live window previews: Windows draws them (DWM thumbnails) into the boxes; a one-off capture only if that isn't available
async function sendThumbs() {
  if (pop.firstElementChild?.classList.contains('swap')) await new Promise((r) => setTimeout(r, 90)); // let the new box fade in first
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
        <div class="pv-img" data-thumb="${w.hwnd}">${data.icon ? `<img class="pv-ic" src="${data.icon}" alt="">` : ''}</div></div>`).join('')}</div>`;
  } else if (kind === 'menu') {
    const n = data.hwnds.length;
    pop.innerHTML = `<div class="popbox menu">
      ${data.recent?.length ? `<div class="mh">Recent</div>${data.recent.map((f, i) => `<button data-file="${i}" title="${esc(f.path)}">${ico('file', 13)}<span class="ellip">${esc(f.name)}</span></button>`).join('')}<hr>` : ''}
      ${data.actions?.length ? `${data.actions.map(([label], i) => `<button data-run="${i}">${ico('zap', 13)}${esc(label)}</button>`).join('')}<hr>` : ''}
      ${data.snapHw ? `<div class="snaps">${[['left', 'snapl', 'Left half'], ['right', 'snapr', 'Right half'], ['max', 'snapmax', 'Maximize'], ['next', 'snapnext', 'Other screen']].map(([w, i, t]) => `<button data-snap="${w}" title="${t}">${ico(i, 15)}</button>`).join('')}</div><hr>` : ''}
      <button data-act="new">${ico('plus', 13)}${n ? 'New window' : 'Open'}</button>
      <button data-act="pin">${ico('pin', 13)}${data.pinned ? 'Unpin from dock' : 'Pin to dock'}</button>
      ${n ? `<button class="danger" data-act="close">${ico('x', 13)}${n > 1 ? `Close all windows (${n})` : 'Close window'}</button>` : ''}</div>`;
  } else if (kind === 'startctx') {
    pop.innerHTML = `<div class="popbox menu">
      <button data-sc="pin">${ico('pin', 13)}${data.pinned ? 'Unpin from dock' : 'Pin to dock'}</button>
      <button data-sc="open">${ico('plus', 13)}Open</button>
      ${data.file ? `<button data-sc="loc">${ico('folder', 13)}Open file location</button>` : ''}</div>`;
  } else if (kind === 'stack') {
    pop.innerHTML = `<div class="popbox stackp">
      <div class="row stk-h"><b class="ellip grow">${esc(data.name)}</b><button class="chip" data-sopen>${ico('folder', 12)} Open</button><button class="chip" data-sremove title="Remove from the dock">${ico('x', 12)}</button></div>
      <div class="stk-grid">${data.items.length ? data.items.map((f, i) => `<button class="stk" data-si="${i}" draggable="true" title="${esc(f.name)}">${f.icon ? `<img src="${f.icon}" alt="">` : ico('file', 22)}<span>${esc(f.name)}</span></button>`).join('') : '<div class="sub">Empty folder</div>'}</div></div>`;
  } else if (kind === 'peek') {
    const d = data, size = d.kind === 'folder' ? `${d.count} items` : fmtSize(d.size);
    const body = d.kind === 'image' ? `<img src="${esc(d.url)}" alt="">`
      : d.kind === 'video' ? `<video src="${esc(d.url)}" autoplay muted loop playsinline></video>`
      : d.kind === 'audio' ? `<div class="pk-ic">${d.icon ? `<img src="${d.icon}" alt="">` : ''}</div><audio src="${esc(d.url)}" controls autoplay></audio>`
      : d.kind === 'text' ? `<pre>${esc(d.text)}</pre>`
      : `<div class="pk-ic">${d.icon ? `<img src="${d.icon}" alt="">` : ico('file', 40)}</div>`;
    pop.innerHTML = `<div class="popbox peekp kind-${d.kind}"><div class="pk-body">${body}</div>
      <div class="row pk-f"><b class="ellip grow">${esc(d.name)}</b><span class="sub">${size}</span><button class="chip" data-popen>Open</button></div></div>`;
    $$('img, video', pop).forEach((m) => m.addEventListener(m.tagName === 'IMG' ? 'load' : 'loadedmetadata', force));
  } else if (kind === 'tray') {
    const cols = Math.min(Math.max(data.length, 1), 6);
    pop.innerHTML = `<div class="popbox trayg" style="grid-template-columns:repeat(${cols}, 32px)">${data.map((t) => `<button class="ti" data-id="${esc(t.id)}" title="${esc(t.tip)}"><img src="${t.icon}" alt=""></button>`).join('')}</div>`;
  }
  force();
}
const pvSig = (d) => d.wins.map((w) => w.hwnd + ':' + w.title + ':' + !!w.active).join('|');
api.on('pop', (p) => {
  const prev = kind === 'previews' ? data : null;
  clearTimeout(leaveT);
  // the same app's previews again (its windows changed a little, or just a refresh): leave them alone if nothing changed
  if (prev && p.kind === 'previews' && prev.path === p.data.path) {
    if (pvSig(prev) === pvSig(p.data)) return;
    kind = p.kind; data = p.data; render(); return;
  }
  const swap = !!prev && p.kind === 'previews'; // another app: the old previews must not show at the new place
  if (swap) api.popThumbs([]);
  kind = p.kind; data = p.data;
  render();
  pop.firstElementChild?.classList.toggle('swap', swap);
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
api.on('pop:clear', () => { api.popThumbs([]); clearTimeout(trimT); trimT = setTimeout(api.trimMemory, 8000); clearTimeout(peekT); peeking = 0; kind = null; pop.innerHTML = ''; requestAnimationFrame(() => requestAnimationFrame(api.popCleared)); });
api.on('tray', (t) => { if (kind === 'tray') { data = t; render(); } }); // the tray updates while it's open

pop.addEventListener('click', (e) => {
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
  const sc = e.target.closest('[data-sc]')?.dataset.sc;
  if (sc) {
    if (sc === 'pin') api.cfgSet({ pinned: data.pinned ? cfg.pinned.filter((p) => p.path.toLowerCase() !== data.path.toLowerCase()) : [...cfg.pinned, { name: data.name, path: data.path }] });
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
  if (e.target.closest('[data-sremove]')) { api.cfgSet({ stacks: (cfg.stacks || []).filter((x) => x !== data.path) }); api.popHide(); return; }
  if (e.target.closest('[data-popen]')) { api.open(data.path); api.popHide(); return; }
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
// files in a Stack can be dragged out (into Explorer, After Effects, a chat…)
pop.addEventListener('dragstart', (e) => { const s = e.target.closest('[data-si]'); if (s) { e.preventDefault(); api.shelfDrag(data.items[+s.dataset.si].path); } });
function fmtSize(b) { return b < 1024 ? b + ' B' : b < 1048576 ? (b / 1024).toFixed(0) + ' KB' : b < 1073741824 ? (b / 1048576).toFixed(1) + ' MB' : (b / 1073741824).toFixed(2) + ' GB'; }
// menus and tray (which don't auto-close) close if the mouse stays away for a while
document.addEventListener('mouseleave', () => { clearTimeout(leaveT); leaveT = setTimeout(() => api.popHide(), 2500); });
document.addEventListener('mouseenter', () => clearTimeout(leaveT));

(async () => { cfg = await loadCfg(); api.on('cfg', (c) => { cfg = c; }); })();
