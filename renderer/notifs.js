// Notifications
'use strict';

// ================================================================ notifications (Windows notification center database)
const appNames = new Map();
const appLabel = (id) => appNames.get(id) || prettyApp(id);
let notesRead = '';
async function pollNotifs() {
  const list = await api.helper('notifs').catch(() => null);
  if (!list) return;
  const sig = list.map((n) => [n.id, n.time, n.xml?.length]).join('|') + '#' + [S.cfg.notifSeen, S.cfg.dismissedNotifs.at(-1)];
  if (sig === notesRead) { if (S.mode === 'panel' && S.tab === 'notifs') renderNotifs(); return; }
  notesRead = sig;
  if (!S.notifAppsLogged && S.primary) { S.notifAppsLogged = true; api.log('apps in the notification list: ' + [...new Set(list.map((n) => n.app))].join(', ')); }
  const hidden = new Set(S.cfg.dismissedNotifs);
  S.notifs = list.filter((n) => !hidden.has(n.id)).map(parseNote).filter((n) => n.title || n.body);
  const newest = S.notifs.reduce((m, n) => Math.max(m, n.id), 0);
  noteBadge(newest > S.cfg.notifSeen);
  // popups for notifications that arrived since Nimbus started
  if (S.lastToastId == null) S.lastToastId = newest;
  else if (newest > S.lastToastId) {
    const fresh = S.notifs.filter((n) => n.id > S.lastToastId).reverse();
    S.lastToastId = newest;
    // with Do not disturb on (from here or from Windows) they only wait in the list
    if (S.cfg.nimbusBanners && !S.cfg.safeMode && S.primary && !(await api.helper('dndget').catch(() => false))) fresh.forEach((n) => api.toastShow({ ...n, app: appLabel(n.appId) }));
  }
  if (S.mode === 'panel' && S.tab === 'notifs') { renderNotifs(); markNotifsSeen(); }
  updateDock(); // unread badges on the icons
}
const noteBadge = (on) => { for (const b of [$('#notifBtn'), $('[data-tab="notifs"]')]) b.classList.toggle('badge', on); };
function markNotifsSeen() {
  const newest = S.notifs.reduce((m, n) => Math.max(m, n.id), 0);
  noteBadge(false);
  if (newest > S.cfg.notifSeen) saveCfg({ notifSeen: newest });
}
function dismissNotifs(ids) {
  S.notifs = S.notifs.filter((n) => !ids.includes(n.id));
  saveCfg({ dismissedNotifs: [...S.cfg.dismissedNotifs, ...ids].slice(-400) });
  renderNotifs(); updateDock();
}
let notesSig = '';
async function renderNotifs() {
  const box = $('.nlist');
  // drawn again only when something changed: a redraw between press and release would lose the click
  const sig = S.notifs.map((n) => n.id + ago(n.time)).join('|');
  if (sig === notesSig && box.childElementCount) return;
  notesSig = sig;
  if (!S.notifs.length) { box.innerHTML = `<div class="empty">${ico('bell', 18)} You're all caught up</div>`; return; }
  if (!appNames.size) (await api.startApps().catch(() => [])).forEach((a) => appNames.set(a.id, a.name));
  box.innerHTML = S.notifs.slice(0, 40).map((n) => `<div class="note" data-napp="${esc(n.appId)}">
      <span class="note-ic" data-nic="${esc(n.appId)}">${esc(appLabel(n.appId)[0] || '?')}</span>
      <div class="col grow" style="gap:1px;min-width:0">
        <div class="row" style="gap:6px"><span class="sub ellip grow">${esc(appLabel(n.appId))}</span><span class="sub">${ago(n.time)}</span></div>
        <b class="ellip">${esc(n.title)}</b><span class="note-b">${esc(n.body)}</span>
      </div>
      <button class="pv-x" data-ndis="${n.id}" title="Dismiss">${ico('x', 14)}</button></div>`).join('');
  $$('[data-nic]', box).forEach((ic) => api.startIcon(ic.dataset.nic).then((u) => crisp(u, 30)).then((u) => { if (u) ic.innerHTML = `<img src="${u}" alt="">`; }));
}
