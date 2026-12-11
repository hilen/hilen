# Tray

The `tray` feature: an icon in the menu bar of a Mac and in the tray of Windows and
Linux, the panel a click on it opens, and an app that lives only there. Off by default.
A phone and a page answer `TrayIcon::new` with an error. The code is `hilen/src/tray/`.

```rust
#[view]
struct Root {
    icon:  Option<TrayIcon>,
    panel: Option<TrayPanel>,
}

impl Setup for Root {
    fn setup(mut self: Weak<Self>) {
        self.panel = Some(TrayPanel::new((320, 260), || MonitorsView::new()));
        match TrayIcon::new(include_bytes!("../../assets/images/tray.png"), "Dimmer", move |click| {
            if let Some(panel) = self.panel.as_mut()
                && let Err(err) = panel.toggle(&click)
            {
                error!("The panel did not open: {err:#}");
            }
        }) {
            Ok(icon) => self.icon = Some(icon),
            Err(err) => error!("No tray icon: {err:#}"),
        }
    }
}
```

## The icon

- The png is a glyph in black on nothing. A Mac takes it as a template image, 18 points
  high, and draws it in the color of its menu bar. Windows draws it white on a dark
  taskbar and black on a light one, from `SystemUsesLightTheme` in the registry. Linux
  draws it white.
- `on_click` runs on the main thread in the next turn of the loop, with a `TrayClick`:
  the icon and the click in points on the screens of `Display::all`. A Mac reports the
  press, the way a menu of the bar opens, Windows the release.
- On GNOME the hilen GNOME Shell extension shows the icon, see the GNOME section, and
  `icon` is where the icon is. Anywhere else on Linux, and on GNOME while that extension
  does not run, the icon is a StatusNotifierItem on D-Bus through
  [ksni](https://github.com/iovxw/ksni), started with its async spawn on the runtime of
  the engine. Its blocking spawn starts a runtime of its own and panics inside the one
  the main thread runs in. That protocol tells only where the click was, so `icon` is
  `None`. `tray/linux.rs` picks one of the 2 and switches when the extension comes or
  goes.
- Windows gives each icon a hidden window for the messages of the tray. The icon goes up
  again when Explorer starts again, on its `TaskbarCreated` message. A click gives the
  app the foreground, else the panel opens behind the window in front.
- Dropping the `TrayIcon` takes the icon away.

## The panel

`TrayPanel` opens under the icon of a click, `toggle` for a click on the icon, `open` and
`close` from code. The content is made again by its function for every opening, and
`set_size` changes the size from the next opening on, for a height that follows the
rows of the content.

- The panel opens under an icon in the upper half of its screen, like the menu bar of a
  Mac, and over an icon in the lower half, like the taskbar of Windows. Its left edge is
  at the left edge of the icon, and it stays whole on the screen under the icon,
  `place.rs`.
- It is an extra window with the popup style of `window/extra`, `ExtraStyle`: no title
  bar, no taskbar button, over every window, and it closes on a click anywhere else, the
  way a menu does. On GNOME the extension keeps it out of the window list. On another
  Linux desktop under Wayland it has a taskbar button, winit has no way to ask for less
  there. On a Mac it is a panel that takes the keys and never activates the
  app, at the level of a menu with its shadow, the class swap of `extra_mac.rs` that
  [windows-more.md](windows-more.md) describes.
- Windows and Linux report a click anywhere else as a lost focus. A Mac does not: the
  panel loses the focus at the release of the click that opened it, so a popup there
  closed as soon as the mouse button went up. A Mac watches the presses of a mouse button
  in other apps instead, `OutsideClicks` in `extra_mac.rs`, a global monitor of AppKit.
  A press in this app, on the icon or in the panel, never reaches it.
- A lost focus closes the panel only after it had the focus once, `had_focus` in
  `window/extra/registry.rs`. winit on X11 reports the focus a window has at its map,
  before the window manager gives it, so every panel on X11 closed as soon as it opened.
- On Windows a click on the icon takes the focus from the open panel, and that closes it
  before the click itself comes. So a click within 400 ms after such a close does not
  open it again.
- An event of an extra window that closed already, like the close request of the GNOME
  extension, is dropped in `window_event` of `app_handler.rs`. It never reaches the main
  window, where a close request quits the app.

## GNOME

GNOME has no tray of its own. The AppIndicator extension of Ubuntu shows a
StatusNotifierItem, but a single click on an icon with no menu does nothing there. It
calls `Activate` only on a double click, `_maybeHandleDoubleClick` in
`indicatorStatusIcon.js`, with no setting for it. A Wayland window cannot pick its place
either, `set_outer_position` of winit does nothing there, so GNOME puts the panel at the
top left. GNOME 46 also has no protocol for a window to leave the window list.

So the engine has a GNOME Shell extension of its own, `hilen-tray@hilen.github.io`, in
`tray/gnome/ts/extension/`:

- It is TypeScript, checked against the GNOME 46 types of
  [@girs/gnome-shell](https://github.com/gjsify/gnome-shell). `make gnome-tray` builds
  it with `tsc`. The built `extension.js` is in git and the engine embeds it, so a build
  of the engine needs no Node. Its `shell-version` lists 45 and 46, only 46 is checked.
- It owns `io.github.hilen.Tray` on the session bus, with `AddIcon`, `RemoveIcon`,
  `Launch`, the signal `Clicked` and the property `Version`. The engine uses it only
  when `Version` matches `VERSION` in `tray/gnome/mod.rs`.
- It shows each icon as a button in the bar, and a single press sends `Clicked` with the
  place of the icon. `TrayClick::icon` is that place.
- When GNOME maps a window titled `Tray panel`, the extension moves it next to the icon
  of its app, inside the work area of the screen, with the `GAP` and `MARGIN` of
  `place.rs` times the scale of the shell. It keeps it above and gives it the focus.
- Only a window of a client that the shell started itself can leave the window list,
  through `hide_from_window_list` of `Meta.WaylandClient`. So a tray-only app on GNOME
  under Wayland calls `Launch` before anything of the app runs, `gnome::hand_off`, and
  ends. The extension starts it again as its own client with the same arguments, folder
  and environment, plus `HILEN_TRAY_HOST=child`, and hides every window of it. Such a
  window carries no process id of the app, so the extension finds the app of a window
  through `owns_window`.
- A process the app starts itself, like the new binary of a self update, is no client
  of the extension. `Updater::relaunch` takes `HILEN_TRAY_HOST=child` out of its
  environment, `gnome::drop_child_mark`, so it hands off again. An `off` stays.
- A press on the bar or on a bare desktop leaves the focus on the panel. On a press
  outside every panel and every icon the extension closes the panel with `delete`.
- It stays on in the lock screen, through `session-modes`, and hides its icons there.

The engine writes the extension into `~/.local/share/gnome-shell/extensions` when the
files differ, `tray/gnome/install.rs`. GNOME Shell looks for extensions only when it
starts, so a first install works from the next login on. Then the engine turns it on
through `EnableExtension` of `org.gnome.Shell.Extensions`, unless `disabled-extensions`
holds it, which means the user turned it off. `HILEN_TRAY_HOST=off` keeps a process on
ksni. While the extension is off or runs another version, the icon is a
StatusNotifierItem through ksni, with the limits above.

The X11 system tray of GNOME 46 is no way out:

- GNOME passes every click to an icon of the X11 tray with the time of the click, and
  keeps the icon window at the place of the icon on screen. An app on X11 through
  XWayland gets a single click and the place for its panel that way.
- GNOME makes the window that holds an X11 icon with the visual of the icon and no
  colormap, `na_xembed_add_window`, and later calls `XSetWindowBackground` on it with no
  error trap. For an icon with any visual other than the root one, like a 32-bit one
  with alpha, X refuses that window, and the call ends the whole session with
  `BadWindow`. The visual the tray offers in `_NET_SYSTEM_TRAY_VISUAL` is not the root
  one either.
- An icon with the root visual docks, and a click opens the panel under it with the
  focus when the panel window carries the time of the click as `_NET_WM_USER_TIME`. But
  when the tray goes off and on with such an icon in it and the icon docks again, a
  nested GNOME Shell crashes with a segfault in mutter. Which step causes the crash is
  not known.

Try anything for GNOME in a nested or a headless GNOME Shell, never in the session of the
user, so a crash ends only that shell. `tests/gnome.rs` of the `tray-test` crate has the
setup:

- A D-Bus daemon of its own, with a config that names only the services the test needs.
  Then no portal or other service of the desktop starts there, crashes, and shows an
  alert in the session of the user.
- A service that the bus starts gets the environment of the daemon, not of the caller,
  so the folders and `DCONF_PROFILE` go to the daemon. The settings store is a
  `DCONF_PROFILE` with `user-db:<name>` of letters only. A dash in the name breaks the
  D-Bus path of the dconf writer, and the write hangs.
- `--mode=user`, else the shell takes the session mode of the user from
  `GNOME_SHELL_SESSION_MODE`, like the one of Ubuntu with its desktop icons.
- `--no-x11`. With X11 the display comes up only when something answers `StartUnit` of
  `org.freedesktop.systemd1` with a `JobRemoved` of `done`.
- The theme of the system comes from the XDG desktop portal. To follow it, add the
  services of `xdg-desktop-portal`, its `gnome` and `gtk` backends and the permission
  store to the bus, and give the daemon the `WAYLAND_DISPLAY` of the test shell. Else a
  backend starts with no display and crashes.

## See-through

The panel is see-through with the desktop blurred behind it where the system blurs:
always on macOS and on Linux under KDE on Wayland, through `set_blur` of winit. Anywhere
else the desktop would show sharp behind the views, so the panel is solid and square, a
round panel would show the clear color in its corners.

- The surface of the window picks premultiplied alpha first, then postmultiplied,
  `window/surface.rs`, and keeps it at every configure. A surface with neither keeps the
  window solid.
- The window clears with no alpha, and `UIManager::set_clear_color` leaves it that way.
  A clear color that is not solid draws every frame whole, `state/kept.rs`, so no partial
  frame mixes with old pixels.
- Windows 11 has a blur of its own, not used yet, see [roadmap.md](roadmap.md).

## An app in the tray only

`App::tray_only` returns true for an app that has no window of its own. A Mac starts it
as an accessory app, with no Dock icon and no menu. The main window never shows. It
counts as covered for the whole run, `redraw.rs`, so the queued work runs with no frame
of it and the panel draws on its own. It never gets a picture either, `frame_target` in
`window/state.rs`. Wayland cannot hide a window, it shows one as soon as it has a
picture, and winit ignores `with_visible(false)` there. No saved placement is applied to it. A headless
run ignores the hook.

A bundle of such an app sets `dock = false` in the `[mac]` table of `hilen.toml`. The
packaging then writes `LSUIElement` into the bundle, so macOS starts it with no Dock
icon before any code of the app runs. An app that starts with the user adds the
`start-at-login` feature, see [start-at-login.md](start-at-login.md).

## Tests

The UI test `Tray panel test` clicks the icon of a headless run, checks the place of the
panel, a tap into it, its see-through corner and back, and the closes on a second click
and on a click into another app. `Tray panel focus test` checks that a lost focus the
panel never had leaves it open, and that a focus it had and lost closes it. `save_window_shot` keeps the picture of the panel in a `--shots`
run. `place.rs` and `surface.rs` have unit tests. A headless run has no system tray, no
blur and no Dock, so the icons of a Mac and Windows, the blur, the hidden main window
there and the watch of the clicks in other apps on a Mac are checked only by running an
app.

`make gnome-tray-test` runs `tests/gnome.rs` of the `tray-test` crate, which a normal
run skips. It starts a headless GNOME Shell with the extension and a probe extension,
`tray/gnome/ts/probe/`, runs the tray app of that crate, and clicks with a virtual
pointer. It checks the hand-off, the icon, the place of the panel under the icon, the
window list, the focus, the main window with no picture, and the closes on a press on
the desktop and on a second click. It needs GNOME Shell 45 or 46 on the machine.

`hilen-inspect tray` plays a click on the icon of a headless app, so the panel of an
app opens there too, and `hilen-inspect --window <n>` reads and drives it, see
[inspect.md](inspect.md).
