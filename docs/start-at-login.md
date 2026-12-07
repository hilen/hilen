# Start at login

The `start-at-login` feature, off by default, starts the app when the user logs in.
The code is `hilen/src/start_at_login`.

```rust
use hilen::start_at_login::StartAtLogin;

let on = StartAtLogin::is_on();
StartAtLogin::set(true)?;
```

`is_on` asks the system each time, the user can change it in the settings of the
system too. A switch for it reads `is_on` each time it is shown. `set` gives the error
of the system when it refuses.

## Each system

- macOS, `SMAppService.mainAppService` of ServiceManagement. The app shows under Open
  at Login in System Settings. It needs macOS 13 or newer. A bundle signed for 1
  machine by `build/release/mac_install.py` is accepted, a bare binary from
  `cargo run` has not been tried. `is_on` is true only for the status
  `Enabled`, a status that waits for the approval of the user counts as off.
- Windows, a value named after the exe in
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, the quoted path of the exe.
- Linux, `~/.config/autostart/<exe name>.desktop`. An AppImage puts the path of the
  AppImage file into it, from `APPIMAGE`, since its mount is gone after it ends. The
  text follows the quoting rules of the Desktop Entry spec, `desktop_entry.rs`.
- Every other system answers `false` and an error.

## Checked

The Mac part ran in Dimmer, a bundle in `/Applications`. The Windows and Linux parts
have not run on a real machine yet, only the text of the Linux entry has unit tests,
`start_at_login_test.rs`.
