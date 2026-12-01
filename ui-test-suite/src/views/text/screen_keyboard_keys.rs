use anyhow::{Result, ensure};
use hilen::{
    dispatch::{from_main, wait_for_next_frame},
    refs::Weak,
    ui::{
        Anchor, Button, Label, NamedKey, ScreenKeyboard, Setup, TextAlignment, TextField, UIEvents, View,
        ViewData, ViewFrame, ViewTest, ViewTouch, WeakView, view,
    },
    ui_test::{
        checkpoint,
        system_input::{press_delete, press_return, screen_keyboard, tap, type_text, wait_until},
    },
};

use super::keyboard_marker::KeyboardMarker;

const KEYBOARD_TOP: f32 = 814.0;
const MARGIN: f32 = 20.0;
const OTHER_TOP: f32 = 160.0;
const PAD_TOP: f32 = 224.0;

/// The frames the pad is watched for after a tap on the key that keeps the
/// selection, 1 s of the clock of a test run.
const WATCHED_FRAMES: usize = 60;

/// A view that is no text field and reads the keys itself, the way a
/// terminal does, gets the screen keyboard with `ScreenKeyboard::open_for`.
/// The pad opens it on a tap. Every typed character, the delete key and
/// Return reach it as the key events of a desktop, in small letters, since
/// no first letter is made a capital. A key above the keyboard that keeps
/// the selection leaves the keyboard up, the hide key sends it away with
/// `close`, and a button that takes the selection takes the keyboard too.
///
/// The test starts in a plain field at the bottom, which the screen moves
/// up for. The pad makes room for the keyboard itself, so the screen has
/// to come back down when the pad takes the keyboard from that field.
///
/// A terminal page on an iPhone showed its shell and took no key: the
/// screen keyboard came up only for a text field.
#[view]
struct ScreenKeyboardKeys {
    typed:      String,
    erases:     usize,
    returns:    usize,
    key_taps:   usize,
    other_taps: usize,

    // The keys are laid out first, the pad reads their frame.
    #[init]
    key:        Button,
    hide:       Button,
    other:      Button,
    field:      TextField,
    pad:        Label,
    title:      Label,
    typed_line: Label,
    counts:     Label,
    status:     Label,
    marker:     KeyboardMarker,
}

impl Setup for ScreenKeyboardKeys {
    fn setup(mut self: Weak<Self>) {
        let line = |label: Weak<Label>, y: f32| {
            label.set_text_size(18);
            label.set_alignment(TextAlignment::Left);
            label.place().t(y).lr(MARGIN).h(26);
        };

        line(self.title, 47.0);
        self.title.set_text("a view that reads the keys itself gets the keyboard");
        line(self.typed_line, 73.0);
        line(self.counts, 99.0);
        line(self.status, 125.0);

        self.key.set_text("key, keeps").set_text_size(18);
        self.key.set_color((170, 215, 170));
        self.key.set_keeps_selection(true);
        self.key.place().l(MARGIN).w(180).h(44).b_keyboard(MARGIN);
        self.key.on_tap(move || {
            self.key_taps += 1;
            self.show_status();
        });

        self.hide.set_text("hide, keeps").set_text_size(18);
        self.hide.set_color((170, 215, 170));
        self.hide.set_keeps_selection(true);
        self.hide.place().l(210).w(180).h(44).b_keyboard(MARGIN);
        self.hide.on_tap(move || {
            ScreenKeyboard::close();
            self.show_status();
        });

        // Not on the keyboard. The keyboard of a phone leaves while the
        // finger is still down, and a view that rides on it moves away
        // from under the finger, so the touch ends outside and is no tap.
        self.other.set_text("button, takes").set_text_size(18);
        self.other.set_color((235, 180, 170));
        self.other.place().t(OTHER_TOP).l(MARGIN).w(180).h(44);
        self.other.on_tap(move || {
            self.other_taps += 1;
            self.show_status();
        });

        // Under the keyboard and not on it, so the screen moves up for it.
        self.field.set_text_size(18);
        self.field.set_placeholder("plain field");
        self.field.place().b(MARGIN).r(MARGIN).w(170).h(44);

        self.pad.set_text("pad, reads the keys itself").set_text_size(18);
        self.pad.set_color((230, 236, 240));
        self.pad.enable_touch();
        self.pad.place().t(PAD_TOP).lr(MARGIN).anchor(Anchor::Bot, self.key, MARGIN);
        self.pad.touch().up_inside.sub(self, move || {
            ScreenKeyboard::open_for(&*self.pad);
            self.show_status();
        });

        // Like a terminal, the pad takes a key only while it is the
        // selected view.
        UIEvents::keyboard_input().val(self, move |ch| {
            if self.pad.is_selected() {
                self.typed.push(ch);
                self.show_status();
            }
        });
        UIEvents::keyboard_key().val(self, move |key| {
            if !self.pad.is_selected() {
                return;
            }
            match key {
                NamedKey::Backspace => {
                    self.typed.pop();
                    self.erases += 1;
                }
                NamedKey::Enter => self.returns += 1,
                _ => (),
            }
            self.show_status();
        });
        self.show_status();
    }
}

impl ScreenKeyboardKeys {
    fn has_keyboard(self: Weak<Self>) -> bool {
        ScreenKeyboard::is_open_for(&*self.pad)
    }

    fn show_status(self: Weak<Self>) {
        self.typed_line.set_text(format!("typed: {:?}", self.typed));
        self.counts.set_text(format!(
            "erased {}, return {}, key taps {}, button taps {}",
            self.erases, self.returns, self.key_taps, self.other_taps
        ));
        self.status.set_text(match (self.has_keyboard(), self.pad.is_selected()) {
            (true, _) => "the pad has the keyboard",
            (false, true) => "the pad is selected, no keyboard",
            (false, false) => "the pad is not selected",
        });
    }

    /// The pad after a tap on the key that keeps the selection: still the
    /// selected view, with its keyboard.
    fn kept(self: Weak<Self>) -> Result<()> {
        for _ in 0..WATCHED_FRAMES {
            wait_for_next_frame();
        }
        from_main(move || {
            self.show_status();
            ensure!(
                self.pad.is_selected() && self.has_keyboard() && ScreenKeyboard::top().is_some(),
                "the tap on the key took the keys from the pad: selected {}, has the keyboard {}, keyboard top \
                 {:?}",
                self.pad.is_selected(),
                self.has_keyboard(),
                ScreenKeyboard::top()
            );
            Ok(())
        })
    }
}

/// A tap in the middle of `target`, where it stands now.
fn tap_on(target: WeakView) -> Result<()> {
    let point = from_main(move || target.absolute_frame().center());
    tap(point.x, point.y)
}

/// The status lines say what is true now, then the state is held.
fn hold(view: Weak<ScreenKeyboardKeys>, label: &str) -> Result<()> {
    from_main(move || view.show_status());
    checkpoint(label)
}

impl ViewTest for ScreenKeyboardKeys {
    fn canvas() -> (u32, u32) {
        (600, 1000)
    }

    fn perform_test(view: Weak<Self>) -> Result<()> {
        hold(view, "no keyboard, the pad is not selected")?;

        tap_on(view.field.weak_view())?;
        wait_until("the plain field is edited", move || view.field.is_editing())?;
        screen_keyboard(true, KEYBOARD_TOP)?;
        wait_until("the screen moved up for the plain field", || {
            ScreenKeyboard::shift() > 0.0
        })?;
        hold(view, "the plain field is edited, the screen moved up for it")?;

        tap_on(view.pad.weak_view())?;
        wait_until("the pad has the keyboard", move || view.has_keyboard())?;
        screen_keyboard(true, KEYBOARD_TOP)?;
        wait_until(
            "the screen is back down under the keyboard of the pad",
            move || !view.field.is_editing() && ScreenKeyboard::shift() == 0.0,
        )?;
        hold(
            view,
            "the keyboard is up for the pad, the screen is back down, the 2 keys ride on it",
        )?;

        type_text("ab")?;
        wait_until("the pad got ab", move || view.typed == "ab")?;
        hold(view, "typed ab, in small letters")?;

        press_delete()?;
        wait_until("the pad got the delete key", move || {
            view.erases == 1 && view.typed == "a"
        })?;
        press_return()?;
        wait_until("the pad got Return", move || view.returns == 1)?;
        hold(view, "typed a, erased 1, return 1")?;

        tap_on(view.key.weak_view())?;
        wait_until("the key that keeps got its tap", move || view.key_taps == 1)?;
        view.kept()?;
        // The keys still go to the pad.
        type_text("c")?;
        wait_until("the pad got c after the key", move || view.typed == "ac")?;
        hold(view, "key taps 1, the pad still has the keyboard, typed ac")?;

        tap_on(view.hide.weak_view())?;
        wait_until("the hide key closed the keyboard", move || !view.has_keyboard())?;
        screen_keyboard(false, KEYBOARD_TOP)?;
        from_main(move || {
            ensure!(
                view.pad.is_selected(),
                "the hide key took the selection from the pad"
            );
            Ok(())
        })?;
        hold(
            view,
            "hide tapped: the keyboard is gone, the pad is still selected",
        )?;

        tap_on(view.pad.weak_view())?;
        wait_until("the pad has the keyboard again", move || view.has_keyboard())?;
        screen_keyboard(true, KEYBOARD_TOP)?;
        hold(view, "a tap on the pad brought the keyboard back")?;

        tap_on(view.other.weak_view())?;
        wait_until("the button that takes got its tap", move || view.other_taps == 1)?;
        wait_until("the pad lost the keyboard with the selection", move || {
            !view.has_keyboard() && !view.pad.is_selected()
        })?;
        screen_keyboard(false, KEYBOARD_TOP)?;
        from_main(move || {
            ensure!(
                view.typed == "ac" && view.erases == 1 && view.returns == 1 && view.key_taps == 1,
                "typed {:?}, erased {}, return {}, key taps {}",
                view.typed,
                view.erases,
                view.returns,
                view.key_taps
            );
            Ok(())
        })?;
        hold(
            view,
            "the button took the selection: the keyboard is gone, the pad is not selected",
        )
    }
}
