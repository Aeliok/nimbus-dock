// What is playing: player and lyrics
'use strict';

// ================================================================ media
let realMedia = null, realMediaAt = 0, mediaT = 0;
api.on('media', (d) => {
  const prev = S.media;
  clearTimeout(mediaT);
  realMedia = S.media = d;
  realMediaAt = S.mediaAt = performance.now();
  if (!d) { S.lyrics = null; S.lyricsKey = ''; setArtColor(null); renderMedia(); renderNotch(); return; }
  if (!prev || prev.thumb !== d.thumb) setArtColor(d.thumb);
  if (d.key !== S.lyricsKey) loadLyrics(d);
  renderMedia();
  renderNotch();
});
// play, shuffle and repeat change under the finger; the player confirms a moment later (or it goes back)
function mediaPress(action) {
  api.helper('media', { action }).catch(() => {});
  const m = S.media;
  if (!m || !['toggle', 'shuffle', 'repeat'].includes(action)) return;
  S.media = { ...m, position: livePos(), ...(action === 'toggle' ? { playing: !m.playing } : action === 'shuffle' ? { shuffle: !m.shuffle } : { repeat: m.repeat === 'None' ? 'List' : 'None' }) };
  S.mediaAt = performance.now();
  renderMedia(); renderNotch();
  clearTimeout(mediaT); mediaT = setTimeout(() => { S.media = realMedia; S.mediaAt = realMediaAt; renderMedia(); renderNotch(); }, 2500);
}
function livePos() {
  const m = S.media;
  if (!m) return 0;
  const p = m.position + (m.playing ? (performance.now() - S.mediaAt) / 1000 : 0);
  return m.duration ? Math.min(p, m.duration) : p;
}
// clicking the cover art brings up the app that is playing: the window showing the track
// (e.g. the browser tab with the video), otherwise a window of the player, otherwise the player is opened
function openMediaSource() {
  const m = S.media;
  if (!m) return;
  const app = stem(m.app), title = (m.title || '').toLowerCase();
  const w = (title && S.windows.find((x) => (x.title || '').toLowerCase().includes(title)))
    || S.windows.find((x) => { const e = stem(x.exe); return e && app && (e === app || app.includes(e) || e.includes(app)); });
  if (w) api.helper('winact', { hwnd: w.hwnd, toggle: false });
  else if (m.app?.includes('!')) api.startLaunch(m.app);
  else return;
  closePanel();
}
document.addEventListener('click', (e) => { if (e.target.closest('[data-art], .pill-art')) { e.stopPropagation(); if (e.target.closest('.home')) selectTab('music'); else openMediaSource(); } }, true);
function renderMedia() {
  const m = S.media;
  $$('[data-title]').forEach((x) => { x.textContent = m?.title || 'Nothing playing'; });
  $$('[data-artist]').forEach((x) => { x.textContent = m ? m.artist || m.album || '' : 'Play music in any app'; });
  $$('[data-src]').forEach((x) => { x.textContent = m ? prettyApp(m.app) : ''; });
  $$('[data-art]').forEach((x) => {
    if (m?.thumb) { if (x.tagName !== 'IMG' || x.src !== m.thumb) x.replaceWith(el(`<img class="art" data-art src="${m.thumb}" alt="">`)); }
    else if (x.tagName === 'IMG') x.replaceWith(el(`<div class="art ph" data-art>${ico('music', x.closest('.music') ? 48 : 30)}</div>`));
  });
  $$('[data-pp]').forEach((x) => { x.innerHTML = ico(m?.playing ? 'pause' : 'play', 21); x.classList.toggle('live', !!m?.playing); });
  $$('.seek').forEach((x) => x.classList.toggle('live', !!m?.playing && m.duration > 0));
  $$('[data-shuf]').forEach((x) => x.classList.toggle('act', !!m?.shuffle));
  $$('[data-rep]').forEach((x) => x.classList.toggle('act', !!m && m.repeat !== 'None'));
  tickMedia();
}
function tickMedia() {
  const m = S.media, pos = livePos(), dur = m?.duration || 0, pct = dur ? (pos / dur) * 100 : 0;
  $$('[data-pos]').forEach((x) => { x.textContent = fmtTime(pos); });
  $$('[data-dur]').forEach((x) => { x.textContent = '-' + fmtTime(dur - pos); });
  if (!S.seeking) $$('[data-seek]').forEach((seek) => { seek.value = Math.round(pct * 10); paintRange(seek); });
  tickLyrics(pos);
}
// dominant cover art color ("Album art" material)
async function setArtColor(src) {
  const set = (c) => document.documentElement.style.setProperty('--art', c);
  if (!src) { set('60, 60, 70'); return; }
  const d = await tinyPixels(src, 24).catch(() => null);
  if (!d || S.media?.thumb !== src) return; // another track meanwhile
  let r = 0, g = 0, b = 0, w = 0;
  for (let i = 0; i < d.length; i += 4) {
    const mx = Math.max(d[i], d[i + 1], d[i + 2]), mn = Math.min(d[i], d[i + 1], d[i + 2]);
    const wt = ((mx - mn) / 255) ** 2 * (mx / 255) + 0.02;
    r += d[i] * wt; g += d[i + 1] * wt; b += d[i + 2] * wt; w += wt;
  }
  set([r, g, b].map((v) => Math.round(v / w)).join(', '));
}
// synced lyrics (lrclib.net)
async function loadLyrics(m) {
  S.lyricsKey = m.key;
  S.lyrics = null;
  if (!m.title) return;
  const r = await api.lyrics({ title: m.title, artist: m.artist, album: m.album, duration: m.duration });
  if (S.lyricsKey !== m.key || !r) return;
  if (r.synced) {
    S.lyrics = r.synced.split('\n').map((l) => {
      const mm = l.match(/^\[(\d+):(\d+(?:\.\d+)?)\](.*)/);
      return mm ? { t: +mm[1] * 60 + +mm[2], text: mm[3].trim() } : null;
    }).filter((x) => x && x.text);
  } else if (r.plain) S.lyrics = r.plain.split('\n').filter(Boolean).map((text) => ({ t: -1, text }));
}
function tickLyrics(pos) {
  const l0 = $('[data-l0]');
  if (!l0) return;
  const L = S.lyrics;
  $('.lyrics').hidden = !L?.length; // without lyrics the player takes the whole width
  if (!L?.length) return;
  // the first of these is the line being sung
  let i = L[0].t < 0 ? 0 : L.findIndex((x) => x.t > pos + 0.25) - 1;
  if (i === -2) i = L.length - 1;
  const lines = i < 0 ? ['♪', ...L.slice(0, 3).map((x) => x.text)] : L.slice(i, i + 4).map((x) => x.text);
  for (let i = 0; i < 4; i++) { const n = $(`[data-l${i}]`), v = lines[i] || ''; if (n.textContent !== v) n.textContent = v; }
}
