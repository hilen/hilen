use std::cell::RefCell;
#[cfg(feature = "gpu")]
use std::mem::take;

#[cfg(feature = "gpu")]
use super::{key_action::Ran, key_combo::Held};
#[cfg(feature = "gpu")]
use crate::ui::{ComboModifier, Input, KeymapKey};
use crate::{
    deps::refs::Weak,
    ui::{KeyAction, KeyCombo},
};

#[derive(Default)]
pub struct Keymap {
    keys: RefCell<Vec<KeyAction>>,
}

/// Which bindings a check of a press asks.
#[cfg(feature = "gpu")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pass {
    /// The bindings of `take`, before the focus ring and a text field.
    Taking,
    /// The bindings of `add`, after them.
    Passing,
    /// The Alt bindings of both kinds, for a key that types nothing with
    /// Option held on a Mac, like N.
    Dead,
}

impl Keymap {
    /// The action runs, then the press goes on to the focused text field
    /// and to every `UIEvents::keyboard_input` and `keyboard_key`
    /// subscriber.
    pub fn add<T: ?Sized>(
        &self,
        subscriber: Weak<T>,
        combo: impl Into<KeyCombo>,
        action: impl FnMut() + Send + 'static,
    ) {
        self.keys.borrow_mut().push(KeyAction::new(subscriber, combo, action));
    }

    /// The action may keep the press, it answers whether it did. A kept
    /// press goes to nobody else: the binding runs before the focus ring
    /// and an edited text field see the key, no text is typed, no
    /// `keyboard_input` or `keyboard_key` subscriber like a terminal hears
    /// it and no `add` binding fires. An answer of `false` lets the press
    /// go on as if the binding were not there, like a paste key of a view
    /// that does not have the keys.
    pub fn take<T: ?Sized>(
        &self,
        subscriber: Weak<T>,
        combo: impl Into<KeyCombo>,
        action: impl FnMut() -> bool + Send + 'static,
    ) {
        self.keys.borrow_mut().push(KeyAction::taking(subscriber, combo, action));
    }

    /// Says whether a binding kept the press in `Pass::Taking`, and
    /// whether one ran in the other passes.
    #[cfg(feature = "gpu")]
    pub(crate) fn check(&self, key: impl Into<KeymapKey>, pass: Pass) -> bool {
        self.check_keys(&[key.into()], pass)
    }

    /// A typed character, and the Latin one of the same key when the
    /// layout typed another, see `latin_candidate`. The Latin one is
    /// checked only when no binding took the typed one.
    #[cfg(feature = "gpu")]
    pub(crate) fn check_char(&self, typed: char, latin: Option<char>, pass: Pass) -> bool {
        match latin {
            Some(latin) => self.check_keys(&[typed.into(), latin.into()], pass),
            None => self.check_keys(&[typed.into()], pass),
        }
    }

    #[cfg(feature = "gpu")]
    fn check_keys(&self, keys: &[KeymapKey], pass: Pass) -> bool {
        let modifiers = Input::modifiers();
        // An action may bind keys itself, a screen it swaps in binds its
        // own in `setup`, so the list is not borrowed while actions run.
        // A binding added by an action joins after the run, it never
        // sees the press that added it.
        let mut actions = take(&mut *self.keys.borrow_mut());
        actions.retain(KeyAction::is_alive);
        let mut answer = false;
        for &key in keys {
            let held = Held::of(key, modifiers);
            // Alt does not stop a plain binding, Option types characters on
            // a Mac. So an Alt binding goes first, and when it runs the
            // plain binding of the same key does not.
            let alt = run(&mut actions, key, held, pass, true);
            let ran = if alt == Ran::No {
                run(&mut actions, key, held, pass, false)
            } else {
                alt
            };
            answer = match pass {
                Pass::Taking => ran == Ran::Kept,
                Pass::Passing | Pass::Dead => ran != Ran::No,
            };
            if answer {
                break;
            }
        }
        actions.append(&mut self.keys.borrow_mut());
        *self.keys.borrow_mut() = actions;
        answer
    }
}

/// Runs the bindings of `pass` with Alt, or the ones without it, that match
/// the key, and says the most any of them did.
#[cfg(feature = "gpu")]
fn run(actions: &mut [KeyAction], key: KeymapKey, held: Held, pass: Pass, alt: bool) -> Ran {
    let mut ran = Ran::No;
    for action in actions {
        let with_alt = action.combo.modifier == ComboModifier::Alt;
        let in_pass = match pass {
            Pass::Taking => action.takes,
            Pass::Passing => !action.takes,
            Pass::Dead => with_alt,
        };
        if in_pass && with_alt == alt {
            ran = ran.max(action.check(key, held));
        }
    }
    ran
}

#[cfg(all(test, feature = "gpu"))]
mod test {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use serial_test::serial;

    use super::{Held, Keymap, Pass};
    use crate::{
        deps::{hreads::set_current_thread_as_main, refs::Own},
        ui::{Input, KeyCombo, KeymapKey, Modifiers, NamedKey},
    };

    fn command_held(key: KeymapKey, modifiers: Modifiers) -> bool {
        Held::of(key, modifiers).command()
    }

    /// A binding that counts its runs.
    fn counter() -> (Arc<AtomicUsize>, impl FnMut() + Send + 'static) {
        let count = Arc::new(AtomicUsize::new(0));
        let runs = count.clone();
        (count, move || {
            runs.fetch_add(1, Ordering::SeqCst);
        })
    }

    /// A binding of `take` that counts its runs and answers `keep`.
    fn keeper(keep: bool) -> (Arc<AtomicUsize>, impl FnMut() -> bool + Send + 'static) {
        let (count, mut action) = counter();
        (count, move || {
            action();
            keep
        })
    }

    fn runs(count: &Arc<AtomicUsize>) -> usize {
        count.load(Ordering::SeqCst)
    }

    #[test]
    fn a_modifier_press_does_not_hold_itself() {
        // What Windows hands over for a bare Ctrl press.
        assert!(!command_held(NamedKey::Control.into(), Modifiers::CONTROL));
        assert!(!command_held(NamedKey::Meta.into(), Modifiers::META));
        // What a Mac hands over for the same press.
        assert!(!command_held(NamedKey::Control.into(), Modifiers::empty()));
        assert!(!Held::of(NamedKey::Alt.into(), Modifiers::ALT).alt());
        assert!(Held::of(KeymapKey::Char('n'), Modifiers::ALT).alt());
    }

    #[test]
    fn a_held_modifier_counts_for_every_other_key() {
        assert!(command_held(KeymapKey::Char('b'), Modifiers::CONTROL));
        assert!(command_held(KeymapKey::Char('b'), Modifiers::META));
        assert!(command_held(NamedKey::Enter.into(), Modifiers::CONTROL));
        assert!(!command_held(KeymapKey::Char('b'), Modifiers::SHIFT));
    }

    #[test]
    fn the_other_modifier_still_counts() {
        // Cmd held while Ctrl is pressed is a real combo.
        assert!(command_held(
            NamedKey::Control.into(),
            Modifiers::CONTROL | Modifiers::META
        ));
    }

    // A screen swapped in by a key action binds its own keys in `setup`,
    // on the same keymap, while the press is still being dispatched. That
    // used to panic with the key list borrowed twice.
    #[test]
    #[serial]
    fn an_action_can_bind_a_key_while_its_press_is_checked() {
        // A `Weak` is read on the main thread only, the test thread is it.
        set_current_thread_as_main();
        thread_local! {
            static KEYMAP: Keymap = Keymap::default();
        }
        // Any owned value stands in for a screen, an empty type has no
        // address for a `Weak` to point at.
        let screen = Own::new(1_u8);
        let next_screen = Own::new(2_u8);
        let fired = Arc::new(AtomicUsize::new(0));

        let next = next_screen.weak();
        let count = fired.clone();
        KEYMAP.with(|keymap| {
            keymap.add(screen.weak(), NamedKey::Escape, move || {
                let count = count.clone();
                KEYMAP.with(|keymap| {
                    keymap.add(next, NamedKey::Escape, move || {
                        count.fetch_add(1, Ordering::SeqCst);
                    });
                });
            });
        });

        KEYMAP.with(|keymap| keymap.check(NamedKey::Escape, Pass::Passing));
        assert_eq!(
            fired.load(Ordering::SeqCst),
            0,
            "a binding never sees the press that added it"
        );

        KEYMAP.with(|keymap| keymap.check(NamedKey::Escape, Pass::Passing));
        assert_eq!(
            fired.load(Ordering::SeqCst),
            1,
            "the added binding fires on the next press"
        );
    }

    #[test]
    #[serial]
    fn the_latin_key_fires_only_when_the_typed_one_did_not() {
        set_current_thread_as_main();
        let keymap = Keymap::default();
        let screen = Own::new(1_u8);
        let latin = Arc::new(AtomicUsize::new(0));
        let cyrillic = Arc::new(AtomicUsize::new(0));

        let count = latin.clone();
        keymap.add(screen.weak(), 'b', move || {
            count.fetch_add(1, Ordering::SeqCst);
        });
        keymap.check_char('и', Some('b'), Pass::Passing);
        assert_eq!(
            latin.load(Ordering::SeqCst),
            1,
            "a Cyrillic press fires the Latin binding"
        );

        let count = cyrillic.clone();
        keymap.add(screen.weak(), 'и', move || {
            count.fetch_add(1, Ordering::SeqCst);
        });
        keymap.check_char('и', Some('b'), Pass::Passing);
        assert_eq!(
            cyrillic.load(Ordering::SeqCst),
            1,
            "a binding on the typed letter fires"
        );
        assert_eq!(
            latin.load(Ordering::SeqCst),
            1,
            "and the Latin one does not fire with it"
        );
    }

    #[test]
    fn alt_with_cmd_or_ctrl_is_no_alt_combo() {
        let alt = KeyCombo::alt('n');
        assert!(alt.matches('n'.into(), Held::of('n'.into(), Modifiers::ALT)));
        assert!(!alt.matches(
            'n'.into(),
            Held::of('n'.into(), Modifiers::ALT | Modifiers::CONTROL)
        ));
        assert!(!alt.matches('n'.into(), Held::of('n'.into(), Modifiers::empty())));
        assert!(!alt.matches(
            'n'.into(),
            Held::of('n'.into(), Modifiers::ALT | Modifiers::SHIFT)
        ));
    }

    #[test]
    fn a_shifted_letter_can_arrive_upper_case() {
        let held = Held::of('N'.into(), Modifiers::ALT | Modifiers::SHIFT);
        assert!(KeyCombo::alt_shift('n').matches('N'.into(), held));
        assert!(KeyCombo::alt_shift('n').matches('n'.into(), held));
        let held = Held::of('B'.into(), Modifiers::META | Modifiers::SHIFT);
        assert!(KeyCombo::cmd_shift('b').matches('B'.into(), held));
        assert!(!KeyCombo::cmd('b').matches('B'.into(), held));
    }

    #[test]
    fn the_app_key_is_cmd_on_apple_systems_and_alt_elsewhere() {
        let app = KeyCombo::app('w');
        let with = |modifiers| app.matches('w'.into(), Held::of('w'.into(), modifiers));
        assert!(
            !with(Modifiers::CONTROL),
            "Ctrl stays with the text and the shell"
        );
        if cfg!(apple) {
            assert!(with(Modifiers::META));
            assert!(!with(Modifiers::ALT));
        } else {
            assert!(with(Modifiers::ALT));
            assert!(!with(Modifiers::META));
        }
    }

    #[test]
    #[serial]
    fn an_alt_binding_wins_over_the_plain_one_of_its_key() {
        set_current_thread_as_main();
        let keymap = Keymap::default();
        let screen = Own::new(1_u8);
        let (plain, action) = counter();
        keymap.add(screen.weak(), 'n', action);
        let (alt, action) = counter();
        keymap.add(screen.weak(), KeyCombo::alt('n'), action);

        Input::set_modifiers(Modifiers::ALT);
        assert!(keymap.check_char('n', None, Pass::Passing));
        assert_eq!((runs(&plain), runs(&alt)), (0, 1));

        Input::set_modifiers(Modifiers::empty());
        assert!(keymap.check_char('n', None, Pass::Passing));
        assert_eq!((runs(&plain), runs(&alt)), (1, 1));
    }

    #[test]
    #[serial]
    fn a_taking_binding_answers_only_its_own_pass() {
        set_current_thread_as_main();
        let keymap = Keymap::default();
        let screen = Own::new(1_u8);
        let (taken, action) = keeper(true);
        keymap.take(screen.weak(), KeyCombo::alt(NamedKey::ArrowLeft), action);
        let (passed, action) = counter();
        keymap.add(screen.weak(), KeyCombo::alt(NamedKey::ArrowRight), action);

        Input::set_modifiers(Modifiers::ALT);
        assert!(!keymap.check(NamedKey::ArrowLeft, Pass::Passing));
        assert!(keymap.check(NamedKey::ArrowLeft, Pass::Taking));
        assert!(!keymap.check(NamedKey::ArrowRight, Pass::Taking));
        assert!(keymap.check(NamedKey::ArrowRight, Pass::Passing));
        Input::set_modifiers(Modifiers::empty());
        assert_eq!((runs(&taken), runs(&passed)), (1, 1));
    }

    #[test]
    #[serial]
    fn a_dead_key_reaches_only_alt_bindings() {
        set_current_thread_as_main();
        let keymap = Keymap::default();
        let screen = Own::new(1_u8);
        let (plain, action) = counter();
        keymap.add(screen.weak(), 'n', action);
        let (taken, action) = keeper(true);
        keymap.take(screen.weak(), KeyCombo::alt('n'), action);
        let (passed, action) = counter();
        keymap.add(screen.weak(), KeyCombo::alt('e'), action);

        Input::set_modifiers(Modifiers::ALT);
        assert!(keymap.check('n', Pass::Dead));
        assert!(keymap.check('e', Pass::Dead));
        Input::set_modifiers(Modifiers::empty());
        assert!(!keymap.check('n', Pass::Dead));
        assert_eq!((runs(&plain), runs(&taken), runs(&passed)), (0, 1, 1));
    }

    #[test]
    #[serial]
    fn a_declined_press_goes_on() {
        set_current_thread_as_main();
        let keymap = Keymap::default();
        let screen = Own::new(1_u8);
        let (declined, action) = keeper(false);
        keymap.take(screen.weak(), KeyCombo::alt('d'), action);
        let (passed, action) = counter();
        keymap.add(screen.weak(), KeyCombo::alt('d'), action);

        Input::set_modifiers(Modifiers::ALT);
        assert!(!keymap.check_char('d', None, Pass::Taking));
        assert!(keymap.check_char('d', None, Pass::Passing));
        Input::set_modifiers(Modifiers::empty());
        assert_eq!((runs(&declined), runs(&passed)), (1, 1));
    }
}
