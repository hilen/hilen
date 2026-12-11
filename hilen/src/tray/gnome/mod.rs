//! The tray of GNOME through the hilen GNOME Shell extension in `ts/`, see
//! the GNOME section of `docs/tray.md`. The `AppIndicator` extension of GNOME
//! opens a panel only on a double click and leaves it where GNOME puts a
//! window, so the hilen extension shows the icon itself, reports every
//! click, moves the panel next to the icon and keeps the windows of a tray
//! app out of the window list.

mod install;

use std::{
    env::{args_os, current_dir, current_exe, var, var_os, vars_os},
    io::Cursor,
    process::{Command, exit},
    time::Duration,
};

use anyhow::{Context, Result, anyhow};
use futures_util::StreamExt;
use install::Extension;
use log::{debug, info, warn};
use tokio::{sync::oneshot, time::sleep};
use zbus::{Connection, proxy, proxy::CacheProperties};

use super::{TrayClick, clicked, linux::Glyph, place::to_points, sni::Sni};
use crate::{
    deps::hreads::{on_main, unasync},
    gm::{
        LossyConvert,
        flat::{Point, Rect},
    },
    window::Display,
};

const BUS_NAME: &str = "io.github.hilen.Tray";
/// The `VERSION` of `ts/extension/extension.ts`. An extension of another
/// version, still running after an update until the next login, is not used.
const VERSION: u32 = 1;
/// `child` in a process the extension started, `off` turns the extension
/// off for this process.
const HOST_ENV: &str = "HILEN_TRAY_HOST";
const CHILD: &str = "child";

#[proxy(
    interface = "io.github.hilen.Tray",
    default_service = "io.github.hilen.Tray",
    default_path = "/io/github/hilen/Tray",
    gen_blocking = false
)]
trait Host {
    #[zbus(property)]
    fn version(&self) -> zbus::Result<u32>;

    fn add_icon(&self, id: &str, png: &[u8], name: &str) -> zbus::Result<()>;

    fn remove_icon(&self, id: &str) -> zbus::Result<()>;

    fn launch(&self, argv: &[&str], cwd: &str, env: &[&str]) -> zbus::Result<()>;

    #[zbus(signal)]
    fn clicked(&self, id: &str, x: i32, y: i32, width: i32, height: i32) -> zbus::Result<()>;
}

/// The session runs GNOME and the user did not turn the extension off for
/// this process.
pub(super) fn wanted() -> bool {
    if var(HOST_ENV).is_ok_and(|value| value == "off") {
        return false;
    }
    var("XDG_CURRENT_DESKTOP").is_ok_and(|desktops| desktops.split(':').any(|desktop| desktop == "GNOME"))
}

/// A tray app on GNOME under Wayland asks the extension to start it again
/// as a client of its own and ends, since only the windows of such a client
/// can leave the window list. Returns when this process goes on.
pub(crate) fn hand_off() {
    if var(HOST_ENV).is_ok_and(|value| value == CHILD) {
        info!("The hilen tray extension started this process");
        return;
    }
    if !wanted() || var_os("WAYLAND_DISPLAY").is_none() {
        return;
    }
    match unasync(launch_through_host()) {
        Ok(true) => {
            info!("The hilen tray extension starts this app again as its own, this process ends");
            log::logger().flush();
            exit(0);
        }
        Ok(false) => debug!("No hilen tray extension runs, the app starts on its own"),
        Err(err) => warn!("The hilen tray extension did not start this app, it runs on its own: {err:#}"),
    }
}

/// A copy of the app that this process starts, like the new binary of a
/// self update, is no client of the extension. Without the mark it hands
/// off again. A mark of `off` stays.
pub(crate) fn drop_child_mark(command: &mut Command) {
    drop_mark(command, var(HOST_ENV).ok().as_deref());
}

fn drop_mark(command: &mut Command, host: Option<&str>) {
    if host == Some(CHILD) {
        command.env_remove(HOST_ENV);
    }
}

async fn launch_through_host() -> Result<bool> {
    let connection = Connection::session().await?;
    let extension = install::ensure(&connection).await?;
    let host = HostProxy::builder(&connection)
        .cache_properties(CacheProperties::No)
        .build()
        .await?;
    if !host_ready(&connection, &host, extension).await? {
        return Ok(false);
    }

    let exe = current_exe().context("current exe")?;
    let mut argv = vec![exe.to_str().context("the exe path is not UTF-8")?.to_string()];
    for arg in args_os().skip(1) {
        argv.push(
            arg.into_string()
                .map_err(|arg| anyhow!("the argument {} is not UTF-8", arg.display()))?,
        );
    }
    let cwd = current_dir().context("current dir")?;
    let cwd = cwd.to_str().context("the current dir is not UTF-8")?;
    let mut env = Vec::new();
    for (key, value) in vars_os() {
        match (key.into_string(), value.into_string()) {
            (Ok(key), Ok(value)) if key != HOST_ENV => env.push(format!("{key}={value}")),
            (Ok(_), Ok(_)) => {}
            (key, _) => warn!("The env var {key:?} is not UTF-8, the started app goes without it"),
        }
    }
    env.push(format!("{HOST_ENV}={CHILD}"));

    let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
    let env: Vec<&str> = env.iter().map(String::as_str).collect();
    host.launch(&argv, cwd, &env).await?;
    Ok(true)
}

/// The extension runs in the version of this engine. One just turned on
/// takes a moment to come up.
async fn host_ready(connection: &Connection, host: &HostProxy<'_>, extension: Extension) -> Result<bool> {
    let dbus = zbus::fdo::DBusProxy::new(connection).await?;
    let tries = match extension {
        Extension::Absent => return Ok(false),
        Extension::On => 1,
        Extension::TurnedOn => 20,
    };
    for _ in 0..tries {
        if dbus.name_has_owner(BUS_NAME.try_into()?).await? {
            return right_version(host).await;
        }
        sleep(Duration::from_millis(100)).await;
    }
    debug!("The hilen tray extension is not on D-Bus");
    Ok(false)
}

async fn right_version(host: &HostProxy<'_>) -> Result<bool> {
    let version = host.version().await?;
    if version != VERSION {
        info!(
            "The hilen tray extension runs in version {version} and this engine needs {VERSION}, it takes the new one at the next login"
        );
    }
    Ok(version == VERSION)
}

/// Shows the icon `id` through the extension while it runs and through ksni
/// while it does not, until `stopped`. An error leaves the icon to the caller.
pub(super) async fn serve(
    id: u64,
    glyph: &Glyph,
    tooltip: &str,
    stopped: &mut oneshot::Receiver<()>,
) -> Result<()> {
    let connection = Connection::session().await?;
    let extension = install::ensure(&connection).await?;
    let host = HostProxy::builder(&connection)
        .cache_properties(CacheProperties::No)
        .build()
        .await?;
    let mut owners = host.inner().receive_owner_changed().await?;
    let mut clicks = host.receive_clicked().await?;
    let key = id.to_string();
    let png = png_of(glyph)?;

    let mut fallback = None;
    let mut on_host = host_ready(&connection, &host, extension).await?;
    if on_host {
        host.add_icon(&key, &png, tooltip).await?;
        info!("Tray icon {id} is in the hilen tray extension");
    } else {
        fallback = Some(Sni::new(id, glyph, tooltip)?);
    }

    loop {
        tokio::select! {
            _ = &mut *stopped => {
                if on_host && let Err(err) = host.remove_icon(&key).await {
                    warn!("The hilen tray extension did not take tray icon {id} away: {err}");
                }
                return Ok(());
            }
            Some(owner) = owners.next() => {
                on_host = owner.is_some() && right_version(&host).await?;
                if on_host {
                    host.add_icon(&key, &png, tooltip).await?;
                    fallback = None;
                    info!("Tray icon {id} moved to the hilen tray extension");
                } else if fallback.is_none() {
                    fallback = Some(Sni::new(id, glyph, tooltip)?);
                    info!("The hilen tray extension is gone, tray icon {id} is an AppIndicator icon");
                }
            }
            Some(click) = clicks.next() => {
                let args = click.args()?;
                if args.id == key {
                    let (x, y, width, height) = (args.x, args.y, args.width, args.height);
                    on_main(move || clicked(id, click_of(x, y, width, height)));
                }
            }
        }
    }
}

/// The icon in pixels of the shell, the same pixels a click of the
/// `AppIndicator` extension reports. On the main thread, for `Display::all`.
fn click_of(x: i32, y: i32, width: i32, height: i32) -> TrayClick {
    let displays = Display::all();
    let origin = to_points(Point::new(x.lossy_convert(), y.lossy_convert()), &displays);
    let far = to_points(
        Point::new((x + width).lossy_convert(), (y + height).lossy_convert()),
        &displays,
    );
    let icon = Rect::new(origin.x, origin.y, far.x - origin.x, far.y - origin.y);
    TrayClick {
        point: icon.center(),
        icon:  Some(icon),
    }
}

fn png_of(glyph: &Glyph) -> Result<Vec<u8>> {
    let image = image::RgbaImage::from_raw(glyph.width, glyph.height, glyph.pixels.clone())
        .context("the glyph has a wrong size")?;
    let mut png = Vec::new();
    image.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)?;
    Ok(png)
}

#[cfg(test)]
mod test {
    use std::{ffi::OsStr, process::Command};

    use super::{CHILD, HOST_ENV, drop_mark};

    fn dropped(command: &Command) -> bool {
        command
            .get_envs()
            .any(|(key, value)| key == OsStr::new(HOST_ENV) && value.is_none())
    }

    #[test]
    fn a_relaunched_child_hands_off_again() {
        let mut command = Command::new("app");
        drop_mark(&mut command, Some(CHILD));
        assert!(dropped(&command));
    }

    #[test]
    fn a_relaunch_keeps_the_extension_off() {
        let mut command = Command::new("app");
        drop_mark(&mut command, Some("off"));
        assert_eq!(command.get_envs().count(), 0);
    }

    #[test]
    fn a_relaunch_of_an_app_on_its_own_keeps_its_env() {
        let mut command = Command::new("app");
        drop_mark(&mut command, None);
        assert_eq!(command.get_envs().count(), 0);
    }
}
