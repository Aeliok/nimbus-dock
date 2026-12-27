// Start-up, once every other file is there
'use strict';

// ================================================================ startup
(async () => {
  S.cfg = await loadCfg();
  const st = await api.state();
  realWins = S.windows = st.windows || []; S.tray = st.tray || []; realMedia = S.media = st.media; S.primary = st.primary; S.clips = st.clips || []; S.desktops = st.desktops;
  let laidOut = S.cfg.layout + !!S.cfg.snapEdge;
  let stacks = S.cfg.stacks.join('|');
  api.on('cfg', (c) => {
    S.cfg = withSaving(c);
    if (S.cfg.stacks.join('|') !== stacks) { stacks = S.cfg.stacks.join('|'); renderStacks(); } // one was removed from its popup
    const now = S.cfg.layout + !!S.cfg.snapEdge, relayout = now !== laidOut; laidOut = now;
    renderApps();
    applyAccent();
    if (S.mode === 'panel' && S.tab === 'start' && startSig() !== startDrawn) { drawStart(); $('[data-ssearch]').focus(); } // pinned or moved from the menu
    if (relayout) { shellW = 0; applyLayout(); placeGlass(); }
  });
  buildTabs();
  wireClips();
  renderDesks();
  applyAccent();
  loadEvents();
  setInterval(() => { if (S.mode !== 'panel') api.trimMemory(); }, 10 * 60000);
  setInterval(applyAccent, 30000); // the wallpaper can change (slideshow, other apps)
  setInterval(loadEvents, 15 * 60000);
  selectTab('home');
  shell.classList.add('instant');
  applyLayout();
  requestAnimationFrame(() => requestAnimationFrame(() => shell.classList.remove('instant')));
  renderDate(); renderNotch(); renderTray(); renderApps(); renderStacks();
  if (S.media) { setArtColor(S.media.thumb); loadLyrics(S.media); }
  api.helper('volget').then((v) => { if (v) { S.vol = v.vol; S.mute = v.mute; } }).catch(() => {});
  setInterval(() => { tickMedia(); tickTimer(); }, 250);
  setInterval(() => {
    renderDate();
    if (!S.media) renderNotch();
    if (S.mode === 'panel' && (S.tab === 'home' || S.tab === 'monitor')) pollStats();
  }, 1500);
  setInterval(() => { if (S.mode === 'panel' && (S.tab === 'home' || S.tab === 'controls')) pollControls(); }, 4000);
  setInterval(() => { if (S.mode === 'panel' && S.tab === 'controls') renderMixMini(); }, 2000);
  // toasts and reminders only from the main dock (so they don't repeat on multiple screens)
  setTimeout(async () => { await loadStartApps(); if (S.mode !== 'panel') { resetStart(); renderCalendar(); renderPower(); }
    for (const b of $$('.start-grid [data-id]')) if (b.isConnected && !$('img', b)) await loadStartIcon(b).catch(() => {}); // one at a time, so nothing else waits
    warmPanel();
  }, 4000);
  setInterval(pollNotifs, 2000);
  pollNotifs();
  if (S.primary) { setInterval(checkReminders, 20000); checkReminders(); }
})();
