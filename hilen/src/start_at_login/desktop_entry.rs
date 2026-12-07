/// The autostart file of the Desktop Entry spec. The spec unescapes a value
/// first and splits the quoted arguments after, so a backslash in the path
/// is written 4 times and the quote, backtick and dollar get 2 before them.
pub(super) fn desktop_entry(name: &str, program: &str) -> String {
    let mut exec = String::from("\"");
    for c in program.chars() {
        match c {
            '"' | '`' | '$' => {
                exec.push_str("\\\\");
                exec.push(c);
            }
            '\\' => exec.push_str("\\\\\\\\"),
            '%' => exec.push_str("%%"),
            _ => exec.push(c),
        }
    }
    exec.push('"');
    format!("[Desktop Entry]\nType=Application\nName={name}\nExec={exec}\nX-GNOME-Autostart-enabled=true\n")
}
