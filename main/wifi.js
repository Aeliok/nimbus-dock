// Wi-Fi networks, through Windows' own netsh
const { ipcMain } = require('electron');
const { execFile } = require('child_process');
// what it prints, or null. No command line in between: the name of a network near you is only ever a name
const netsh = (...args) => new Promise((resolve) => execFile('netsh', ['wlan', ...args], { windowsHide: true }, (err, out) => resolve(err ? null : out)));

ipcMain.handle('wifi:ssid', async () => (await netsh('show', 'interfaces'))?.match(/^\s*SSID\s*:\s*(.+)$/m)?.[1].trim() || '');
ipcMain.handle('wifi:list', async () => {
  const [out, prof] = await Promise.all([netsh('show', 'networks', 'mode=bssid'), netsh('show', 'profiles')]);
  const saved = [...(prof || '').matchAll(/:\s*(.+)$/gm)].map((m) => m[1].trim()), nets = [];
  for (const block of (out || '').split(/\r?\n(?=SSID \d+)/)) {
    const ssid = block.match(/^SSID \d+\s*:\s*(.*)$/m)?.[1].trim(), sig = block.match(/(?:Segnale|Signal)\s*:\s*(\d+)%/), auth = block.match(/(?:Autenticazione|Authentication)\s*:\s*(.+)$/m);
    if (ssid) nets.push({ ssid, signal: sig ? +sig[1] : 0, open: !!auth && /Open|Aperta/i.test(auth[1]), saved: saved.includes(ssid) });
  }
  return nets.sort((a, b) => b.signal - a.signal);
});
ipcMain.handle('wifi:connect', async (_e, ssid) => (await netsh('connect', 'name=' + ssid)) !== null);
