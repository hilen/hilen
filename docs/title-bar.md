# Own title bar

`Window::set_own_title_bar(true)` takes the title bar of the system from the main
window, for an app that draws its own, like a row of tabs. The code is
`hilen/src/window/title_bar.rs`. Called in `App::before_launch` it is read when the
window is made, so the first frame has it. Until the window is up the calls of this
module ask no window, `AppHandler::main_window_up`.

- macOS: the window keeps its frame and its 3 buttons. The title bar is see-through
  with no title, the views draw under it, and `setMovable(false)` gives a press there
  to the view. `Window::title_bar_buttons` is the frame of the 3 buttons in the points
  of the window, read from `NSWindow`, `None` in full screen.
- Windows and Linux: the window has no decorations. A left press within 6 pixels of an
  edge, or within 40 pixels of the bottom right corner both ways, resizes it with
  `drag_resize_window`, with a resize cursor on hover, and no view gets that press.
  The app puts `WindowButtons` at the right end of its title bar and `ResizeGrip` in
  the corner, see below.
- `Window::start_drag` on a left press moves the window with the pointer until the
  release, for the empty part of a strip.
- `Window::is_maximized` and `Window::on_maximized` follow every resize, also a
  maximize by the system.

## Window buttons

`WindowButtons` in `ui/views/complex/window_buttons/` is minimize, maximize and close
for a window with no frame of the system. They call `Window::minimize`,
`Window::set_maximized` and `AppRunner::stop`, the same path as the close of the
system. Maximize shows the Lucide `copy` while the window is maximized, the restore.

- The app places it `WindowButtons::WIDTH` wide, 46 points a button like Windows,
  at the right end of its strip, and ends its row where `WindowButtons::needed()`
  says the buttons show.
- The view hides its buttons where the system keeps its own: on macOS, in full
  screen, with the title bar of the system, on a phone and in a browser. Only the
  buttons hide, so the view keeps its size events and shows them again when needed.
- `WindowButtonsColors` comes from `TabRowColors` with `into`: the icon in the text
  color of the tabs, the fill of a hovered tab, and the red `#E81123` with a white
  icon on close. `set_colors` changes them.
- `Window buttons test` shows them on every platform with a pointer, a headless run
  has no window of the system, so it checks the look and the hover only.

## Resize grip

`ResizeGrip` in `ui/views/complex/resize_grip/` is a filled triangle, 24 pixels of the
screen, in the bottom right corner where the 40 pixel corner resizes the window, like
the grip of the Alacritty fork.

- The app adds it last in its root view, so it draws in front of all of it, and the
  view puts itself in the corner. It takes no press, the edge resize gets the press
  before any view.
- It hides where the window has the frame of the system or does not change its size:
  on macOS, with the title bar of the system, maximized, in full screen, on a phone
  and in a browser. Only the triangle hides, so the view sees when it is needed again.
- The fill is the icon color of `WindowButtons` by default, `set_fill` takes the color
  of the app.
- `Resize grip test` shows it on every platform, a press on it reaches the view under
  it. The size of the corner is a unit test in `window/title_bar.rs`.

## Tests

`Own title bar` in `window/title_bar_test.rs` shows it in a real window with
`--present`, a run of the suite checks the state only. A headless run has no window of
the system, so the look, the drags and the window buttons are proven only in a real
window. On macOS term proves them. On Linux with GNOME on Wayland term proves the edge
resize, maximize, restore and close, and a press on minimize reaches winit. Windows and
X11 are not proven yet, see the roadmap.
