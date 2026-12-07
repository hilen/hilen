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
- Linux has no place of the icon, `icon` is `None`. The icon is a StatusNotifierItem on
  D-Bus through [ksni](https://github.com/iovxw/ksni), started with its async spawn on
  the runtime of the engine. Its blocking spawn starts a runtime of its own and panics
  inside the one the main thread runs in.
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
  way a menu does. On a Mac it is a panel that takes the keys and never activates the
  app, at the level of a menu with its shadow, the class swap of `extra_mac.rs` that
  [windows-more.md](windows-more.md) describes.
- Windows and Linux report a click anywhere else as a lost focus. A Mac does not: the
  panel loses the focus at the release of the click that opened it, so a popup there
  closed as soon as the mouse button went up. A Mac watches the presses of a mouse button
  in other apps instead, `OutsideClicks` in `extra_mac.rs`, a global monitor of AppKit.
  A press in this app, on the icon or in the panel, never reaches it.
- On Windows a click on the icon takes the focus from the open panel, and that closes it
  before the click itself comes. So a click within 400 ms after such a close does not
  open it again.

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
as an accessory app, with no Dock icon and no menu. The main window is made hidden and
counts as covered for the whole run, `redraw.rs`, so the queued work runs with no frame
of it and the panel draws on its own. No saved placement is applied to it. A headless
run ignores the hook.

A bundle of such an app sets `dock = false` in the `[mac]` table of `hilen.toml`. The
packaging then writes `LSUIElement` into the bundle, so macOS starts it with no Dock
icon before any code of the app runs. An app that starts with the user adds the
`start-at-login` feature, see [start-at-login.md](start-at-login.md).

## Tests

The UI test `Tray panel test` clicks the icon of a headless run, checks the place of the
panel, a tap into it, its see-through corner and back, and the closes on a second click
and on a click into another app. `save_window_shot` keeps the picture of the panel in a `--shots`
run. `place.rs` and `surface.rs` have unit tests. A headless run has no system tray, no
blur and no Dock, so the icons of the 3 systems, the blur, the hidden main window and the
watch of the clicks in other apps on a Mac are checked only by running an app.
