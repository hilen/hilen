//! The start of the app when the user logs in. A Mac does it through
//! `SMAppService`, which lists the app under Open at Login in System Settings.
//! That needs macOS 13 or newer. Windows does it through the Run key of the
//! registry, Linux through a file in `~/.config/autostart`. Every other
//! system answers that it cannot.
//!
//! ```ignore
//! use hilen::start_at_login::StartAtLogin;
//!
//! switch.set_on(StartAtLogin::is_on());
//! switch.on_change(|on| {
//!     if let Err(err) = StartAtLogin::set(on) {
//!         log::error!("{err}");
//!     }
//! });
//! ```

#[cfg(any(target_os = "linux", test))]
mod desktop_entry;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as system;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
use mac as system;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as system;
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
mod none;
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
use none as system;
#[cfg(any(target_os = "windows", test))]
mod run_command;

#[cfg(test)]
mod start_at_login_test;

use anyhow::Result;
use log::info;

pub struct StartAtLogin;

impl StartAtLogin {
    /// Whether the system starts the app at the next login. Ask again each
    /// time it is shown, the user can change it in the settings of the system.
    pub fn is_on() -> bool {
        system::is_on()
    }

    /// Turns the start at login on or off. The error says why the system
    /// refused.
    pub fn set(on: bool) -> Result<()> {
        system::set(on)?;
        info!("Start at login is {}", if on { "on" } else { "off" });
        Ok(())
    }
}
