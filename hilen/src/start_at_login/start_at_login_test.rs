use super::{desktop_entry, run_command};

#[test]
fn a_plain_path_is_quoted() {
    assert_eq!(
        desktop_entry::desktop_entry("dimmer", "/home/me/bin/dimmer"),
        "[Desktop Entry]\nType=Application\nName=dimmer\nExec=\"/home/me/bin/dimmer\"\nX-GNOME-Autostart-enabled=true\n"
    );
}

#[test]
fn the_reserved_characters_are_escaped() {
    let entry = desktop_entry::desktop_entry("x", "/a b/$c\"d`e\\f%g");
    assert!(
        entry.contains("Exec=\"/a b/\\\\$c\\\\\"d\\\\`e\\\\\\\\f%%g\"\n"),
        "{entry}"
    );
}

/// A debug build that turned the start at login on leaves an entry that
/// starts it, the installed copy must not count that entry as its own.
#[test]
fn an_entry_starts_only_the_program_that_wrote_it() {
    let installed = "/home/me/.local/share/dimmer/dimmer";
    let entry = desktop_entry::desktop_entry("dimmer", installed);
    assert!(desktop_entry::starts(&entry, installed));
    assert!(!desktop_entry::starts(
        &entry,
        "/home/me/dev/apps/dimmer/target/release/dimmer"
    ));
    let odd = "/a b/$c\"d`e\\f%g";
    assert!(desktop_entry::starts(
        &desktop_entry::desktop_entry("x", odd),
        odd
    ));
    assert!(desktop_entry::starts(&entry.replace('\n', "\r\n"), installed));
    assert!(!desktop_entry::starts(
        "[Desktop Entry]\nType=Application\n",
        installed
    ));
}

#[test]
fn a_run_value_starts_only_its_exe_in_any_case() {
    let exe = r"C:\Users\me\AppData\Local\dimmer\dimmer.exe";
    let value = run_command::run_command(exe);
    assert_eq!(value, format!("\"{exe}\""));
    assert!(run_command::starts(&value, exe));
    assert!(run_command::starts(
        &value,
        r"c:\users\ME\appdata\local\Dimmer\DIMMER.EXE"
    ));
    assert!(!run_command::starts(
        &value,
        r"C:\dev\apps\dimmer\target\release\dimmer.exe"
    ));
    assert!(
        !run_command::starts(exe, exe),
        "a value without quotes is not ours"
    );
}
