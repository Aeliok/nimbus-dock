// Notifiche a comparsa di Nimbus (in basso a destra, sopra il dock)
'use strict';
const box = $('#toasts');
const MAX = 3;
// la finestra si nasconde solo dopo aver disegnato il riquadro vuoto (niente notifiche vecchie alla riapertura)
const size = () => (box.children.length ? api.toastSize({ w: Math.ceil(box.offsetWidth), h: Math.ceil(box.offsetHeight) }) : requestAnimationFrame(() => requestAnimationFrame(() => { if (!box.children.length) api.toastSize({ w: 0, h: 0 }); })));
new ResizeObserver(size).observe(box);

function close(t) {
  if (t.classList.contains('out')) return;
  t.classList.add('out');
  setTimeout(() => { t.remove(); size(); }, 300);
}
api.on('toast', (n) => {
  const t = el(`<div class="toast">
      <span class="note-ic">${esc((n.app || '?')[0])}</span>
      <div class="col grow" style="gap:1px;min-width:0">
        <span class="sub ellip">${esc(n.app)}</span>
        <b class="ellip">${esc(n.title)}</b><span class="note-b">${esc(n.body)}</span>
      </div>
      <button class="pv-x" title="Chiudi">${ico('x', 11)}</button></div>`);
  if (n.appId) api.startIcon(n.appId).then((u) => { if (u) $('.note-ic', t).innerHTML = `<img src="${u}" alt="">`; });
  let timer = setTimeout(() => close(t), 6000);
  t.onmouseenter = () => clearTimeout(timer);
  t.onmouseleave = () => { timer = setTimeout(() => close(t), 2500); };
  t.onclick = (e) => {
    if (!e.target.closest('.pv-x')) { if (n.appId) api.startLaunch(n.appId); else api.openPanel('notifs'); }
    close(t);
  };
  box.prepend(t);
  $$('.toast', box).slice(MAX).forEach((x) => x.remove());
  size();
});
loadCfg();
