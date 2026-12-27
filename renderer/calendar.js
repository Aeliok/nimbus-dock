// Date, calendar, reminders, timer, events from other calendars
'use strict';

// ================================================================ date, calendar, timer, reminders
let dateDay = '';
function renderDate() {
  const d = new Date(), time = timeOf(+d);
  if (d.toDateString() !== dateDay) { // a new day (Nimbus runs for days on end): the calendar goes back to today
    if (dateDay) { S.selDay = d; S.monthOffset = 0; if (S.mode === 'panel' && S.tab === 'calendar') renderCalendar(); }
    dateDay = d.toDateString();
  }
  $('#hTime').textContent = time;
  $('#hDate').textContent = `${DAYS[d.getDay()]}, ${MONTHS[d.getMonth()]} ${d.getDate()}`;
  $('#dockClock b').textContent = time;
  $('#dockClock span').textContent = `${D3[d.getDay()]}, ${MONTHS[d.getMonth()].slice(0, 3)} ${d.getDate()}`;
  const wd = $('[data-wd]');
  if (wd) {
    wd.innerHTML = `${DAYS[d.getDay()]} <span>${MONTHS[d.getMonth()]}</span>`;
    $('[data-dn]').textContent = d.getDate();
    // next item: reminder or calendar event, whichever comes first
    const now = Date.now(), rem = pendingReminders()[0], ev = S.events.find((e) => +e.end > now);
    const next = [rem && { at: rem.at, text: rem.text }, ev && { at: +ev.start, text: (ev.allDay ? '' : timeOf(+ev.start) + ' ') + ev.title }].filter(Boolean).sort((a, b) => a.at - b.at)[0];
    $('[data-next]').textContent = next ? next.text : 'Nothing planned';
  }
}
const pendingReminders = () => [...S.cfg.reminders].filter((r) => !r.done).sort((a, b) => a.at - b.at);
function isoWeek(d) {
  const t = new Date(Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()));
  t.setUTCDate(t.getUTCDate() + 4 - (t.getUTCDay() || 7));
  return Math.ceil(((t - new Date(Date.UTC(t.getUTCFullYear(), 0, 1))) / 86400000 + 1) / 7);
}
function dayLabel(d) {
  const today = new Date(), tm = new Date(today.getTime() + 86400000);
  if (sameDay(d, today)) return 'Today';
  if (sameDay(d, tm)) return 'Tomorrow';
  return `${D3[d.getDay()]}, ${MONTHS[d.getMonth()].slice(0, 3)} ${d.getDate()}`;
}
function renderCalendar() {
  const t = tabEl.calendar, sd = S.selDay, today = new Date(), all = S.calSub === 'rem', dr = S.remDraft;
  const first = new Date(today.getFullYear(), today.getMonth() + S.monthOffset, 1), start = new Date(first);
  start.setDate(1 - ((first.getDay() + 6) % 7));
  const days = [...Array(42)].map((_, i) => { const d = new Date(start); d.setDate(start.getDate() + i); return d; });
  const has = (d) => S.cfg.reminders.some((r) => !r.done && sameDay(new Date(r.at), d)) || eventsOn(d).length > 0;
  const rem = (r) => ({ t: r.at, id: r.id, late: r.at < Date.now(), text: r.text, time: (all ? dayLabel(new Date(r.at)) + (r.allDay ? '' : ' · ') : '') + (r.allDay ? (all ? '' : 'All day') : timeOf(r.at)) });
  const items = all ? pendingReminders().map(rem) : [
    ...eventsOn(sd).map((e) => ({ t: +e.start, time: e.allDay ? 'All day' : timeOf(+e.start), text: e.title })),
    ...S.cfg.reminders.filter((r) => !r.done && sameDay(new Date(r.at), sd)).map(rem),
  ].sort((a, b) => a.t - b.t);
  const T = S.timer, was = $('[data-rtext]', t), typed = was?.value || '', typing = !!was && document.activeElement === was; // what is being typed stays
  t.innerHTML = `
    <div class="card month">
      <div class="row" style="gap:2px"><button class="mtitle" data-mtoday title="Back to today">${MONTHS[first.getMonth()]} <span>${first.getFullYear()}</span></button><button class="ibtn dim" data-mo="-1" title="Previous month">${ico('left', 15)}</button><button class="ibtn dim" data-mo="1" title="Next month">${ico('right', 15)}</button></div>
      <div class="days">${['M', 'T', 'W', 'T', 'F', 'S', 'S'].map((x) => `<span class="wl">${x}</span>`).join('')}${days.map((d, i) => `<button class="d${d.getMonth() !== first.getMonth() ? ' out' : ''}${sameDay(d, today) ? ' today' : ''}${sameDay(d, sd) ? ' sel' : ''}${has(d) ? ' has' : ''}" data-day="${i}"><span>${d.getDate()}</span></button>`).join('')}</div>
    </div>
    <div class="card agenda">
      <div class="row thead"><b class="ellip">${all ? 'All reminders' : dayLabel(sd)}${all ? '' : ` <span class="sub">Week ${isoWeek(sd)}</span>`}</b><div class="seg small"><button data-csb="cal" class="${all ? '' : 'on'}">Day</button><button data-csb="rem" class="${all ? 'on' : ''}">Reminders</button></div></div>
      <div class="evlist">${items.length ? items.map((x) => `<div class="evi${x.late ? ' late' : ''}">${x.id ? `<button class="ck" data-rdone="${x.id}" title="Done"></button>` : '<i class="bar-c"></i>'}<span class="ellip grow">${esc(x.text)}</span><span class="when">${x.time}</span></div>`).join('') : `<div class="empty">${all ? 'Nothing pending' : 'Nothing planned'}</div>`}</div>
      <div class="rem-form"><input class="txt" placeholder="New reminder" data-rtext>
        ${dr.allDay ? '' : `<div class="stepper"><button data-rt="-15" title="Earlier">${ico('left', 13)}</button><span>${pad(Math.floor(dr.mins / 60))}:${pad(dr.mins % 60)}</span><button data-rt="15" title="Later">${ico('right', 13)}</button></div>`}
        <button class="chip ${dr.allDay ? 'blue' : ''}" data-rall>All day</button><button class="chip blue" data-radd>Add</button></div>
    </div>
    <div class="card timer">
      <div class="seg small"><button data-tm="timer">Timer</button><button data-tm="stopwatch">Stopwatch</button></div>
      <div class="trow"><button class="ibtn dim" data-treset title="Reset">${ico('reset', 17)}</button>
        <div class="tring"><svg viewBox="0 0 98 98"><circle cx="49" cy="49" r="45" fill="none" stroke="var(--track)" stroke-width="4"/><circle data-tarc cx="49" cy="49" r="45" fill="none" stroke="var(--hot)" stroke-width="4" stroke-linecap="round" stroke-dasharray="282.7"/></svg><div class="tv" data-tv></div></div>
        <button class="go" data-tgo title="${T.running ? 'Pause' : 'Start'}">${ico(T.running ? 'pause' : 'play', 17)}</button></div>
      <div class="tpre">${T.mode === 'timer' ? [5, 10, 25, 60].map((m) => `<button class="chip ${T.total === m * 60 ? 'on' : ''}" data-tp="${m}">${m < 60 ? m + ' min' : '1 h'}</button>`).join('') : '<span class="sub">Elapsed time</span>'}</div>
    </div>`;
  const field = $('[data-rtext]', t); field.value = typed; if (typing) field.focus();
  const on = (attr, fn) => $$(`[data-${attr}]`, t).forEach((b) => { b.onclick = () => fn(b, b.getAttribute('data-' + attr)); });
  on('mo', (_, v) => { S.monthOffset += +v; renderCalendar(); });
  on('mtoday', () => { S.monthOffset = 0; S.selDay = new Date(); renderCalendar(); });
  on('day', (_, i) => { S.selDay = days[+i]; S.calSub = 'cal'; renderCalendar(); });
  on('csb', (_, v) => { S.calSub = v; renderCalendar(); });
  on('rt', (_, v) => { dr.mins = (dr.mins + +v + 1440) % 1440; renderCalendar(); });
  on('rall', () => { dr.allDay = !dr.allDay; renderCalendar(); });
  on('radd', addReminder);
  on('rdone', (_, id) => { saveCfg({ reminders: S.cfg.reminders.filter((r) => r.id !== +id) }); renderCalendar(); renderDate(); });
  $('[data-rtext]', t).addEventListener('keydown', (e) => { if (e.key === 'Enter') addReminder(); });
  $$('[data-tm]', t).forEach((b) => { b.classList.toggle('on', b.dataset.tm === T.mode); b.disabled = T.running && b.dataset.tm !== T.mode; });
  on('tm', (_, v) => { if (!T.running) { T.mode = v; renderCalendar(); } });
  on('tp', (_, m) => { T.total = T.left = +m * 60; T.endAt = Date.now() + T.left * 1000; renderCalendar(); }); // while it runs: starts again from there
  on('tgo', () => toggleTimer());
  on('treset', () => { Object.assign(T, { running: false, left: T.total, swAcc: 0 }); renderCalendar(); });
  tickTimer();
}
function addReminder() {
  const field = $('[data-rtext]'), text = field?.value.trim();
  if (!text) { field?.focus(); return; }
  field.value = '';
  const dr = S.remDraft, d = new Date(S.selDay);
  d.setHours(dr.allDay ? 9 : Math.floor(dr.mins / 60), dr.allDay ? 0 : dr.mins % 60, 0, 0);
  saveCfg({ reminders: [...S.cfg.reminders, { id: Date.now(), text, at: d.getTime(), allDay: dr.allDay, notified: false }] });
  renderCalendar(); renderDate();
}
function checkReminders() {
  let changed = false;
  const list = S.cfg.reminders.map((r) => {
    if (!r.done && !r.notified && r.at <= Date.now()) { api.notify('Reminder', r.text); changed = true; return { ...r, notified: true }; }
    return r;
  });
  if (changed) saveCfg({ reminders: list });
}
function toggleTimer() {
  const T = S.timer;
  if (T.mode === 'timer') {
    if (T.running) { T.left = Math.max(0, (T.endAt - Date.now()) / 1000); T.running = false; }
    else { if (T.left <= 0) T.left = T.total; T.endAt = Date.now() + T.left * 1000; T.running = true; }
  } else if (T.running) { T.swAcc += Date.now() - T.swStart; T.running = false; }
  else { T.swStart = Date.now(); T.running = true; }
  renderCalendar();
}
function tickTimer() {
  const T = S.timer;
  if (T.mode === 'timer' && T.running) {
    T.left = Math.max(0, (T.endAt - Date.now()) / 1000);
    if (T.left <= 0) { T.running = false; api.notify('Timer', 'Time is up!'); if (S.tab === 'calendar' && S.calSub === 'cal' && S.mode === 'panel') renderCalendar(); }
  }
  const tv = $('[data-tv]');
  if (!tv) return;
  const arc = $('[data-tarc]');
  if (T.mode === 'timer') {
    const l = Math.ceil(T.left);
    tv.innerHTML = `${fmtClock(l)}<small>${T.running ? 'running' : 'timer'}</small>`;
    arc.style.strokeDashoffset = 282.7 * (1 - T.left / T.total);
  } else {
    const ms = T.swAcc + (T.running ? Date.now() - T.swStart : 0), s = Math.floor(ms / 1000);
    tv.innerHTML = `${pad(Math.floor(s / 60))}:${pad(s % 60)}<small>${Math.floor((ms % 1000) / 100)} tenths</small>`;
    arc.style.strokeDashoffset = 282.7 * (1 - (s % 60) / 60);
  }
}

// ================================================================ external calendars (secret iCal address from Google or Outlook)
async function loadEvents() {
  const urls = S.cfg.icsUrls, texts = urls.length ? await api.ics(urls).catch(() => null) : [];
  if (!texts) return;
  const from = new Date(); from.setDate(from.getDate() - 14);
  const to = new Date(); to.setDate(to.getDate() + 120);
  S.events = texts.flatMap((t) => parseICS(t, from, to)).sort((a, b) => a.start - b.start);
  renderDate();
  if (S.mode === 'panel' && S.tab === 'calendar') renderCalendar();
}
function icsDate(v, params) {
  const m = v.match(/^(\d{4})(\d{2})(\d{2})(?:T(\d{2})(\d{2})(\d{2})(Z)?)?/);
  if (!m) return null;
  const allDay = /VALUE=DATE/.test(params) || !m[4];
  if (allDay) return { d: new Date(+m[1], m[2] - 1, +m[3]), allDay };
  return { d: m[7] ? new Date(Date.UTC(+m[1], m[2] - 1, +m[3], +m[4], +m[5], +m[6])) : new Date(+m[1], m[2] - 1, +m[3], +m[4], +m[5], +m[6]), allDay };
}
// the days of a month a monthly event falls on: "2TU" the second Tuesday, "-1FR" the last Friday, "TU" with BYSETPOS=2 the same as
// the first, otherwise a day of the month (none in the months that don't have it)
function monthDays(r, first, day) {
  const n = new Date(first.getFullYear(), first.getMonth() + 1, 0).getDate(), at = (k) => { const x = new Date(first); x.setDate(k); return x; };
  if (!r.BYDAY) return (r.BYMONTHDAY ? r.BYMONTHDAY.split(',').map((k) => (+k < 0 ? n + 1 + +k : +k)) : [day]).filter((k) => k >= 1 && k <= n).map(at);
  const all = r.BYDAY.split(',').flatMap((x) => {
    const wd = WEEK.indexOf(x.slice(-2)), nth = parseInt(x, 10), same = [];
    for (let k = 1; k <= n; k++) if (at(k).getDay() === wd) same.push(k);
    return nth ? same.slice(nth > 0 ? nth - 1 : nth).slice(0, 1) : same;
  }).sort((a, b) => a - b);
  return (r.BYSETPOS ? r.BYSETPOS.split(',').map((p) => all.at(p > 0 ? p - 1 : +p)).filter(Boolean) : all).map(at);
}
const WEEK = ['SU', 'MO', 'TU', 'WE', 'TH', 'FR', 'SA'];
// The calendars' own format. An event that repeats says how; one occurrence moved or changed on its own comes apart, with the
// same UID and the time it had (RECURRENCE-ID): that time is taken out of the series
function parseICS(text, from, to) {
  const lines = text.replace(/\r?\n[ \t]/g, '').split(/\r?\n/);
  const out = [], moved = new Set();
  let ev = null, alarm = false;
  for (const line of lines) {
    if (line === 'BEGIN:VEVENT') { ev = { ex: new Set() }; continue; }
    if (/^(BEGIN|END):VALARM$/.test(line)) { alarm = line[0] === 'B'; continue; }
    if (alarm) continue; // an alarm has a text of its own
    if (line === 'END:VEVENT' && ev) {
      if (ev.was) moved.add(ev.uid + +ev.was.d);
      if (ev.start && !ev.off) {
        const dur = (ev.end ? ev.end.d - ev.start.d : 3600000);
        const push = (d) => { if (d >= from && d <= to && !ev.ex.has(+d)) out.push({ title: ev.title || 'Event', start: d, end: new Date(+d + dur), allDay: ev.start.allDay, of: ev.was ? '' : ev.uid + +d }); };
        if (ev.rrule) {
          const r = Object.fromEntries(ev.rrule.split(';').map((x) => x.split('=')));
          const step = Math.max(1, +r.INTERVAL || 1), last = icsDate(r.UNTIL || '', ''), until = last ? new Date(+last.d + (last.allDay ? 86399000 : 0)) : to; // a day: up to its end
          const s = ev.start.d;
          let count = +r.COUNT || Infinity, d = new Date(s);
          const days = r.BYDAY ? r.BYDAY.split(',').map((x) => WEEK.indexOf(x.slice(-2))) : null;
          for (let guard = 0; d <= until && d <= to && count > 0 && guard < 40000; guard++) { // a century of days
            if (r.FREQ === 'WEEKLY' && days) {
              const wk = new Date(d); wk.setDate(d.getDate() - d.getDay());
              for (const wd of days) { const x = new Date(wk); x.setDate(wk.getDate() + wd); if (x >= ev.start.d && x <= until && count > 0) { push(x); count--; } }
              d.setDate(d.getDate() + 7 * step);
            } else if (r.FREQ === 'MONTHLY') {
              const month = (k) => new Date(s.getFullYear(), s.getMonth() + k * step, 1, s.getHours(), s.getMinutes(), s.getSeconds());
              for (const x of monthDays(r, month(guard), s.getDate())) if (x >= s && x <= until && count > 0) { push(x); count--; }
              d = month(guard + 1);
            } else {
              push(new Date(d)); count--;
              if (r.FREQ === 'DAILY') d.setDate(d.getDate() + step);
              else if (r.FREQ === 'WEEKLY') d.setDate(d.getDate() + 7 * step);
              else if (r.FREQ === 'YEARLY') d.setFullYear(d.getFullYear() + step);
              else break;
            }
          }
        } else push(ev.start.d);
      }
      ev = null; continue;
    }
    if (!ev) continue;
    const i = line.indexOf(':'), head = line.slice(0, i), val = line.slice(i + 1);
    const [name, ...params] = head.split(';');
    if (name === 'SUMMARY') ev.title = val.replace(/\\([,;\\])/g, '$1').replace(/\\n/gi, ' ');
    else if (name === 'DTSTART') ev.start = icsDate(val, params.join(';'));
    else if (name === 'DTEND') ev.end = icsDate(val, params.join(';'));
    else if (name === 'RRULE') ev.rrule = val;
    else if (name === 'UID') ev.uid = val;
    else if (name === 'RECURRENCE-ID') ev.was = icsDate(val, params.join(';'));
    else if (name === 'STATUS') ev.off = val === 'CANCELLED';
    else if (name === 'EXDATE') val.split(',').forEach((v) => { const x = icsDate(v, params.join(';')); if (x) ev.ex.add(+x.d); });
  }
  return out.filter((e) => !moved.has(e.of));
}
const eventsOn = (day) => S.events.filter((e) => sameDay(e.start, day) || (e.allDay && e.start <= day && e.end > day));
