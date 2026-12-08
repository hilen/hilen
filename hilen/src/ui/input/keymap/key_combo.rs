#[cfg(feature = "gpu")]
use crate::ui::Modifiers;
use crate::ui::{KeymapKey, NamedKey};

/// The modifier a combo asks for, besides Shift.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComboModifier {
    /// No modifier. A plain binding never fires while Cmd or Ctrl is held.
    Nothing,
    /// Cmd or Ctrl, on every system.
    Command,
    /// Cmd only, Ctrl does not count. The modifier of `KeyCombo::app` on
    /// Apple systems.
    Cmd,
    /// Alt, Option on a Mac, with no Cmd or Ctrl held.
    Alt,
}

/// A key with the modifiers that must be held for it to fire.
/// A plain key never fires while the command modifier is held, so a
/// `'b'` binding and a `KeyCombo::cmd('b')` binding stay distinct.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyCombo {
    pub key:      KeymapKey,
    pub modifier: ComboModifier,
    pub shift:    bool,
}

impl KeyCombo {
    /// The command modifier: Cmd on a Mac, Ctrl everywhere else. Both
    /// count on every system.
    pub fn cmd(key: impl Into<KeymapKey>) -> Self {
        Self::with(key, ComboModifier::Command, false)
    }

    pub fn cmd_shift(key: impl Into<KeymapKey>) -> Self {
        Self::with(key, ComboModifier::Command, true)
    }

    /// Alt, Option on a Mac. A letter matches by its key and not by what
    /// Option types on it, Option with N types nothing on a Mac.
    pub fn alt(key: impl Into<KeymapKey>) -> Self {
        Self::with(key, ComboModifier::Alt, false)
    }

    pub fn alt_shift(key: impl Into<KeymapKey>) -> Self {
        Self::with(key, ComboModifier::Alt, true)
    }

    /// A key of the app itself, like a new tab or the next page: Cmd on
    /// Apple systems, Alt everywhere else. Ctrl stays with the text and
    /// with a shell there, Ctrl with an arrow moves by a word.
    pub fn app(key: impl Into<KeymapKey>) -> Self {
        #[cfg(apple)]
        return Self::with(key, ComboModifier::Cmd, false);
        #[cfg(not(apple))]
        return Self::with(key, ComboModifier::Alt, false);
    }

    fn with(key: impl Into<KeymapKey>, modifier: ComboModifier, shift: bool) -> Self {
        Self {
            key: key.into(),
            modifier,
            shift,
        }
    }

    #[cfg(feature = "gpu")]
    pub(crate) fn matches(&self, key: KeymapKey, held: Held) -> bool {
        let modifier_held = match self.modifier {
            ComboModifier::Nothing => !held.command(),
            ComboModifier::Command => held.command(),
            ComboModifier::Cmd => held.cmd(),
            ComboModifier::Alt => held.alt() && !held.command(),
        };
        if !modifier_held {
            return false;
        }
        // Shift changes what character arrives, so only a combo with a
        // modifier tells Cmd+B from Cmd+Shift+B. A plain binding takes the
        // shifted character as its key instead.
        if self.modifier == ComboModifier::Nothing {
            return self.key == key;
        }
        if self.shift != held.shift() {
            return false;
        }
        // With Shift held a letter can arrive upper case.
        match (self.key, key) {
            (KeymapKey::Char(bound), KeymapKey::Char(pressed)) if self.shift => {
                pressed.to_lowercase().eq(bound.to_lowercase())
            }
            (bound, pressed) => bound == pressed,
        }
    }
}

/// The modifiers held besides a pressed key.
#[cfg(feature = "gpu")]
#[derive(Debug, Clone, Copy)]
pub(crate) struct Held(Modifiers);

#[cfg(feature = "gpu")]
impl Held {
    /// A press of a modifier does not hold that modifier itself. Windows
    /// reports the new modifier state before the key event and a Mac after
    /// it, so without this a plain `NamedKey::Control` binding, the advance
    /// key of a human test run, fires on a Mac and never on Windows.
    pub(crate) fn of(key: KeymapKey, mut modifiers: Modifiers) -> Self {
        for (named, modifier) in [
            (NamedKey::Control, Modifiers::CONTROL),
            (NamedKey::Meta, Modifiers::META),
            (NamedKey::Alt, Modifiers::ALT),
        ] {
            if key == KeymapKey::Named(named) {
                modifiers.remove(modifier);
            }
        }
        Self(modifiers)
    }

    /// Cmd or Ctrl.
    pub(crate) fn command(self) -> bool {
        self.0.ctrl() || self.0.meta()
    }

    /// Cmd alone, the Super key off a Mac.
    pub(crate) fn cmd(self) -> bool {
        self.0.meta()
    }

    pub(crate) fn alt(self) -> bool {
        self.0.alt()
    }

    pub(crate) fn shift(self) -> bool {
        self.0.shift()
    }
}

impl From<KeymapKey> for KeyCombo {
    fn from(key: KeymapKey) -> Self {
        Self::with(key, ComboModifier::Nothing, false)
    }
}

impl From<char> for KeyCombo {
    fn from(key: char) -> Self {
        KeymapKey::from(key).into()
    }
}

impl From<NamedKey> for KeyCombo {
    fn from(key: NamedKey) -> Self {
        KeymapKey::from(key).into()
    }
}
