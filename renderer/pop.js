// Popup sopra il dock: nome dell'app, anteprime delle finestre, menu dell'app, app nella tray
'use strict';
let cfg, kind = null, data = null, leaveT = 0;
const pop = $('#pop');
const force = reportSize(pop, (sz) => requestAnimationFrame(() => api.popSize(sz))); // si mostra dopo aver disegnato il contenuto nuovo

function render() {
  if (kind === 'tip') pop.innerHTML = `<div class="popbox tip">${esc(data.text)}</div>`;
  else if (kind === 'previews') {
    pop.innerHTML = `<div class="popbox pvs">${data.wins.map((w) => `<div class="pv${w.active ? ' active' : ''}" data-hw="${w.hwnd}">
        <div class="row pv-head"><span class="ellip grow">${esc(w.title)}</span><button class="pv-x" data-close="${w.hwnd}">${ico('x', 11)}</button></div>
        <div class="pv-img">${w.thumb ? `<img src="${w.thumb}" alt="">` : data.icon ? `<img class="pv-ic" src="${data.icon}" alt="">` : ''}</div></div>`).join('')}</div>`;
  } else if (kind === 'menu') {
    const n = data.hwnds.length;
    pop.innerHTML = `<div class="popbox menu">
      ${data.recent?.length ? `<div class="mh">Recenti</div>${data.recent.map((f, i) => `<button data-file="${i}" title="${esc(f.path)}">${ico('file', 13)}<span class="ellip">${esc(f.name)}</span></button>`).join('')}<hr>` : ''}
      ${data.actions?.length ? `${data.actions.map(([label], i) => `<button data-run="${i}">${ico('zap', 13)}${esc(label)}</button>`).join('')}<hr>` : ''}
      <button data-act="new">${ico('plus', 13)}${n ? 'Nuova finestra' : 'Apri'}</button>
      <button data-act="pin">${ico('pin', 13)}${data.pinned ? 'Rimuovi dal dock' : 'Aggiungi al dock'}</button>
      ${n ? `<button class="danger" data-act="close">${ico('x', 13)}${n > 1 ? `Chiudi tutte le finestre (${n})` : 'Chiudi finestra'}</button>` : ''}</div>`;
  } else if (kind === 'tray') {
    const cols = Math.min(Math.max(data.length, 1), 6);
    pop.innerHTML = `<div class="popbox trayg" style="grid-template-columns:repeat(${cols}, 32px)">${data.map((t) => `<button class="ti" data-id="${esc(t.id)}" title="${esc(t.tip)}"><img src="${t.icon}" alt=""></button>`).join('')}</div>`;
  }
  force();
}
api.on('pop', (p) => { kind = p.kind; data = p.data; clearTimeout(leaveT); render(); });
// anteprima Peek: restando un attimo su una miniatura la finestra compare sul desktop
let peekT = 0, peeking = 0;
pop.addEventListener('mouseover', (e) => {
  const pv = e.target.closest('[data-hw]'), hw = pv ? +pv.dataset.hw : 0;
  if (hw === peeking) return;
  clearTimeout(peekT);
  if (peeking) { peeking = 0; api.peek(0, false); }
  if (hw) peekT = setTimeout(() => { peeking = hw; api.peek(hw, true); }, 450);
});
pop.addEventListener('mouseleave', () => { clearTimeout(peekT); if (peeking) { peeking = 0; api.peek(0, false); } });
api.on('pop:clear', () => { clearTimeout(peekT); peeking = 0; kind = null; pop.innerHTML = ''; requestAnimationFrame(() => requestAnimationFrame(api.popCleared)); });
api.on('tray', (t) => { if (kind === 'tray') { data = t; render(); } }); // la tray si aggiorna mentre è aperta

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
  if (pv) { api.helper('winact', { hwnd: +pv.dataset.hw, toggle: false }); api.popHide(); return; }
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
// tasto destro su un'icona della tray: si apre il menu dell'app e il popup resta lì
pop.addEventListener('contextmenu', (e) => {
  e.preventDefault();
  const t = e.target.closest('.ti');
  if (t) api.helper('trayclick', { id: t.dataset.id, button: 'right' });
});
// menu e tray (che non si chiudono da soli) si chiudono se il mouse resta fuori a lungo
document.addEventListener('mouseleave', () => { clearTimeout(leaveT); leaveT = setTimeout(() => api.popHide(), 2500); });
document.addEventListener('mouseenter', () => clearTimeout(leaveT));

(async () => { cfg = await loadCfg(); api.on('cfg', (c) => { cfg = c; }); })();
