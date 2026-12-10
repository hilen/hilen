/// The autostart file of the Desktop Entry spec.
pub(super) fn desktop_entry(name: &str, program: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName={name}\n{}\nX-GNOME-Autostart-enabled=true\n",
        exec_line(program)
    )
}

/// Whether the autostart file `entry` starts `program`. A file another copy
/// of the app wrote, like a debug build, starts another program.
pub(super) fn starts(entry: &str, program: &str) -> bool {
    let exec = exec_line(program);
    entry.lines().any(|line| line.trim_end() == exec)
}

/// The spec unescapes a value first and splits the quoted arguments after,
/// so a backslash in the path is written 4 times and the quote, backtick and
/// dollar get 2 before them.
fn exec_line(program: &str) -> String {
    let mut exec = String::from("Exec=\"");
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
    exec
}
