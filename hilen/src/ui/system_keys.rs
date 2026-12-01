//! The screen keyboard of an iPhone for a view that is no text field.
//!
//! A view like a terminal reads every key itself and has no text the system
//! could edit, so no system text field stands in for it. A native view that
//! only takes keys has the keyboard, and every key comes to the engine as
//! the event a key of a desktop is: a typed character fires
//! `UIEvents::keyboard_input`, Backspace, Return and Tab fire
//! `UIEvents::keyboard_key`. The native half is `HilenKeyInput` in
//! `hilen/native/ios/hilen_text.m`, `ScreenKeyboard::open_for` is the call
//! of an app.

use std::ffi::{CStr, c_char};

use crate::{
    ui::{
        Input, NamedKey, ScreenKeyboard, Theme,
        mobile::ios::{hilen_ios_keys_begin, hilen_ios_keys_end},
    },
    window::request_frame,
};

pub(super) fn begin() {
    ScreenKeyboard::watch();
    let dark = Theme::current() == Theme::Dark;
    // SAFETY: the 3 callbacks are plain functions that live for good.
    unsafe { hilen_ios_keys_begin(dark, typed, erased, ended) };
}

pub(super) fn end() {
    // SAFETY: takes no argument and does nothing when no view has the keys.
    unsafe { hilen_ios_keys_end() };
}

/// A key typed `text`, 1 character for a key, more for a word the keyboard
/// wrote in one go.
extern "C" fn typed(text: *const c_char) {
    if text.is_null() {
        return;
    }
    // SAFETY: the system passes a NUL terminated string that lives for
    // this call.
    let text = unsafe { CStr::from_ptr(text) }.to_string_lossy();
    for ch in text.chars() {
        match ch {
            // The Return key of a screen keyboard types a new line.
            '\n' | '\r' => Input::on_key(NamedKey::Enter),
            '\t' => Input::on_key(NamedKey::Tab),
            ch => Input::on_char(ch, None),
        }
    }
    // A key of the screen keyboard is no event of the engine window, so
    // nothing else wakes the loop to draw what the key changed.
    request_frame();
}

extern "C" fn erased() {
    Input::on_key(NamedKey::Backspace);
    request_frame();
}

/// The system took the keyboard away by itself.
extern "C" fn ended() {
    ScreenKeyboard::keys_ended();
    request_frame();
}
