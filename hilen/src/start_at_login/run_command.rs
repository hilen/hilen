/// The value of the Run key of the registry that starts `exe`.
pub(super) fn run_command(exe: &str) -> String {
    format!("\"{exe}\"")
}

/// Whether the Run key `value` starts `exe`. A path on Windows ignores case.
pub(super) fn starts(value: &str, exe: &str) -> bool {
    value.to_lowercase() == run_command(exe).to_lowercase()
}
