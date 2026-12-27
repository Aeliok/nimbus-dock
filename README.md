# Nimbus — a dock for Windows

A custom dock that replaces the Windows taskbar.

![Nimbus panel](docs/hero-panel.png)

<p align="center"><img src="docs/hero.png" width="49%"> <img src="docs/notch.png" width="49%"></p>
<p align="center"><sub>Floating dock · Notch pill</sub></p>

- **Layouts:** Floating dock or Notch pill, morphing into a panel.
- **Panel tabs:**
  - Start, with search across apps, files, settings, math, unit/currency conversions and commands;
  - Home with the player in the middle (and a big one with synced lyrics), Controls, System (CPU, GPU, RAM, disk, network);
  - Calendar with reminders and Google/Outlook calendars, Weather, Wallpapers;
  - Clipboard and emoji, Notifications, Power, Settings.
- **Dynamic Island:** volume (replaces the Windows pop-up), timer, upcoming events, Bluetooth devices and new tracks.
- **Dock icons:** a pulsing line when an app asks for attention, unread badges, progress bars; window snapping from the app menu.
- **Stacks:** folders in the dock (drop a folder on it, or Settings → Add folder). One click shows the latest files, with thumbnails for pictures and videos; drag files out into any app, or drop files on a Stack to copy them into its folder.
- **App icons:** Original, Themed (accent colors, like Pixel), Glyph or Outline (like Niagara Launcher), adapting to dark and light themes.
- **Audio:** volume of each app in Controls; mouse wheel on any slider.
- **Reliability:** a watchdog restarts Nimbus if it stops responding; clicks Windows swallows are replayed.
- **Themes:** Nimbus (OLED black), Dark glass and Light glass.
- **Colours from the wallpaper:** the whole dock takes the colour you see in the picture, vivid or faint as it is there; a black and white picture gives a black and grey dock.
- **Materials:** Solid, Smoked glass and Album art.
- **Windows integration:**
  - Windows key and Win+1…9, Win+S/A/N/V; a small hook inside Explorer (`NimbusHook.dll`, source in `native/hook`) catches the Windows key in games and admin apps too, and leaves Windows' Start alone when Nimbus isn't running;
  - right-click any app in Start to pin it;
  - tray icons and minimize animation onto dock icons;
  - window previews with Peek, jump-list menus with recent files;
  - virtual desktops, a dock on every monitor, Bluetooth batteries.

## Screenshots

| Start | Controls |
|---|---|
| ![Start](docs/panel-start.png) | ![Controls](docs/panel-controls.png) |
| **Music** | **System** |
| ![Music](docs/panel-music.png) | ![System](docs/panel-monitor.png) |
| **Calendar** | **Weather** |
| ![Calendar](docs/panel-calendar.png) | ![Weather](docs/panel-weather.png) |
| **Clipboard** | **With a black and white wallpaper** |
| ![Clipboard](docs/panel-clipboard.png) | ![Nimbus theme](docs/theme-nimbus.png) |

## Install
Download `Nimbus-Setup.exe` from the latest [Release](https://github.com/Aeliok/nimbus-dock/releases/latest). Later versions install themselves (Settings → Updates). The source here can be ahead of the latest Release: to run it, use install.ps1 (see Layout).

## Build it yourself
Install [Node.js](https://nodejs.org) and [Rust](https://rustup.rs) (with the Visual C++ build tools), then right-click `build.bat` → Run as administrator. The installer ends up in `dist\`.

## Publish a version
1. Bump `version` in `package.json` (e.g. `0.4.2`).
2. Commit to `main` (or run it manually: Actions → Release → Run workflow).
3. GitHub Actions builds the helper and the installer and publishes them as a Release; installed copies of Nimbus update themselves.

## Layout
- `main.js` — main process (one dock per screen, popups, clipboard, updates)
- `renderer/` — UI (dock and panel, popups, notification toasts)
- `main/` — what the main process asks the web, Wi-Fi, wallpapers
- `native/helper` — Windows integration, in Rust (taskbar, tray, keys, media, audio, notifications, virtual desktops…)
- `native/hook` — the small DLL inside Explorer
- `build/installer.nsh` — what the installer does besides copying files
- `install.ps1` — installs straight from this folder, without the installer

Author: aeliok
