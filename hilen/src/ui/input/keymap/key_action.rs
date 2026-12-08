#[cfg(feature = "gpu")]
use super::key_combo::Held;
#[cfg(feature = "gpu")]
use crate::ui::{KeymapKey, touch_stack::TouchStack};
use crate::{deps::refs::Weak, ui::KeyCombo};

/// The action of a binding. It answers whether it kept the press, an `add`
/// binding always lets it go on.
#[cfg(feature = "gpu")]
type Action = Box<dyn FnMut() -> bool + Send>;

pub struct KeyAction {
    pub combo:        KeyCombo,
    /// The binding may keep the press, see `Keymap::take`.
    #[cfg(feature = "gpu")]
    pub(crate) takes: bool,
    #[cfg(feature = "gpu")]
    action:           Action,
    #[cfg(feature = "gpu")]
    subscriber:       Weak,
}

impl KeyAction {
    pub fn new<T: ?Sized>(
        subscriber: Weak<T>,
        combo: impl Into<KeyCombo>,
        mut action: impl FnMut() + Send + 'static,
    ) -> Self {
        Self::build(subscriber, combo.into(), false, move || {
            action();
            false
        })
    }

    /// A binding of `Keymap::take`, its action answers whether it kept the
    /// press.
    pub(crate) fn taking<T: ?Sized>(
        subscriber: Weak<T>,
        combo: impl Into<KeyCombo>,
        action: impl FnMut() -> bool + Send + 'static,
    ) -> Self {
        Self::build(subscriber, combo.into(), true, action)
    }

    fn build<T: ?Sized>(
        subscriber: Weak<T>,
        combo: KeyCombo,
        takes: bool,
        action: impl FnMut() -> bool + Send + 'static,
    ) -> Self {
        #[cfg(feature = "gpu")]
        {
            Self {
                subscriber: subscriber.erase(),
                combo,
                takes,
                action: Box::new(action),
            }
        }
        // A build with no window gets no keys, nothing would run the action.
        #[cfg(not(feature = "gpu"))]
        {
            drop((subscriber, action, takes));
            Self { combo }
        }
    }
}

/// What a binding did with a press.
#[cfg(feature = "gpu")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Ran {
    /// The binding did not match or does not reach its subscriber.
    No,
    /// The action ran and the press goes on.
    Passed,
    /// The action ran and kept the press.
    Kept,
}

impl KeyAction {
    #[cfg(feature = "gpu")]
    pub(crate) fn is_alive(&self) -> bool {
        !self.subscriber.is_null()
    }

    /// Runs the action when the key is its key and reaches its subscriber.
    #[cfg(feature = "gpu")]
    pub(crate) fn check(&mut self, key: KeymapKey, held: Held) -> Ran {
        if !self.is_alive()
            || !self.combo.matches(key, held)
            || !TouchStack::key_reaches(self.subscriber.raw())
        {
            return Ran::No;
        }
        if (self.action)() { Ran::Kept } else { Ran::Passed }
    }
}
