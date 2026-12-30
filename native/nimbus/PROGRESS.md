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
- The floating dock's island rises out of its edge (`Spot::sunk`), the notch grows itself; with the glass themes it stays apart.
- Alt+Tab: live pictures are asked for before the window shows (`pop::picture`) and told to Windows only when they change; the light slides only to a neighbour (`leap`) and keeps up with held keys.
- The song's pill and the pop-up player are gone (after the published 0.9.0). While something plays the song stands in the bar itself, beside the quick settings (`island::beside_song`; the bar keeps room with the key `songplace`; `Place`). What grows there has the ground of the bar (`shell::ground` with `fused`) and no edge towards it: resting on it brings the keys (`media::few_keys`), a press the whole player (`island::player`, `media::mini` over `media::backdrop`), other notices come there too. The player closes with a second press or one elsewhere. The song goes 1.5 s after the sound stops, not under the mouse nor with the player open. Without a song the island comes out of the middle as before (`island::view`). Chat and call apps are left out by the helper (`TALK` in `helper/src/media.rs`).

## What a taskbar must have (2026-12-29)
- Volume keys: the helper's event `volume` carries `key: true` and is sent at the limits too, so the pop-up shows even when nothing changed; it also shows over full-screen games (`island::over_game`).
- Notifications: `notes::parse` reads launch, buttons and inputs; `toast.rs` shows them, one line to reply in; helper `apps.rs` answers through the app's own COM activator. Apps that can't be answered that way and have buttons keep Windows' banner (`learn`, registry `HKCU\Software\Nimbus\LeftToWindows`).
- Icons: files dropped on one open with it (`sys::open_with`), 650 ms over it brings its window. Ctrl+Shift+click or the menu: as administrator. The menu lists the app's jump list (`tasks`, `runtask`).
- Microphone and camera (`bar::listening`): only while in use, from the registry's ConsentStore; a press mutes the microphone. Also a row in Controls.
- Bluetooth page in Controls connects paired headphones (`audio::bt_connect`). Power offers "Update and shut down/restart" when Windows has updates ready.
- `update.rs`: Settings, System downloads the release's zip from GitHub, checks its size and SHA-256 and runs its installer.
- Several monitors: volume (`osd.rs`) and notifications appear on the one in use (`App::screen_in_use`). Low battery and brightness pop-ups for portable PCs.
- `uia.rs`: names of everything for screen readers (UI Automation, on the input window), Tab/Enter/Space in the panels, `STILL` when Windows' animation effects are off. New buttons with only a symbol need `.named()` or an entry in `says`.
- Not tried on real hardware: second monitor, battery, brightness, a real chat app's reply, the update installing itself.

## Three looks (2026-12-29)
- `theme`: `nimbus` (black), `white`, `glass` (see-through). Gone: light glass, `material` (smoked, album), `barColor`; `Config::checked` turns old files into these.
- See-through: the wallpaper (not the windows) behind one of `look::BLURS` (`mica`, `clear`, `frost`: `blur`), under a shade as thick as `glassTransparency` says. Bright wallpapers are turned down until white words can be read (tested).
- `transparency`: the black or white bar without blur; the panels stay nearly solid. `Theme::bar` paints the bar and what grows out of it, `Theme::base` the panel; with `sheer()` nothing may be painted twice.
- The colour goes on icons and buttons only.

## At a glance, and three islands (2026-12-29)
Only for the wide bar, all off by default; the page "On the bar" in Settings, and "Three islands" in Layout.
- `barWeather`, `barCpu`, `barRam`, `barVol`, `barTitle`. `dock::load` measures every second, over a game too, and draws only while the bar is in sight. What doesn't fit beside the time is left out (`bar::wide`).
- `barIslands`: `bar::wide` also says where its three parts are, `shell::wide` paints a ground for each (`island::joint` for the round corners at the side of the screen). `Win::areas` is what takes the mouse: `App::follow` cuts the window to it, so the gaps belong to the windows below.
- What grows from the song can be wider than it: `songair` widens its island first.
- Test: bench `t-bar.js`; the others also with everything on, through the `CFG` variable.
- App icons take their two tones from `theme::signs`, further apart than `duo` (at least 7:1, tested); a dark full disc like Steam's gives way to the plate (`images::styled`).

## 2026-12-29: islands of the buttons, previews

- `card.rs`: each button of the bar (network, volume, battery, bell, time, power, weather, processor, memory) opens an island of its own above it (`pop::card`, drawn by `pop::grown`, one piece with the bar). "Show more" opens the whole section in the same place (`pop::expand`, `panel.at`). Start still opens the panel; so do the shortcuts and the notch.
- Programs that use the most: `NtQuerySystemInformation`, only while that island is open.
- Previews: a x on each, middle button closes too. Nimbus' windows are excluded from Peek (`app::make_window`): before, Windows hid the bar too. The window is shown only while the pointer is on its picture, not on the title or the x.

## Motion (29 December 2026)

Shapes (islands, player, panel, dock) move on springs: `Ui::spring` / `Ui::jump` in `ui.rs`; colours and opacity still use `Ui::to`. The bar waits for an island that is still going back into it (`Pop::returns`). An island opened in place of another melts into it (`Pop.before`); expanded, the panel grows from it (`Panel.from`). The feet of the islands are icons.

## The same in every layout (29 December 2026)
- Whatever is added must be there in the dock, the notch and the wide bar (top, bottom, floating, islands), in black, white and glass: look at all of them before it is finished.
- The song stands flush with the bar, over its blurred cover. It is one picture through the bar and what grows out of it (`media::Spread`, `behind_song`, `behind_out`): blurred in the bar, in focus as the player opens. The notch wears it whole (`media::worn`).
- Everything that comes out of the bar goes back into it as a drop (`liquid.rs`): islands of the buttons, the player, notices and the panel, in every layout. What it holds is drawn towards the bar, the outline goes from the box to a swell (`Drop::outline`), then two ripples run along the edge (`ripples`). All of it is driven by springs, so it can turn round halfway. Films of it: `t-ret.js`.
- From one section of the panel to another (`Way`, `leave`, `ghost` in `panel.rs`): what was there is drawn once more from the tree of the last frame, going away on the side opposite to the new one, whose pieces come in one after the other; pages inside a section go deeper or back, those of the settings up or down. The mark behind the chosen button flows between them (`mark`). The panel then hangs from its top (`turned`), so its header rides on the edge while the size changes. Films: `t-sec.js`.
- What moves slowly (the bars of the song) asks for its next frame after some ms (`Ui::keep_calm`, `App::slowly`), whatever the screen's rate.
- `island::joint` is the wave with which the bar swells into what grows out of it, also through glass (`Painter::through_shape`). The islands of the buttons grow out of the compact dock as out of the bar; with `barIslands` the island of the time widens for its own (`pop::needs`).
- The values (`bar::values`) are in the compact dock too, the notch has none; the window title is only in the wide bar. The wheel turns the volume on the notch as well.
- Icons: `icons_circum.rs` (Circum, MPL-2.0, filled, thickened by `Gfx::thicker`), and `icons_data.rs` for what it lacks and for our own, such as the Wi-Fi with four arcs.

## Nobody is left without a bar (30 December 2026)
- `app.rs guard` (every 2 s): what should be on screen is put back if another program hides, moves, shrinks or lowers it; a minimized window comes back at once (`WM_SIZE` in `wndproc`).
- A crash of Nimbus (exit code 0xC…): the helper starts it again, at most three times in five minutes, then says so and leaves Windows' taskbar (`helper/sys.rs watchdog_relaunch`). Task Manager and the installer don't count as crashes.
- A helper that stops answering for 45 s is replaced (`dock.rs beat`, `pong`).
- Both ended by force: `NimbusHook.dll`, inside Explorer, shows the taskbar again after 20 s (`look_after`, property `NimbusHid`). Test: `NIMBUS_HOOK=<dll> cargo test -p nimbus-helper -- --include-ignored the_taskbar`.
- A monitor pulled out crashed the dock at the next Start (`cursor_win`): windows never keep the number of a screen that is gone.
- A shutdown stopped by another program, no screen or no graphics at sign-in, a frame the screen never asks for, a settings file with a BOM.
- Not tried on the real thing: sleep, a graphics driver reset, a stopped shutdown, a real second monitor, Explorer started again.

## Notch and tray (30 December 2026)
- The cover worn by the notch fades to the notch's own colour at both ends, and goes away when the song is paused; the notch then shows the time (`island::sings`, `media::worn`).
- The menu of a tray app (right click) leaves the dock open: `Dock.lent`, `App::lent`; a press on something lying over the dock is not passed on to it (`App::mine`). Test: `t-tray.js`.
