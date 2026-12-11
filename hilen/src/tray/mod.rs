//! An icon in the menu bar of a Mac and in the tray of Windows and Linux,
//! and the panel a click on it opens, see `docs/tray.md`. A phone and a page
//! have no tray and answer with an error.

#[cfg(linux)]
mod gnome;
#[cfg(linux)]
mod linux;
#[cfg(macos)]
mod mac;
mod panel;
mod place;
#[cfg(feature = "inspect")]
pub(crate) mod play;
#[cfg(linux)]
mod sni;
#[cfg(windows)]
mod windows;

use std::{
    collections::HashMap,
    fmt,
    sync::atomic::{AtomicU64, Ordering},
};

use anyhow::Result;
#[cfg(not(desktop))]
use anyhow::bail;
use log::{debug, info};

#[cfg(linux)]
pub(crate) use self::gnome::{drop_child_mark, hand_off};
pub use self::panel::TrayPanel;
use crate::{
    deps::{
        hreads::{assert_main_thread, on_main_later},
        refs::main_lock::MainLock,
    },
    gm::flat::{Point, Rect},
};

/// A click on a tray icon, in points on the screens of `Display::all`.
#[derive(Clone, Debug, PartialEq)]
pub struct TrayClick {
    /// The icon on the screen. `None` on Linux, where the system tells only
    /// where the click was.
    pub icon:  Option<Rect>,
    /// Where the click was.
    pub point: Point,
}

type OnClick = Box<dyn FnMut(TrayClick)>;

/// The action of each icon, taken out while it runs, so the action may make
/// or drop an icon itself.
static ON_CLICK: MainLock<HashMap<u64, Option<OnClick>>> = MainLock::new();
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// An icon in the menu bar of a Mac or the tray of Windows and Linux. It goes
/// away when this is dropped.
pub struct TrayIcon {
    id:       u64,
    tooltip:  String,
    platform: Platform,
}

enum Platform {
    /// A headless run has no system tray, a test clicks the icon itself.
    Headless,
    #[cfg(macos)]
    Mac(mac::StatusItem),
    #[cfg(windows)]
    Windows(windows::NotifyIcon),
    #[cfg(linux)]
    Linux(linux::LinuxIcon),
}

impl Platform {
    /// Takes the icon away from the system.
    fn remove(&mut self) {
        match self {
            Self::Headless => {}
            #[cfg(macos)]
            Self::Mac(item) => item.remove(),
            #[cfg(windows)]
            Self::Windows(icon) => icon.remove(),
            #[cfg(linux)]
            Self::Linux(icon) => icon.remove(),
        }
    }
}

impl TrayIcon {
    /// Puts up `icon`, a png of a glyph drawn in black on nothing, with
    /// `tooltip` for the pointer over it. A Mac draws the glyph in the color
    /// of its menu bar, Windows in white on a dark taskbar and in black on a
    /// light one, Linux in white. `on_click` runs on the main thread for
    /// every click, with where the icon is.
    pub fn new(icon: &[u8], tooltip: &str, on_click: impl FnMut(TrayClick) + 'static) -> Result<Self> {
        assert_main_thread();
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let platform = Self::platform(id, icon, tooltip)?;
        ON_CLICK.get_mut().insert(id, Some(Box::new(on_click)));
        info!("Tray icon {id} is up: {tooltip}");
        Ok(Self {
            id,
            tooltip: tooltip.to_string(),
            platform,
        })
    }

    #[cfg(desktop)]
    fn platform(id: u64, icon: &[u8], tooltip: &str) -> Result<Platform> {
        if crate::window::Window::headless() {
            return Ok(Platform::Headless);
        }
        #[cfg(macos)]
        return Ok(Platform::Mac(mac::StatusItem::new(id, icon, tooltip)?));
        #[cfg(windows)]
        return Ok(Platform::Windows(windows::NotifyIcon::new(id, icon, tooltip)?));
        #[cfg(linux)]
        return Ok(Platform::Linux(linux::LinuxIcon::new(id, icon, tooltip)?));
    }

    #[cfg(not(desktop))]
    fn platform(id: u64, icon: &[u8], tooltip: &str) -> Result<Platform> {
        if crate::window::Window::headless() {
            return Ok(Platform::Headless);
        }
        bail!(
            "A phone and a page have no tray, icon {id} of {} bytes did not show: {tooltip}",
            icon.len()
        )
    }

    /// A click on the icon, the way the system reports one. For a test of a
    /// headless run, which has no system tray to click.
    #[cfg(feature = "ui-tests")]
    pub(crate) fn click(&self, click: TrayClick) {
        clicked(self.id, click);
    }
}

impl fmt::Debug for TrayIcon {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TrayIcon")
            .field("id", &self.id)
            .field("tooltip", &self.tooltip)
            .finish_non_exhaustive()
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        ON_CLICK.get_mut().remove(&self.id);
        self.platform.remove();
        info!("Tray icon {} is gone: {}", self.id, self.tooltip);
    }
}

/// The system reported a click on the icon `id`, maybe inside its own event
/// or on a thread of its own. The action runs on the main thread in the next
/// turn of the loop, where the engine expects app code.
fn clicked(id: u64, click: TrayClick) {
    on_main_later(move || run(id, click));
}

fn run(id: u64, click: TrayClick) {
    let Some(mut action) = ON_CLICK.get_mut().get_mut(&id).and_then(Option::take) else {
        debug!("Tray icon {id} is gone, its click is dropped");
        return;
    };
    debug!("Tray icon {id} clicked: {click:?}");
    action(click);
    if let Some(slot) = ON_CLICK.get_mut().get_mut(&id) {
        *slot = Some(action);
    }
}

/// The pixels of a glyph png in RGBA, every pixel in `color` with the alpha
/// of the png, for the systems that draw a tray icon as it is.
#[cfg(any(windows, linux))]
fn tinted_glyph(png: &[u8], color: [u8; 3]) -> Result<(u32, u32, Vec<u8>)> {
    let image = image::load_from_memory_with_format(png, image::ImageFormat::Png)?.into_rgba8();
    let (width, height) = image.dimensions();
    let mut pixels = image.into_raw();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel[..3].copy_from_slice(&color);
    }
    Ok((width, height, pixels))
}
