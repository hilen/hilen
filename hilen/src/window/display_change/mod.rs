//! A change of the screens of the system: a screen plugged in or out, or a
//! new size, place or scale of one. Each desktop tells it its own way, from
//! the first subscriber on, and `Display::on_change` gives it to the app on
//! the main thread. A phone and a page never tell it.

#[cfg(linux)]
mod linux;
#[cfg(linux)]
use linux as system;
#[cfg(macos)]
mod mac;
#[cfg(macos)]
use mac as system;
#[cfg(win)]
mod windows;
#[cfg(desktop)]
use std::sync::Once;

#[cfg(desktop)]
use log::{debug, warn};
#[cfg(win)]
use windows as system;

#[cfg(desktop)]
use crate::deps::hreads::on_main_later;
use crate::{
    deps::{hreads::assert_main_thread, refs::Weak},
    ui::UIEvent,
    window::Display,
};

static ON_CHANGE: UIEvent = UIEvent::const_new();

impl Display {
    /// Calls `action` each time the screens change, while `subscriber`
    /// lives, on the main thread and in a turn of the loop of its own. 1
    /// plug can call it more than once. A phone and a page never call it.
    pub fn on_change<U: ?Sized>(subscriber: Weak<U>, action: impl FnMut() + Send + 'static) {
        assert_main_thread();
        ON_CHANGE.sub(subscriber, action);
        watch();
    }
}

/// Starts the watch of the system once, at the first subscriber.
#[cfg(desktop)]
fn watch() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| match system::start() {
        Ok(()) => debug!("The screens are watched for changes"),
        Err(err) => warn!("The screens are not watched, Display::on_change stays quiet: {err:#}"),
    });
}

#[cfg(not(desktop))]
fn watch() {}

/// Takes a change from a system, from any thread.
#[cfg(desktop)]
fn changed(source: &str) {
    debug!("The screens changed, {source}");
    on_main_later(|| ON_CHANGE.trigger(()));
}
