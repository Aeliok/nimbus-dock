# Nimbus: a dock for Windows

A dock that replaces the Windows taskbar. Written in Rust, drawn with Direct2D, no browser inside.

![Nimbus](docs/hero.png)

<p align="center"><img src="docs/dock.png"><br><sub>Dock, with the song that is playing</sub></p>
<p align="center"><img src="docs/island.png"><br><sub>Dynamic Island growing out of the dock</sub></p>
<p align="center"><img src="docs/notch.png"><br><sub>Notch</sub></p>

- **Four shapes:** a bar as wide as the screen at the bottom or on top (attached or floating, three heights), a dock, a notch. Always visible, smart or on hover.
- **Panel:**
  - Start, with search across apps, files, settings, math, unit and currency conversions, commands;
  - Home with the player in the middle (and a big one with synced lyrics), Controls, System (CPU, GPU, RAM, disk, network);
  - Calendar with reminders and Google or Outlook calendars, Weather, Wallpapers;
  - Clipboard and emoji, Notifications, Power, Settings.
- **Dynamic Island:** volume (replaces the Windows pop-up), timer, progress of an app, upcoming events, Bluetooth devices, new tracks. It grows out of the bar, the dock or the notch.
- **Alt+Tab** in the style of Nimbus, with live windows.
- **Music in the dock:** cover, progress and time left; a click opens a small player.
- **Dock icons:** a thin line for open apps, unread badges, progress; windows that fly into their icon when minimized; previews with Peek, jump lists with recent files.
- **Stacks:** folders in the dock. One click shows the latest files; drag them out into any app, or drop files on a Stack to copy them there.
- **Look:** Nimbus (OLED black), Dark glass and Light glass; default, rounded or square corners; themed, glyph, outline or original icons.
- **Colours:** taken from the wallpaper, or two tones of a colour you pick. HDR when Windows has it on.
- **Wallpapers:** a tab for your folder, `.jxr` included, and a transition that starts from the outlines of the new picture.
- **Windows integration:** Windows key, Win+1…9, Win+S/A/N/V (a small hook inside Explorer, `native/hook`, catches the Windows key in games too), tray icons, virtual desktops, a dock on every monitor, Bluetooth batteries, volume of each app.

## Screenshots

| Start | Settings |
|---|---|
| ![Start](docs/panel-start.png) | ![Settings](docs/panel-settings.png) |
| **Controls** | **System** |
| ![Controls](docs/panel-controls.png) | ![System](docs/panel-monitor.png) |
| **Calendar** | **Weather** |
| ![Calendar](docs/panel-calendar.png) | ![Weather](docs/panel-weather.png) |
| **Music** | **Clipboard** |
| ![Music](docs/panel-music.png) | ![Clipboard](docs/panel-clipboard.png) |

## Install
Windows 11, 64 bit. Download `Nimbus.zip` from the latest [Release](https://github.com/Aeliok/nimbus-dock/releases/latest), extract it and double click `install.cmd`. No administrator rights needed. The program isn't signed, so Windows may ask before running it.

It installs in `%LOCALAPPDATA%\Programs\Nimbus`, keeps its settings in `%APPDATA%\Nimbus`, and is removed from Windows' Installed apps. When a new version is out Nimbus tells you and opens its page.

Coming from 0.7.5 or older: quit it and uninstall it first, it doesn't update to this one by itself.

## Known limits
- Over games in exclusive full screen, and with a program running as administrator in front, Windows' own Alt+Tab appears.
- Little tried with more than one monitor.

## Build it yourself
Install [Rust](https://rustup.rs) with the Visual C++ build tools, then:

```
cd native
cargo build --release
cd ..
install.cmd
```

## Publish a version
Change `version` in `native/nimbus/Cargo.toml` and the notes in `native/RELEASE.md`, and commit to `main`: GitHub Actions builds it and makes the Release.

## Layout
- `native/nimbus`: the dock, the panel, everything that is seen
- `native/helper`: Windows integration (taskbar, tray, keys, media, audio, notifications, virtual desktops)
- `native/hook`: the small DLL inside Explorer
- `install-rust.ps1`, `uninstall-rust.ps1`: what `install.cmd` and Windows' uninstall run

Author: aeliok
