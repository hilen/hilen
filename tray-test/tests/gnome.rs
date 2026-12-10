//! The tray of GNOME end to end, see the GNOME section of `docs/tray.md`: a
//! headless GNOME Shell with the hilen tray extension and its test probe,
//! the tray app of this crate, and clicks of a virtual pointer. It needs
//! GNOME Shell 45 or 46 on the machine, so a normal run skips it,
//! `make gnome-tray-test` runs it.

use std::{
    env::temp_dir,
    fs::{File, copy, create_dir_all, read_to_string, remove_dir_all, write},
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio, id},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use tokio::time::sleep;
use zbus::{Connection, connection::Builder, fdo::DBusProxy, proxy};

const WAYLAND_DISPLAY: &str = "hilen-tray-test";
const PANEL_TITLE: &str = "Tray panel";
/// The `GAP` and `MARGIN` of `place.rs`, the virtual screen has a scale of 1.
const GAP: f64 = 4.0;
const MARGIN: f64 = 8.0;
const SCREEN_WIDTH: f64 = 1920.0;
const WAIT: Duration = Duration::from_secs(10);

#[proxy(
    interface = "io.github.hilen.TrayProbe",
    default_service = "io.github.hilen.TrayProbe",
    default_path = "/io/github/hilen/TrayProbe",
    gen_blocking = false
)]
trait Probe {
    fn state(&self) -> zbus::Result<String>;

    fn click(&self, x: f64, y: f64) -> zbus::Result<()>;
}

#[derive(Debug, Deserialize)]
struct State {
    windows: Vec<ShellWindow>,
    icons:   Vec<Icon>,
}

impl State {
    fn panel(&self) -> Option<&ShellWindow> {
        self.windows.iter().find(|window| window.title == PANEL_TITLE)
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ShellWindow {
    title:        String,
    skip_taskbar: bool,
    above:        bool,
    focused:      bool,
    x:            f64,
    y:            f64,
    width:        f64,
    height:       f64,
}

#[derive(Debug, Deserialize)]
struct Icon {
    x:      f64,
    y:      f64,
    width:  f64,
    height: f64,
}

/// A D-Bus session that starts only the settings service, and the shell on
/// it. Every other service of the desktop, like a portal, stays out, so
/// nothing of it can crash and show an alert in the session of the user.
struct Session {
    dir:    PathBuf,
    bus:    Child,
    shell:  Option<Child>,
    passed: bool,
}

impl Session {
    fn start() -> Result<(Self, String)> {
        let dir = temp_dir().join(format!("hilen-tray-test-{}", id()));
        for folder in [
            "services",
            "config",
            "state",
            "app",
            "data/gnome-shell/extensions",
        ] {
            create_dir_all(dir.join(folder))?;
        }
        copy(
            "/usr/share/dbus-1/services/ca.desrt.dconf.service",
            dir.join("services/ca.desrt.dconf.service"),
        )
        .context("no dconf service, is this a GNOME machine")?;
        write(
            dir.join("bus.conf"),
            format!(
                r#"<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:tmpdir={dir}</listen>
  <servicedir>{dir}/services</servicedir>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
"#,
                dir = dir.display()
            ),
        )?;
        // A dash in the name of the store breaks the D-Bus path of its writer.
        write(dir.join("dconf-profile"), "user-db:hilentraytest\n")?;
        let extensions = Path::new(env!("CARGO_MANIFEST_DIR")).join("../hilen/src/tray/gnome/ts");
        for (uuid, folder) in [
            ("hilen-tray@hilen.github.io", "extension"),
            ("hilen-tray-probe@hilen.github.io", "probe"),
        ] {
            let target = dir.join("data/gnome-shell/extensions").join(uuid);
            create_dir_all(&target)?;
            for file in ["metadata.json", "extension.js"] {
                copy(extensions.join(folder).join(file), target.join(file))?;
            }
        }

        let mut bus = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", dir.join("bus.conf").display()))
            .args(["--nofork", "--print-address=1"])
            .envs(Self::env_of(&dir))
            .stdout(Stdio::piped())
            .spawn()
            .context("dbus-daemon")?;
        let mut address = String::new();
        BufReader::new(bus.stdout.take().context("no stdout of dbus-daemon")?).read_line(&mut address)?;
        let address = address.trim().to_string();
        let session = Self {
            dir,
            bus,
            shell: None,
            passed: false,
        };
        Ok((session, address))
    }

    /// The folders of the session, so the settings, the data and the logs
    /// of the user stay untouched.
    fn env_of(dir: &Path) -> Vec<(&'static str, PathBuf)> {
        vec![
            ("XDG_DATA_HOME", dir.join("data")),
            ("XDG_CONFIG_HOME", dir.join("config")),
            ("XDG_STATE_HOME", dir.join("state")),
            ("DCONF_PROFILE", dir.join("dconf-profile")),
        ]
    }

    fn command(&self, program: &str, address: &str) -> Command {
        let mut command = Command::new(program);
        command
            .envs(Self::env_of(&self.dir))
            .env("DBUS_SESSION_BUS_ADDRESS", address)
            .env("XDG_CURRENT_DESKTOP", "GNOME")
            .env_remove("HILEN_TRAY_HOST");
        command
    }

    fn start_shell(&mut self, address: &str) -> Result<()> {
        let status = self
            .command("gsettings", address)
            .args([
                "set",
                "org.gnome.shell",
                "enabled-extensions",
                "['hilen-tray@hilen.github.io', 'hilen-tray-probe@hilen.github.io']",
            ])
            .status()?;
        ensure!(status.success(), "gsettings failed with {status}");
        let log = File::create(self.dir.join("shell.log"))?;
        self.shell = Some(
            self.command("gnome-shell", address)
                // Plain GNOME, not the mode of the session of the user, like
                // the one of Ubuntu with its desktop icons.
                .args(["--headless", "--wayland", "--no-x11", "--mode=user"])
                .args(["--virtual-monitor", "1920x1080"])
                .args(["--wayland-display", WAYLAND_DISPLAY])
                .stdout(log.try_clone()?)
                .stderr(log)
                .spawn()
                .context("gnome-shell")?,
        );
        Ok(())
    }

    /// The first copy of the app hands off to the extension and ends.
    fn run_app(&self, address: &str) -> Result<()> {
        let mut app = self
            .command(env!("CARGO_BIN_EXE_tray-test"), address)
            .env("WAYLAND_DISPLAY", WAYLAND_DISPLAY)
            .env("HILEN_DATA_DIR", self.dir.join("app"))
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .spawn()?;
        let deadline = Instant::now() + WAIT;
        loop {
            if let Some(status) = app.try_wait()? {
                ensure!(status.success(), "the app ended with {status}");
                return Ok(());
            }
            if Instant::now() > deadline {
                app.kill()?;
                bail!(
                    "the app did not hand off to the extension, its log is in {}",
                    self.dir.display()
                );
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn stop_app(&self) -> Result<()> {
        let pid = read_to_string(self.dir.join("app/tray-test.pid"))?;
        let status = Command::new("kill").arg(pid.trim()).status()?;
        ensure!(status.success(), "kill {pid} failed with {status}");
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Err(err) = self.stop_app() {
            eprintln!("The app was not stopped: {err:#}");
        }
        if let Some(shell) = self.shell.as_mut()
            && let Err(err) = shell.kill()
        {
            eprintln!("gnome-shell was not stopped: {err}");
        }
        if let Err(err) = self.bus.kill() {
            eprintln!("dbus-daemon was not stopped: {err}");
        }
        if self.passed {
            if let Err(err) = remove_dir_all(&self.dir) {
                eprintln!("{} stays: {err}", self.dir.display());
            }
        } else {
            eprintln!("The shell log and the app log are in {}", self.dir.display());
        }
    }
}

async fn wait_for_name(connection: &Connection, name: &'static str) -> Result<()> {
    let dbus = DBusProxy::new(connection).await?;
    let deadline = Instant::now() + Duration::from_secs(60);
    while !dbus.name_has_owner(name.try_into()?).await? {
        ensure!(
            Instant::now() < deadline,
            "{name} did not come up on the test bus"
        );
        sleep(Duration::from_millis(100)).await;
    }
    Ok(())
}

async fn wait_state(probe: &ProbeProxy<'_>, what: &str, check: impl Fn(&State) -> bool) -> Result<State> {
    let deadline = Instant::now() + WAIT;
    loop {
        let state: State = serde_json::from_str(&probe.state().await?)?;
        if check(&state) {
            return Ok(state);
        }
        if Instant::now() > deadline {
            bail!("{what} did not happen, the shell shows {state:?}");
        }
        sleep(Duration::from_millis(100)).await;
    }
}

async fn click_icon(probe: &ProbeProxy<'_>, icon: &Icon) -> Result<()> {
    probe.click(icon.x + icon.width / 2.0, icon.y + icon.height / 2.0).await?;
    Ok(())
}

/// A single click on the icon opens the panel under it, a click on the
/// desktop and a second click on the icon close it, and no window of the
/// app is in the window list.
#[tokio::test]
#[ignore = "starts a headless GNOME Shell, run by make gnome-tray-test"]
async fn a_click_on_the_icon_opens_the_panel_under_it() -> Result<()> {
    let (mut session, address) = Session::start()?;
    session.start_shell(&address)?;
    let connection = Builder::address(address.as_str())?.build().await?;
    wait_for_name(&connection, "io.github.hilen.Tray").await?;
    wait_for_name(&connection, "io.github.hilen.TrayProbe").await?;
    let probe = ProbeProxy::new(&connection).await?;

    session.run_app(&address)?;
    let state = wait_state(&probe, "the icon", |state| state.icons.len() == 1).await?;
    let icon = &state.icons[0];
    for window in &state.windows {
        ensure!(window.skip_taskbar, "{} is in the window list", window.title);
        ensure!(
            window.width == 0.0 && window.height == 0.0,
            "{} got a picture, {window:?}",
            window.title
        );
    }

    click_icon(&probe, icon).await?;
    // The shell lists a window before it shows it, a user sees the panel
    // once it has the focus.
    let state = wait_state(&probe, "the panel", |state| {
        state.panel().is_some_and(|panel| panel.focused)
    })
    .await?;
    let panel = state.panel().context("no panel")?;
    ensure!(panel.skip_taskbar, "the panel is in the window list");
    ensure!(panel.above, "the panel is not above the other windows");
    ensure!(panel.focused, "the panel has no focus");
    ensure!(
        (panel.y - (icon.y + icon.height + GAP)).abs() < 0.5,
        "the panel is not under the icon, {panel:?} {icon:?}"
    );
    ensure!(
        panel.x >= MARGIN && panel.x + panel.width <= SCREEN_WIDTH - MARGIN,
        "the panel is not whole on the screen, {panel:?}"
    );
    ensure!(
        panel.x <= icon.x + icon.width && icon.x <= panel.x + panel.width,
        "the panel is not at the icon, {panel:?} {icon:?}"
    );

    probe.click(400.0, 600.0).await?;
    wait_state(&probe, "the close on a click on the desktop", |state| {
        state.panel().is_none()
    })
    .await?;

    click_icon(&probe, icon).await?;
    wait_state(&probe, "the second opening", |state| {
        state.panel().is_some_and(|panel| panel.focused)
    })
    .await?;
    click_icon(&probe, icon).await?;
    wait_state(&probe, "the close on a click on the icon", |state| {
        state.panel().is_none()
    })
    .await?;

    session.passed = true;
    Ok(())
}
