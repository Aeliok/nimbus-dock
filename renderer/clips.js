// Clipboard history and emoji
'use strict';

// ================================================================ clipboard and emoji
const EMOJI = {
  'Smileys': '😀 😃 😄 😁 😆 😅 🤣 😂 🙂 😉 😊 😇 🥰 😍 🤩 😘 😋 😛 😜 🤪 😝 🤑 🤗 🤭 🤫 🤔 🤐 🤨 😐 😑 😶 😏 😒 🙄 😬 😌 😔 😪 😴 😷 🤒 🤕 🤢 🤮 🥵 🥶 🥴 😵 🤯 🤠 🥳 😎 🤓 🧐 😕 😟 🙁 😮 😯 😲 😳 🥺 😦 😧 😨 😰 😥 😢 😭 😱 😖 😣 😞 😓 😩 😫 🥱 😤 😡 😠 🤬 😈 👿 💀 ☠️ 💩 🤡 👻 👽 🤖',
  'Gestures': '👋 🤚 🖐️ ✋ 🖖 👌 🤌 🤏 ✌️ 🤞 🤟 🤘 🤙 👈 👉 👆 👇 ☝️ 👍 👎 ✊ 👊 🤛 🤜 👏 🙌 👐 🤲 🤝 🙏 ✍️ 💅 💪 🦾 👀 👁️ 🧠 🫶',
  'Hearts': '❤️ 🧡 💛 💚 💙 💜 🖤 🤍 🤎 💔 ❣️ 💕 💞 💓 💗 💖 💘 💝 💟 ♥️ 🔥 ✨ ⭐ 🌟 💫 💥 💯 💢 💤',
  'Animals': '🐶 🐱 🐭 🐹 🐰 🦊 🐻 🐼 🐨 🐯 🦁 🐮 🐷 🐸 🐵 🐔 🐧 🐦 🐤 🦆 🦅 🦉 🦇 🐺 🐗 🐴 🦄 🐝 🦋 🐌 🐞 🐢 🐍 🐙 🦑 🦀 🐠 🐬 🐳 🦈 🐊 🐘 🦒 🐈 🐕',
  'Food': '🍏 🍎 🍐 🍊 🍋 🍌 🍉 🍇 🍓 🍒 🍑 🥭 🍍 🥥 🥝 🍅 🥑 🍆 🥔 🥕 🌽 🌶️ 🥦 🍄 🥐 🍞 🧀 🥚 🍳 🥓 🍔 🍟 🍕 🌭 🥪 🌮 🌯 🍝 🍜 🍣 🍱 🍩 🍪 🎂 🍰 🍫 🍿 ☕ 🍵 🥤 🍺 🍷 🍸',
  'Activities': '⚽ 🏀 🏈 ⚾ 🎾 🏐 🎱 🏓 🥊 🎮 🕹️ 🎲 🧩 🎯 🎳 🎨 🎬 🎤 🎧 🎼 🎹 🥁 🎸 🎻 🏆 🥇 🎉 🎊 🎁 🎈',
  'Objects': '⌚ 📱 💻 ⌨️ 🖥️ 🖱️ 🖨️ 💾 💿 📷 📸 📹 🎥 📺 📻 🎙️ ⏰ ⏳ 💡 🔦 🔋 🔌 💸 💵 💳 💎 🔧 🔨 ⚙️ 🔒 🔑 📦 📌 📎 ✂️ 📝 📚 📖 🔍 🚀 ✈️ 🚗 🏠',
  'Symbols': '✅ ❌ ❓ ❗ ⚠️ 🚫 ⛔ ➕ ➖ ✖️ ➗ ♾️ 💲 ™️ ©️ ®️ 🔴 🟠 🟡 🟢 🔵 🟣 ⚫ ⚪ 🔺 🔻 ▶️ ⏸️ ⏹️ ⏺️ ⏭️ ⏮️ 🔁 🔀 🔊 🔇 🔔 🔕 💬 💭 🗯️ ♻️ ☑️ 🆗 🆕 🆒',
};
const EMOJI_WORDS = { '😂': 'laugh tears joy', '🤣': 'laugh rofl', '😭': 'cry sob', '😍': 'love heart eyes', '❤️': 'heart love', '🔥': 'fire lit', '👍': 'ok thumbs up yes', '👎': 'no thumbs down', '🙏': 'thanks please pray', '😎': 'cool sunglasses', '💀': 'skull dead', '🤔': 'think', '🥳': 'party', '🎉': 'party celebrate', '✅': 'done check ok', '❌': 'no cross error', '⚠️': 'warning', '👀': 'eyes look', '💯': 'hundred', '🚀': 'rocket', '😴': 'sleep', '😡': 'angry', '🥺': 'please pleading', '🤡': 'clown', '👋': 'hi wave hello bye', '💪': 'strong muscle', '✨': 'sparkles', '🎮': 'game controller', '🍕': 'pizza', '☕': 'coffee', '🍺': 'beer', '🎧': 'headphones music', '🐶': 'dog', '🐱': 'cat' };
let clipSub = 'clips';
api.on('clips', (c) => { S.clips = c; if (S.mode === 'panel' && S.tab === 'clipboard') renderClips(); });
function renderClips() {
  const t = tabEl.clipboard, list = $('.clist', t);
  $$('[data-csub]', t).forEach((b) => b.classList.toggle('on', b.dataset.csub === clipSub));
  $('[data-esearchw]', t).hidden = clipSub !== 'emoji';
  $('[data-cclear]', t).hidden = clipSub !== 'clips';
  if (clipSub === 'clips') {
    const pins = S.cfg.clipPins.map((text) => ({ kind: 'text', text, pinned: true }));
    const rest = (S.clips || []).filter((c) => !(c.kind === 'text' && S.cfg.clipPins.includes(c.text)));
    const all = [...pins, ...rest];
    S.clipShown = all;
    list.className = 'clist rows';
    list.innerHTML = all.length ? all.map((c, i) => `<div class="clip${c.pinned ? ' pinned' : ''}" data-ci="${i}">
        ${c.kind === 'image' ? `<img src="${c.data}" alt="">` : `<span class="ctext">${esc(c.text.slice(0, 300))}</span>`}
        <span class="sub cmeta">${c.pinned ? 'Pinned' : ago(c.time)}</span>
        ${c.kind === 'text' ? `<button class="ibtn dim${c.pinned ? ' act' : ''}" data-cpin="${i}" title="${c.pinned ? 'Unpin' : 'Pin'}">${ico('pin', 16)}</button>` : ''}
        ${c.pinned ? '' : `<button class="ibtn dim" data-cdel="${c.id}" title="Remove">${ico('x', 16)}</button>`}
      </div>`).join('') : `<div class="empty">${ico('clip', 18)} Copy something (Ctrl+C) and find it here. Click to paste it.</div>`;
  } else {
    const q = norm($('[data-esearch]', t).value.trim());
    const recent = S.cfg.emojiRecent;
    list.className = 'clist emojis';
    let html = '';
    if (q) {
      const found = Object.values(EMOJI).join(' ').split(' ').filter((e) => norm(EMOJI_WORDS[e] || '').includes(q));
      html = found.length ? found.map((e) => `<button class="emo" data-emo="${e}">${e}</button>`).join('') : '<div class="empty">No emoji for this word</div>';
    } else {
      if (recent.length) html += `<div class="sgroup">Recent</div>${recent.map((e) => `<button class="emo" data-emo="${e}">${e}</button>`).join('')}`;
      for (const [cat, list2] of Object.entries(EMOJI)) html += `<div class="sgroup">${cat}</div>${list2.split(' ').map((e) => `<button class="emo" data-emo="${e}">${e}</button>`).join('')}`;
    }
    list.innerHTML = html;
  }
}
function wireClips() {
  const t = tabEl.clipboard;
  $$('[data-csub]', t).forEach((b) => { b.onclick = () => { clipSub = b.dataset.csub; renderClips(); if (clipSub === 'emoji') $('[data-esearch]', t).focus(); }; });
  $('[data-esearch]', t).addEventListener('input', renderClips);
  $('[data-cclear]', t).onclick = () => api.clipClear();
  $('.clist', t).addEventListener('click', (e) => {
    const pin = e.target.closest('[data-cpin]');
    if (pin) {
      const c = S.clipShown[+pin.dataset.cpin], pins = S.cfg.clipPins;
      saveCfg({ clipPins: c.pinned ? pins.filter((x) => x !== c.text) : [c.text, ...pins].slice(0, 20) }); renderClips();
      return;
    }
    const del = e.target.closest('[data-cdel]');
    if (del) { api.clipRemove(+del.dataset.cdel); return; }
    const emo = e.target.closest('[data-emo]');
    if (emo) {
      const em = emo.dataset.emo;
      saveCfg({ emojiRecent: [em, ...S.cfg.emojiRecent.filter((x) => x !== em)].slice(0, 16) });
      api.clipUse({ kind: 'text', text: em }, true);
      return;
    }
    const c = e.target.closest('[data-ci]');
    if (c) api.clipUse(S.clipShown[+c.dataset.ci], true); // back to the clipboard and pasted into the previous app
  });
}
