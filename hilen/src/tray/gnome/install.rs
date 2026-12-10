//! Puts the hilen GNOME Shell extension into the extension folder of the
//! user and turns it on. GNOME Shell looks for new extensions only when it
//! starts, so a first install works from the next login on.

use std::{
    collections::HashMap,
    fs::{create_dir_all, read, write},
};

use anyhow::{Context, Result, ensure};
use log::{debug, info};
use tokio::process::Command;
use zbus::{Connection, proxy, zvariant::OwnedValue};

use crate::window::Window;

const UUID: &str = "hilen-tray@hilen.github.io";
/// Built from `ts/` by `make gnome-tray`, see `docs/tray.md`.
const FILES: [(&str, &str); 2] = [
    ("metadata.json", include_str!("ts/extension/metadata.json")),
    ("extension.js", include_str!("ts/extension/extension.js")),
];

#[proxy(
    interface = "org.gnome.Shell.Extensions",
    default_service = "org.gnome.Shell",
    default_path = "/org/gnome/Shell",
    gen_blocking = false
)]
trait ShellExtensions {
    fn get_extension_info(&self, uuid: &str) -> zbus::Result<HashMap<String, OwnedValue>>;

    fn enable_extension(&self, uuid: &str) -> zbus::Result<bool>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Extension {
    /// Not loaded until the next login, or turned off by the user.
    Absent,
    On,
    /// Just turned on, it comes up in a moment.
    TurnedOn,
}

pub(super) async fn ensure(connection: &Connection) -> Result<Extension> {
    if Window::headless() {
        return Ok(Extension::Absent);
    }
    write_files()?;

    let shell = ShellExtensionsProxy::new(connection).await?;
    let info = shell.get_extension_info(UUID).await?;
    if info.is_empty() {
        info!("GNOME Shell loads the hilen tray extension from the next login on");
        return Ok(Extension::Absent);
    }
    let enabled = info
        .get("enabled")
        .and_then(|value| bool::try_from(value).ok())
        .unwrap_or(false);
    if enabled {
        return Ok(Extension::On);
    }
    if turned_off_by_user().await? {
        info!("The hilen tray extension is turned off in GNOME, the tray uses an AppIndicator icon");
        return Ok(Extension::Absent);
    }
    if shell.enable_extension(UUID).await? {
        info!("Turned the hilen tray extension on");
        Ok(Extension::TurnedOn)
    } else {
        Ok(Extension::Absent)
    }
}

fn write_files() -> Result<()> {
    let dir = dirs::data_dir()
        .context("no data folder")?
        .join("gnome-shell/extensions")
        .join(UUID);
    create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
    for (name, text) in FILES {
        let path = dir.join(name);
        if read(&path).is_ok_and(|old| old == text.as_bytes()) {
            continue;
        }
        write(&path, text).with_context(|| format!("write {}", path.display()))?;
        info!("Wrote {}", path.display());
    }
    debug!("The hilen tray extension is in {}", dir.display());
    Ok(())
}

/// The Extensions app keeps an extension the user turned off in this list,
/// and the engine never turns such an extension on again.
async fn turned_off_by_user() -> Result<bool> {
    let output = Command::new("gsettings")
        .args(["get", "org.gnome.shell", "disabled-extensions"])
        .output()
        .await
        .context("gsettings")?;
    ensure!(
        output.status.success(),
        "gsettings failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8_lossy(&output.stdout).contains(&format!("'{UUID}'")))
}
