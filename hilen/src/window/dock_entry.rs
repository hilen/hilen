//! The Dock of a Linux desktop, like the one of GNOME, shows a window with
//! the icon of the desktop entry whose name is the app id of the window.
//! Wayland gives a Dock no window icon, winit ignores it there, so a window
//! with no entry gets a gear. The engine names every window after the exe and
//! writes the entry with the icon of `Window::set_icon` into the applications
//! folder of the user. GNOME matches a window to its entry only when the
//! window opens, so the first start of an app on a machine shows the gear.

use std::{
    env::{current_exe, var, var_os},
    fs::{create_dir_all, read, read_dir, read_to_string, remove_file, write},
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, anyhow};
use log::{debug, info, warn};
use winit::{platform::wayland::WindowAttributesExtWayland, window::WindowAttributes};

use crate::{
    app::hilen_project_name,
    filesystem::Paths,
    window::{Window, dock_shape::dock_png},
};

/// An entry with this line is one the engine wrote. An entry without it is
/// the user's own and stays as it is.
const MARK: &str = "X-Hilen-Icon=true";

/// The app id of every window, the name of the exe. The release packages
/// name their desktop entry the same.
fn app_id() -> Result<String> {
    let exe = current_exe().context("current exe")?;
    let stem = exe
        .file_stem()
        .ok_or_else(|| anyhow!("the exe {} has no name", exe.display()))?;
    Ok(stem.to_string_lossy().into_owned())
}

/// Sets the Wayland app id and the X11 `WM_CLASS`, winit keeps both in 1
/// field.
pub(crate) fn attributes(attributes: WindowAttributes) -> WindowAttributes {
    match app_id() {
        Ok(id) => attributes.with_name(id.clone(), id),
        Err(err) => {
            warn!("The window gets no app id, the Dock shows no icon for it: {err:?}");
            attributes
        }
    }
}

/// Writes the icon and the desktop entry when they differ from the files on
/// disk. A test and a headless run write nothing.
pub(super) fn update(icon: &[u8]) {
    if Window::headless() || Paths::test_storage() {
        return;
    }
    if let Err(err) = write_entry(icon) {
        warn!("The Dock icon entry is not written: {err:?}");
    }
}

fn write_entry(icon: &[u8]) -> Result<()> {
    let id = app_id()?;
    let data_dirs = var("XDG_DATA_DIRS").unwrap_or_default();
    if let Some(installed) = installed_entry(&id, &data_dirs) {
        debug!("The installed {} gives the Dock its icon", installed.display());
        return Ok(());
    }
    let applications = dirs::data_dir().context("no data folder")?.join("applications");
    let entry_path = applications.join(format!("{id}.desktop"));
    if entry_path.is_file() && !is_own(&read_to_string(&entry_path)?) {
        debug!(
            "{} is the user's own entry, it stays as it is",
            entry_path.display()
        );
        return Ok(());
    }

    let png = dock_png(icon)?;
    let icons = Paths::config().join(hilen_project_name()).join("dock");
    let icon_path = icons.join(icon_name(&id, &png));
    let new_icon = write_changed(&icon_path, &png)?;
    let first = !entry_path.exists();
    let new_entry = write_changed(&entry_path, entry(&id, &program()?, &icon_path).as_bytes())?;
    if first {
        info!(
            "Wrote {} for the Dock icon, it shows from the next start",
            entry_path.display()
        );
    } else if new_icon || new_entry {
        info!("Updated {} and {}", entry_path.display(), icon_path.display());
    } else {
        debug!("{} is up to date", entry_path.display());
    }
    remove_old_icons(&icons, &id, &icon_path)?;
    Ok(())
}

/// GNOME keeps an icon file in its cache by its path for as long as it runs
/// and never reads the file again. So a new icon gets a new name.
fn icon_name(id: &str, png: &[u8]) -> String {
    let mut hasher = DefaultHasher::new();
    png.hash(&mut hasher);
    format!("{id}-{:016x}.png", hasher.finish())
}

fn is_icon_of(name: &str, id: &str) -> bool {
    name.strip_prefix(id)
        .and_then(|rest| rest.strip_prefix('-'))
        .and_then(|rest| rest.strip_suffix(".png"))
        .is_some_and(|hash| hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn remove_old_icons(icons: &Path, id: &str, current: &Path) -> Result<()> {
    for file in read_dir(icons).with_context(|| format!("read {}", icons.display()))? {
        let path = file?.path();
        let name = path.file_name().map_or_default(|name| name.to_string_lossy().into_owned());
        if path != current && is_icon_of(&name, id) {
            remove_file(&path).with_context(|| format!("remove {}", path.display()))?;
            debug!("Removed the old Dock icon {}", path.display());
        }
    }
    Ok(())
}

/// The entry a package installed for the app, in a folder of
/// `XDG_DATA_DIRS`. The entry of the user would hide it.
fn installed_entry(id: &str, data_dirs: &str) -> Option<PathBuf> {
    let data_dirs = if data_dirs.is_empty() {
        "/usr/local/share:/usr/share"
    } else {
        data_dirs
    };
    data_dirs
        .split(':')
        .filter(|dir| !dir.is_empty())
        .map(|dir| Path::new(dir).join("applications").join(format!("{id}.desktop")))
        .find(|path| path.is_file())
}

fn is_own(entry: &str) -> bool {
    entry.lines().any(|line| line.trim_end() == MARK)
}

/// `NoDisplay` keeps the entry out of the app menu, the Dock still uses it.
fn entry(id: &str, program: &str, icon: &Path) -> String {
    let icon = icon.to_string_lossy().replace('\\', "\\\\");
    format!(
        "[Desktop Entry]\nType=Application\nName={id}\nExec={}\nIcon={icon}\nStartupWMClass={id}\nNoDisplay=true\n{MARK}\n",
        exec_value(program)
    )
}

/// The spec unescapes a value first and splits the quoted arguments after,
/// so a backslash in the path is written 4 times and the quote, backtick and
/// dollar get 2 before them.
fn exec_value(program: &str) -> String {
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
    exec
}

// An AppImage runs from a mount that is gone after it ends, its own file is
// what has to start again.
fn program() -> Result<String> {
    let path = match var_os("APPIMAGE") {
        Some(path) => PathBuf::from(path),
        None => current_exe().context("current exe")?,
    };
    Ok(path.to_string_lossy().into_owned())
}

/// Writes `bytes` to `path` unless the file holds them already. True when
/// it wrote.
fn write_changed(path: &Path, bytes: &[u8]) -> Result<bool> {
    if read(path).is_ok_and(|old| old == bytes) {
        return Ok(false);
    }
    if let Some(folder) = path.parent() {
        create_dir_all(folder).with_context(|| format!("create {}", folder.display()))?;
    }
    write(path, bytes).with_context(|| format!("write {}", path.display()))?;
    Ok(true)
}

#[cfg(test)]
#[path = "dock_entry_test.rs"]
mod test;
