// Wallpapers: the folder's index and small pictures
const { app, ipcMain, nativeImage } = require('electron');
const fs = require('fs'), path = require('path'), { createHash } = require('crypto'), { pathToFileURL } = require('url');
const IMG_EXT = /\.(jpe?g|png|bmp|webp|gif)$/i;

module.exports = ({ cfg, log }) => {
  // Wallpapers: the folder is read only when you press Refresh (or pick a folder). Its pictures are shrunk once into small
  // JPEGs kept with Nimbus's data, and the Wallpapers tab just shows those: opening it reads nothing and decodes no photos.
  const WALL_DIR = path.join(app.getPath('userData'), 'wallthumbs'), WALL_INDEX = path.join(WALL_DIR, 'index.json');
  ipcMain.handle('wall:index', async () => {
    try { const x = JSON.parse(await fs.promises.readFile(WALL_INDEX, 'utf8')); return x.folder === cfg().wallFolder ? x : { folder: cfg().wallFolder, items: null }; } catch { return { folder: cfg().wallFolder, items: null }; }
  });
  let wallScanning = false;
  ipcMain.handle('wall:scan', async (e) => {
    if (wallScanning) return null;
    wallScanning = true;
    try {
      const folder = cfg().wallFolder;
      await fs.promises.mkdir(WALL_DIR, { recursive: true });
      const names = (await fs.promises.readdir(folder).catch(() => [])).filter((f) => IMG_EXT.test(f)).sort((a, b) => a.localeCompare(b));
      const items = [], keep = new Set(['index.json']);
      for (const [i, name] of names.entries()) {
        const p = path.join(folder, name), st = await fs.promises.stat(p).catch(() => null);
        if (!st) continue;
        const id = createHash('md5').update(p.toLowerCase() + '|' + st.mtimeMs + '|' + st.size).digest('hex').slice(0, 16) + '.jpg';
        const out = path.join(WALL_DIR, id);
        keep.add(id);
        if (!fs.existsSync(out)) { // only new or changed pictures are shrunk again
          let img = null;
          try { img = await nativeImage.createThumbFromPath(p, { width: 360, height: 220 }); } catch { /* format the shell can't preview */ }
          if (!img || img.isEmpty()) try { img = nativeImage.createFromPath(p).resize({ width: 360 }); } catch { img = null; }
          if (!img || img.isEmpty()) continue;
          await fs.promises.writeFile(out, img.toJPEG(82));
        }
        items.push({ name, path: p, thumb: pathToFileURL(out).href });
        if (i % 5 === 0 && !e.sender.isDestroyed()) e.sender.send('wall:progress', { done: i + 1, total: names.length });
      }
      for (const f of await fs.promises.readdir(WALL_DIR)) if (!keep.has(f)) await fs.promises.unlink(path.join(WALL_DIR, f)).catch(() => {});
      const index = { folder, items, at: Date.now() };
      await fs.promises.writeFile(WALL_INDEX, JSON.stringify(index));
      log(`wallpapers: ${items.length} pictures indexed`);
      return index;
    } finally { wallScanning = false; }
  });
  ipcMain.handle('wall:thumb', async (_e, p) => {
    try { return (await nativeImage.createThumbFromPath(p, { width: 360, height: 220 })).toDataURL(); } catch { /* format not supported by the shell */ }
    try { return nativeImage.createFromPath(p).resize({ width: 360 }).toDataURL(); } catch { return null; }
  });
};
