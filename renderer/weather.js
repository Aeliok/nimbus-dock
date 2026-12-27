// Weather
'use strict';

// ================================================================ weather (Open-Meteo)
const WMO = (c, day = true) => {
  if (c === 0) return [day ? 'sun' : 'moon', 'Clear'];
  if (c <= 2) return [day ? 'cloudsun' : 'cloud', c === 1 ? 'Mostly clear' : 'Partly cloudy'];
  if (c === 3) return ['cloud', 'Overcast'];
  if (c <= 48) return ['fog', 'Fog'];
  if (c <= 57) return ['rain', 'Drizzle'];
  if (c <= 67) return ['rain', 'Rain'];
  if (c <= 77) return ['snow', 'Snow'];
  if (c <= 82) return ['rain', 'Showers'];
  if (c <= 86) return ['snow', 'Snow showers'];
  return ['storm', 'Thunderstorm'];
};
const WX = { sun: 'wx-sun', cloudsun: 'wx-sun', moon: 'wx-moon', rain: 'wx-rain', snow: 'wx-snow', storm: 'wx-storm', cloud: 'wx-cloud', fog: 'wx-cloud' };
const wIco = (c, day, s = 20) => { const [n] = WMO(c, day); return ico(n, s, `class="${WX[n]}"`); };
async function loadWeather(force) {
  if (!force && S.weather && Date.now() - S.weatherAt < 15 * 60000) { renderWeather(); return; }
  try {
    const r = await api.weather(S.cfg.city);
    S.weather = r.data; S.place = r.place; S.weatherAt = Date.now(); S.weatherErr = '';
  } catch (e) { S.weatherErr = e.message.replace(/^Error invoking.*?: (Error: )?/, ''); }
  renderWeather();
}
function renderWeather() {
  const W = S.weather, home = $('[data-wnow]');
  if (!W) {
    if (home) { home.innerHTML = ico('cloud', 34, 'class="wx-cloud"'); $('[data-wcond]').textContent = S.weatherErr ? 'Weather unavailable' : 'Weather…'; $('[data-wmm]').textContent = ''; }
    tabEl.weather.innerHTML = `<div class="card grow"><div class="empty">${S.weatherErr ? 'Weather unavailable: ' + esc(S.weatherErr) : 'Loading weather…'}</div></div>`;
    return;
  }
  const c = W.current, dl = W.daily, [, cond] = WMO(c.weather_code, c.is_day), r = Math.round;
  if (home) {
    home.innerHTML = wIco(c.weather_code, c.is_day, 38);
    $('[data-wcond]').innerHTML = `<span style="font-size:20px">${r(c.temperature_2m)}°</span>&ensp;${cond}`;
    $('[data-wmm]').textContent = `High ${r(dl.temperature_2m_max[0])}° · Low ${r(dl.temperature_2m_min[0])}°`;
  }
  const now = new Date(Date.now() + (W.utc_offset_seconds || 0) * 1000).toISOString(), hi = W.hourly.time.findIndex((t) => t > now) - 1; // in that city's own time, like the list
  const hours = [...Array(7)].map((_, k) => hi + k).filter((i) => i >= 0 && i < W.hourly.time.length);
  const days = dl.time.map((_, i) => i).slice(0, 6), lo = Math.min(...days.map((i) => dl.temperature_2m_min[i])), span = Math.max(...days.map((i) => dl.temperature_2m_max[i])) - lo || 1;
  const hm = (t) => t.slice(11, 16), det = (i, l, v) => `<div>${ico(i, 18)}<span class="sub">${l}</span><b>${v}</b></div>`;
  tabEl.weather.innerHTML = `
    <div class="card w-now"><span class="place ellip">${esc(S.place)}</span><div class="row" style="gap:14px">${wIco(c.weather_code, c.is_day, 54)}<span class="temp">${r(c.temperature_2m)}°</span></div><div><b>${cond}</b><div class="sub">Feels like ${r(c.apparent_temperature)}°</div></div></div>
    <div class="w-mid">
      <div class="card w-hours">${hours.map((i, k) => `<div class="w-h ${k === 0 ? 'now' : ''}"><span class="t">${k === 0 ? 'Now' : hm(W.hourly.time[i])}</span>${wIco(W.hourly.weather_code[i], W.hourly.is_day[i], 24)}<b>${r(W.hourly.temperature_2m[i])}°</b></div>`).join('')}</div>
      <div class="card w-det">${det('drop', 'Humidity', c.relative_humidity_2m + '%')}${det('wind', 'Wind', r(c.wind_speed_10m) + ' km/h')}${det('sunrise', 'Sunrise', hm(dl.sunrise[0]))}${det('moon', 'Sunset', hm(dl.sunset[0]))}</div>
    </div>
    <div class="card w-days">${days.map((i) => { const a = dl.temperature_2m_min[i], b = dl.temperature_2m_max[i]; return `<div class="w-d"><span>${i === 0 ? 'Today' : i === 1 ? 'Tomorrow' : D3[new Date(dl.time[i] + 'T12:00').getDay()]}</span>${wIco(dl.weather_code[i], true, 19)}<span class="lo">${r(a)}°</span><div class="w-range"><i style="left:${((a - lo) / span * 100).toFixed(1)}%;right:${(100 - (b - lo) / span * 100).toFixed(1)}%"></i></div><b>${r(b)}°</b></div>`; }).join('')}</div>`;
}
