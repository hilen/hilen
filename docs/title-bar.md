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
  edge resizes it with `drag_resize_window`, with a resize cursor on hover, and no
  view gets that press. The app puts `WindowButtons` at the right end of its title
  bar, see below.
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

## Tests

`Own title bar` in `window/title_bar_test.rs` shows it in a real window with
`--present`, a run of the suite checks the state only. A headless run has no window of
the system, so the look, the drags and the window buttons are proven only in a real window: on
macOS in term, on Windows and Linux not yet.
