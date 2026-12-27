// Nimbus notification toasts (bottom right, above the dock)
'use strict';
const box = $('#toasts');
const MAX = 3;
// the window hides only after painting the empty box (no stale notifications when it reopens)
let sliding = 0; // while the others slide down the window keeps its size, or it would cut them
const size = () => (sliding ? 0 : box.children.length ? api.toastSize({ w: Math.ceil(box.offsetWidth), h: Math.ceil(box.offsetHeight) }) : requestAnimationFrame(() => requestAnimationFrame(() => { if (!box.children.length) api.toastSize({ w: 0, h: 0 }); })));
new ResizeObserver(size).observe(box);

function close(t) {
  if (t.classList.contains('out')) return;
  t.classList.add('out');
  setTimeout(() => {
    // the box hangs from the bottom of the window: the toasts above glide down into the free place
    const above = [...box.children].slice(0, [...box.children].indexOf(t)), was = above.map((x) => x.getBoundingClientRect().top);
    sliding++;
    t.remove();
    const moves = above.map((x, i) => x.animate([{ transform: `translateY(${was[i] - x.getBoundingClientRect().top}px)` }, { transform: 'none' }], { duration: 300, easing: 'cubic-bezier(.3, .7, .1, 1)' }).finished.catch(() => {}));
    Promise.all(moves).then(() => { sliding--; size(); });
  }, 220);
}
api.on('toast', (n) => {
  const t = el(`<div class="toast">
      <span class="note-ic">${esc((n.app || '?')[0])}</span>
      <div class="col grow" style="gap:1px;min-width:0">
        <span class="sub ellip">${esc(n.app)}</span>
        <b class="ellip">${esc(n.title)}</b><span class="note-b">${esc(n.body)}</span>
      </div>
      <button class="pv-x" title="Close">${ico('x', 14)}</button></div>`);
  if (n.appId) api.startIcon(n.appId).then((u) => crisp(u, 32)).then((u) => { if (u) $('.note-ic', t).innerHTML = `<img src="${u}" alt="">`; });
  let timer = setTimeout(() => close(t), 6000);
  t.onmouseenter = () => clearTimeout(timer);
  t.onmouseleave = () => { timer = setTimeout(() => close(t), 2500); };
  t.onclick = (e) => {
    if (!e.target.closest('.pv-x')) { if (n.appId) api.startLaunch(n.appId); else api.openPanel('notifs'); }
    close(t);
  };
  box.prepend(t);
  $$('.toast', box).filter((x) => !x.classList.contains('out')).slice(MAX).forEach(close);
  size();
});
loadCfg();
