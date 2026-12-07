use super::desktop_entry::desktop_entry;

#[test]
fn a_plain_path_is_quoted() {
    assert_eq!(
        desktop_entry("dimmer", "/home/me/bin/dimmer"),
        "[Desktop Entry]\nType=Application\nName=dimmer\nExec=\"/home/me/bin/dimmer\"\nX-GNOME-Autostart-enabled=true\n"
    );
}

#[test]
fn the_reserved_characters_are_escaped() {
    let entry = desktop_entry("x", "/a b/$c\"d`e\\f%g");
    assert!(
        entry.contains("Exec=\"/a b/\\\\$c\\\\\"d\\\\`e\\\\\\\\f%%g\"\n"),
        "{entry}"
    );
}
