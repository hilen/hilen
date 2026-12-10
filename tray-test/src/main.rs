//! A tray app with 1 icon and a panel with 1 box, for the test of the tray
//! of GNOME in `tests/gnome.rs`.

#![allow(incomplete_features)]
#![feature(specialization)]
#![feature(arbitrary_self_types)]

use std::{env::var_os, fs::write, path::PathBuf, process::id};

use hilen::{
    App,
    gm::color::BLUE,
    refs::{Own, Weak},
    tray::{TrayIcon, TrayPanel},
    ui::{Container, Setup, View, ViewData, ViewFrame, view},
};
use log::{error, info};

hilen::register_app!(TrayTestApp);

const GLYPH: &[u8] = include_bytes!("../../assets/images/arrow.png");
/// The test stops the copy of the app that the extension started, which is
/// no child of the test, by the id in this file of the data folder.
const PID_FILE: &str = "tray-test.pid";

#[derive(Default)]
struct TrayTestApp;

impl App for TrayTestApp {
    fn after_launch(&self) {
        let Some(data) = var_os("HILEN_DATA_DIR") else {
            return;
        };
        let path = PathBuf::from(data).join(PID_FILE);
        match write(&path, id().to_string()) {
            Ok(()) => info!("Wrote the process id to {}", path.display()),
            Err(err) => error!("The process id did not go to {}: {err}", path.display()),
        }
    }

    fn make_root_view(&self) -> Own<dyn View> {
        Root::new()
    }

    fn tray_only(&self) -> bool {
        true
    }

    fn log_targets(&self) -> &'static [&'static str] {
        &["tray_test"]
    }
}

#[view]
struct PanelContent {
    #[init]
    target: Container,
}

impl Setup for PanelContent {
    fn setup(self: Weak<Self>) {
        self.target.set_color(BLUE);
        self.target.set_frame((20, 20, 100, 40));
    }
}

#[view]
struct Root {
    icon:  Option<TrayIcon>,
    panel: Option<TrayPanel>,
}

impl Setup for Root {
    fn setup(mut self: Weak<Self>) {
        self.panel = Some(TrayPanel::new((300, 200), || PanelContent::new()));
        match TrayIcon::new(GLYPH, "Tray test", move |click| {
            if let Some(panel) = self.panel.as_mut()
                && let Err(err) = panel.toggle(&click)
            {
                error!("The panel did not open: {err:#}");
            }
        }) {
            Ok(icon) => self.icon = Some(icon),
            Err(err) => error!("No tray icon: {err:#}"),
        }
    }
}

fn main() {
    TrayTestApp::start();
}
