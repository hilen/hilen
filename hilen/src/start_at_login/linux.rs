use std::{
    env::{current_exe, var_os},
    fs::{create_dir_all, remove_file, write},
    path::PathBuf,
};

use anyhow::{Result, anyhow};

use super::desktop_entry::desktop_entry;

// An AppImage runs from a mount that is gone after it ends, its own file is
// what has to start again.
fn program() -> Result<PathBuf> {
    match var_os("APPIMAGE") {
        Some(path) => Ok(path.into()),
        None => Ok(current_exe()?),
    }
}

fn name() -> Result<String> {
    let exe = current_exe()?;
    let stem = exe
        .file_stem()
        .ok_or_else(|| anyhow!("the program {} has no name", exe.display()))?;
    Ok(stem.to_string_lossy().into_owned())
}

fn entry_path() -> Result<PathBuf> {
    let config = dirs::config_dir().ok_or_else(|| anyhow!("no config folder for the autostart entry"))?;
    Ok(config.join("autostart").join(format!("{}.desktop", name()?)))
}

pub(super) fn is_on() -> bool {
    entry_path().is_ok_and(|path| path.is_file())
}

pub(super) fn set(on: bool) -> Result<()> {
    let path = entry_path()?;
    if on {
        if let Some(folder) = path.parent() {
            create_dir_all(folder)?;
        }
        write(&path, desktop_entry(&name()?, &program()?.to_string_lossy()))?;
    } else if path.exists() {
        remove_file(&path)?;
    }
    Ok(())
}
