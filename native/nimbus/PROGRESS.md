# Nimbus in Rust: where the rewrite stands (2026-12-27)

Complete: `Nimbus.exe` (interface, no browser) and `NimbusHelper.exe` + `NimbusHook.dll` (Windows side). Everything the Electron
version (0.8.8) does is written, except what is listed below. Electron's files are gone from the source.

## Install
`install.cmd` runs `install-rust.ps1` and starts Nimbus; the same two files are in the zip of the Release, made by `.github/workflows/release.yml` (notes in `native/RELEASE.md`).
`install-rust.ps1` (`-StageOnly` prepares without installing), `uninstall-rust.ps1`.

## Trying it without installing
- `Nimbus.exe --bench <dir>`: draws to memory, JSON commands on stdin; nothing acts on the PC (App::ask/tell record it instead).
- `Nimbus.exe --beside <dir> [--lift px] [--listen]`: on the real screen next to the dock in use, with its own settings folder.

## Different from the Electron version
- iCal addresses on one line; updates are only announced (they open the release page); importing settings needs no restart.
- No fallback pictures for previews when Windows gives no live thumbnail.
- While a file is dragged out of a Stack the dock's drawing pauses (Windows' own drag loop).

## Not tried yet
(Installed in place of 0.8.8 on 2026-12-27, running well.) Real reboot, Sleep, second monitor, physical keyboard, dragging real files in and out by hand.

## After the user's yes
Electron's source, node_modules and install scripts were removed on 2026-12-27 (moved to the Recycle Bin). Left: package.json, package-lock.json, build.bat, build/installer.nsh, release.yml, dist/. Then: rename the *-rust.ps1 files, make Nimbus-Setup.exe without electron-builder (build.bat, installer.nsh, release.yml
still build the Electron one), README and pictures. Publishing needs a go-ahead of its own.
## HDR (2026-12-27)
With HDR on in Windows, frames go through a 3D table (hdr.rs) into an FP16 scRGB swap chain; whites and greys keep the SDR white level, strong colours get wider and up to 1.5x brighter. Setting `hdr` (Settings, Dock, HDR colors), on by default. HDR state is looked at every 4 s. Screenshots show the HDR dock too light: measure with the ignored test `hdr_on_the_screen` instead.  Not tried: HDR turned on/off in Windows while the dock runs; two screens. Wallpaper tab lists jxr/wdp/hdp.

## Light of the cursor (2026-12-27)
`El::lit` / `lit_over` (over pictures) with `kit::glow`: one light per window in `Ui` follows the cursor, drawn by `Painter::lit`. Wallpapers are sorted by date created, newest first, when the index is loaded.

## Third shape: the wide bar (`layout: "top"` or `"bottom"`)
As wide as the screen, 38 units high, at its top or bottom edge (`shell::wide`, `bar::wide`). The panel is a shape of its own that comes down below it on the
side of the button pressed (`Panel::side`); the bar keeps taking the mouse through `Win::band`, and the input window is cut to the two shapes.
Pop-ups, toasts and the island open downwards. `topVisibility` (default: always) is its own choice; when always shown it reserves a band with an
appbar on the main screen. On other screens it only comes out on hover, since no band is reserved there.

## Settings
Look has three pages (`samples::PAGES`); the other sections are cards (`settings::item`, `flag`, `two`). Switches are a pill and a dot that trade places, green on, red off (`kit::pill_dot`).
The wide bar has three heights (`barSize`), can stand off the edge (`barFloat`) and follows `corners`. If Windows moves the reserved band because its own taskbar is still there, it is asked for again (`dock::band`).

## Icons, speed and memory (2026-12-27)
- `images::symbol`: a plate with a clean sign gives the sign; anything else keeps its whole shape in tones of one colour. Look at every icon of the PC: `NIMBUS_SHEET=file.png cargo test icon_sheet -- --ignored`.
- `icons.rs`: icons stay ready in `<settings>/icons` (name = path, size and date of the program).
- 20 s after the panel closes `Gfx::rest` and `Walls::rest` give memory back. The music wave alone runs at about 50 frames a second.
- Bar buttons, folders and closed apps show their name under the pointer (`bar::told`, `pop::name`).

## Corners (2026-12-27)
`corners`: `default` (plain, after Fedora and Windows: flat edge-to-edge bar, 12 px panels, sections as symbols only with their names under the pointer), `rounded`, `square`. See `Theme::radius`/`outer`, `shell::ground` (`plain`), `panel::face`.
No style draws a contour around the bar, the dock or the notch (`ground`: `edge`, `flat`); panels keep theirs. Right click on a free place of the bar: `pop::of_bar`, from the cursor.

## Showing, colours, icons (2026-12-27)
- Helper `win.rs`: `front()` (Nimbus, Alt+Tab and Windows' own panels don't count as the app in front), `seen()` (without the invisible border), `covers()` (follows a dialog to its owner). A new helper starts from "nothing covered". Still for the main screen only: on the others a smart dock never hides.
- `accent: own` + `accentColor`: `theme::duo` gives two flat tones of the same hue, a light one (icons, buttons, sliders) and a dark one (plates; darker still, the bar). No gradients.
- Themed icons are larger (`bar::size_of_icons`); a thin line in place of the dot. Outline: sliders, switches and meters are contours (`kit::hollow`).

## Settings, eight pages (2026-12-27)
- One column of pages, each about one thing (`settings::PAGES`): Layout, Theme, Color, Icons / Behavior, Windows, Online, System. Every row is `settings::line` inside a `settings::list`; pictures only for what is seen.
- App icons (`iconTheme`), buttons (`controls`) and bar and panels (`barColor`) take the colour each by itself. `Config::checked` turns the old `controls: icons` and `tintGround` into these.

## Wallpaper, island, Alt+Tab (2026-12-27)
- `fade.rs`: a wallpaper picked in Nimbus comes out of the outlines of the new photo (0.9 s, own thread and device, HDR as on the desktop). Not in full screen, nor with Windows' animations off.
- `island.rs`: what is going on (`lives`: timer, an app's progress, an event within 15 min) stays beside the time (`beside`); resting on it opens it with its buttons. In the wide bar the time itself grows out of the bar (`Spot`), in the notch the notch does; with the bar out of sight it stays at the edge of the screen. It takes the mouse (`Bar::band`).
- Alt+Tab: helper `switch.rs` catches the keys and sends `switch` events, Nimbus `switch.rs` keeps the order of use, shows the live windows and switches. Setting `altTab`. With a program running as administrator in front Windows' own appears: the hook doesn't see those keys.
- The floating dock's island rises out of its edge (`Spot::sunk`), the notch grows itself; with the glass themes it stays apart. The song's pill is in the floating dock too (`media::part`), opening with the bar.
- Alt+Tab: live pictures are asked for before the window shows (`pop::picture`) and told to Windows only when they change; the light slides only to a neighbour (`leap`) and keeps up with held keys.