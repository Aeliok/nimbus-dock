// What Nimbus asks the web: exchange rates, calendars, lyrics, weather
const { ipcMain, net } = require('electron');

module.exports = ({ log }) => {
  // exchange rates (ECB, updated daily) for search: "10 usd to eur"
  const fxCache = new Map();
  ipcMain.handle('fx', async (_e, from, to) => {
    const k = from + to;
    if (!fxCache.has(k) || Date.now() - fxCache.get(k).t > 3600000) {
      const j = await (await net.fetch(`https://api.frankfurter.app/latest?from=${encodeURIComponent(from)}&to=${encodeURIComponent(to)}`)).json();
      if (!j.rates?.[to]) return null;
      fxCache.set(k, { t: Date.now(), rate: j.rates[to] });
    }
    return fxCache.get(k).rate;
  });
  // external calendars (Google/Outlook) from the secret iCal address: no account access needed
  const icsLast = new Map(); // no connection for a while: the last copy, instead of an empty calendar
  ipcMain.handle('ics', async (_e, urls) => {
    for (const u of urls) {
      try {
        const r = await net.fetch(u.replace(/^webcal:/i, 'https:'));
        if (!r.ok) throw new Error('the address answered ' + r.status);
        icsLast.set(u, await r.text());
      } catch (e) { log('calendar: ' + e.message); }
    }
    return urls.map((u) => icsLast.get(u)).filter(Boolean);
  });
  // synced lyrics from lrclib.net
  ipcMain.handle('lyrics', async (_e, q) => {
    const get = async (url) => { const r = await net.fetch(url, { headers: { 'User-Agent': 'Nimbus Dock (aeliok)' } }); return r.ok ? r.json() : null; };
    try {
      const params = new URLSearchParams({ track_name: q.title || '', artist_name: q.artist || '' });
      if (q.album) params.set('album_name', q.album);
      if (q.duration) params.set('duration', String(Math.round(q.duration)));
      let j = await get('https://lrclib.net/api/get?' + params);
      if (!j) {
        const list = await get('https://lrclib.net/api/search?' + new URLSearchParams({ track_name: q.title || '', artist_name: q.artist || '' }));
        j = Array.isArray(list) ? list.find((x) => x.syncedLyrics) || list[0] : null;
      }
      return j ? { synced: j.syncedLyrics || null, plain: j.plainLyrics || null } : null;
    } catch { return null; }
  });
  // weather from Open-Meteo (location from the chosen city or from the IP address)
  ipcMain.handle('weather', async (_e, city) => {
    const json = async (url) => (await net.fetch(url)).json();
    let lat, lon, name;
    if (city) {
      const g = await json(`https://geocoding-api.open-meteo.com/v1/search?count=1&language=en&name=${encodeURIComponent(city)}`);
      if (!g.results?.length) throw new Error('city not found');
      ({ latitude: lat, longitude: lon, name } = g.results[0]);
    } else ({ latitude: lat, longitude: lon, city: name } = await json('https://ipwho.is/'));
    if (lat == null) throw new Error('location not found: set a city in Settings');
    const q = 'current=temperature_2m,apparent_temperature,weather_code,relative_humidity_2m,wind_speed_10m,is_day&hourly=temperature_2m,weather_code,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset&timezone=auto&forecast_days=6';
    const data = await json(`https://api.open-meteo.com/v1/forecast?latitude=${lat}&longitude=${lon}&${q}`);
    if (!data.current) throw new Error(data.reason || 'no answer from the service');
    return { place: name, data };
  });
};
