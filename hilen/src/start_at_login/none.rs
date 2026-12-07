use anyhow::{Result, bail};

pub(super) fn is_on() -> bool {
    false
}

pub(super) fn set(on: bool) -> Result<()> {
    bail!(
        "this system has no start at login in the engine, it stays {}",
        if on { "off" } else { "on" }
    )
}
