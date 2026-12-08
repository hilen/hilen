# A change of the screens

`Display::on_change` calls the app each time the screens of the system change: a
screen plugged in or out, or a new size, place or scale of one. The code is
`hilen/src/window/display_change`.

```rust
Display::on_change(self, move || root.rescan());
```

- The call comes on the main thread, in a turn of the loop of its own, while the
  subscriber lives. 1 plug can call it more than once.
- The watch of the system starts at the first subscriber, an app with none has no
  watch.

## Each system

- macOS, an observer of `NSApplicationDidChangeScreenParametersNotification`, which
  AppKit posts when the screens change.
- Windows, a hidden window of the main thread takes `WM_DISPLAYCHANGE`, which Windows
  sends to every top level window. A message only window gets no message sent to
  every window, so the window has no parent.
- Linux, a thread reads the uevents of the kernel from a netlink socket. A `drm`
  uevent with `HOTPLUG=1` is a change, and so is an `add` or a `remove` of a `drm`
  device, like a connector of a DisplayPort chain. It is the same under X11 and
  Wayland, and the socket needs no rights.
- A phone and a page never call it.

## Checked

The unit tests send the message of each system themselves: a posted notification on
macOS, a `WM_DISPLAYCHANGE` sent to the window on Windows, and on Linux the parse of
the uevents and the open of the socket by a user with no rights. A real plug has not
been tried yet. Whether `Display::all` already has the new screens when the call comes
is not checked on any system.
