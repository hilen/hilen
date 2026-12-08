use anyhow::{Result, ensure};
use hilen::{
    dispatch::from_main,
    refs::Weak,
    ui::{KeyCombo, Label, Modifiers, NamedKey, Setup, UIEvents, UIManager, ViewData, ViewTest, view},
    ui_test::{checkpoint, inject_key, inject_modifiers, inject_named_key},
};

/// The Alt keys of the keymap. `KeyCombo::alt` fires only with Alt held and
/// wins over the plain binding of its key. A binding of `Keymap::take` keeps
/// its press, the view reads every key itself like a terminal and never
/// hears it. A binding of `Keymap::add` lets the press go on.
#[view]
struct KeymapAlt {
    plain:     u32,
    alt:       u32,
    alt_shift: u32,
    app:       u32,
    taken:     u32,
    passed:    u32,
    declined:  u32,
    heard:     String,

    #[init]
    plain_row:     Label,
    alt_row:       Label,
    alt_shift_row: Label,
    app_row:       Label,
    taken_row:     Label,
    passed_row:    Label,
    declined_row:  Label,
    heard_row:     Label,
}

impl Setup for KeymapAlt {
    fn setup(mut self: Weak<Self>) {
        self.set_color("#ECF0F1");
        let rows = [
            self.plain_row,
            self.alt_row,
            self.alt_shift_row,
            self.app_row,
            self.taken_row,
            self.passed_row,
            self.declined_row,
            self.heard_row,
        ];
        let mut top = 20.0;
        for row in rows {
            row.set_text_size(22);
            row.place().lr(20).t(top).h(44);
            top += 56.0;
        }
        self.show();

        let keymap = UIManager::keymap();
        keymap.add(self, 'n', move || {
            self.plain += 1;
            self.show();
        });
        keymap.add(self, KeyCombo::alt('n'), move || {
            self.alt += 1;
            self.show();
        });
        keymap.add(self, KeyCombo::alt_shift('n'), move || {
            self.alt_shift += 1;
            self.show();
        });
        keymap.add(self, KeyCombo::app('m'), move || {
            self.app += 1;
            self.show();
        });
        keymap.take(self, KeyCombo::alt('t'), move || {
            self.taken += 1;
            self.show();
            true
        });
        keymap.take(self, KeyCombo::alt(NamedKey::ArrowLeft), move || {
            self.taken += 1;
            self.show();
            true
        });
        // Like a paste key of a view that does not have the keys.
        keymap.take(self, KeyCombo::alt('d'), move || {
            self.declined += 1;
            self.show();
            false
        });
        keymap.add(self, KeyCombo::alt('p'), move || {
            self.passed += 1;
            self.show();
        });

        UIEvents::keyboard_input().val(self, move |ch| {
            self.heard.push(ch);
            self.show();
        });
        UIEvents::keyboard_key().val(self, move |key| {
            self.heard.push_str(&format!("[{key:?}]"));
            self.show();
        });
    }
}

impl KeymapAlt {
    fn show(self: Weak<Self>) {
        self.plain_row.set_text(format!("plain N: {}", self.plain));
        self.alt_row.set_text(format!("Alt N: {}", self.alt));
        self.alt_shift_row.set_text(format!("Alt Shift N: {}", self.alt_shift));
        self.app_row
            .set_text(format!("app M, Cmd on Apple, Alt elsewhere: {}", self.app));
        self.taken_row.set_text(format!("taken Alt T and Alt Left: {}", self.taken));
        self.passed_row.set_text(format!("passed on Alt P: {}", self.passed));
        self.declined_row.set_text(format!("declined Alt D: {}", self.declined));
        self.heard_row.set_text(format!("the view heard: {}", self.heard));
    }
}

impl ViewTest for KeymapAlt {
    fn perform_test(mut view: Weak<Self>) -> Result<()> {
        let counts = move || {
            from_main(move || {
                (
                    view.plain,
                    view.alt,
                    view.alt_shift,
                    view.app,
                    view.taken,
                    view.passed,
                )
            })
        };
        let heard = move || from_main(move || view.heard.clone());
        let forget = move || from_main(move || view.heard.clear());

        inject_key('n');
        ensure!(counts() == (1, 0, 0, 0, 0, 0), "N fired {:?}", counts());
        checkpoint("N alone fires the plain binding")?;

        inject_modifiers(Modifiers::ALT);
        inject_key('n');
        ensure!(counts() == (1, 1, 0, 0, 0, 0), "Alt N fired {:?}", counts());
        checkpoint("Alt N fires the Alt binding, not the plain one")?;

        // With Shift the letter arrives upper case.
        inject_modifiers(Modifiers::ALT | Modifiers::SHIFT);
        inject_key('N');
        ensure!(counts() == (1, 1, 1, 0, 0, 0), "Alt Shift N fired {:?}", counts());

        // Ctrl with Alt is no Alt combo, and no plain key either.
        inject_modifiers(Modifiers::ALT | Modifiers::CONTROL);
        inject_key('n');
        ensure!(counts() == (1, 1, 1, 0, 0, 0), "Ctrl Alt N fired {:?}", counts());
        checkpoint("Alt Shift N fired once, Ctrl Alt N fired nothing")?;

        let (app, other) = if cfg!(apple) {
            (Modifiers::META, Modifiers::ALT)
        } else {
            (Modifiers::ALT, Modifiers::META)
        };
        inject_modifiers(other);
        inject_key('m');
        inject_modifiers(Modifiers::CONTROL);
        inject_key('m');
        inject_modifiers(app);
        inject_key('m');
        ensure!(counts() == (1, 1, 1, 1, 0, 0), "the app key fired {:?}", counts());
        checkpoint("M fired the app binding only with its own modifier")?;

        forget();
        inject_modifiers(Modifiers::ALT);
        inject_key('t');
        inject_named_key(NamedKey::ArrowLeft);
        ensure!(
            counts() == (1, 1, 1, 1, 2, 0),
            "the taking bindings fired {:?}",
            counts()
        );
        ensure!(heard().is_empty(), "the view heard a taken press: {}", heard());
        checkpoint("Alt T and Alt Left fired, the view heard nothing")?;

        inject_modifiers(Modifiers::empty());
        inject_key('t');
        inject_named_key(NamedKey::ArrowLeft);
        ensure!(counts() == (1, 1, 1, 1, 2, 0), "T and Left fired {:?}", counts());
        ensure!(heard() == "t[ArrowLeft]", "the view heard {}", heard());
        checkpoint("T and Left without Alt reach the view")?;

        forget();
        inject_modifiers(Modifiers::ALT);
        inject_key('p');
        inject_modifiers(Modifiers::empty());
        ensure!(counts() == (1, 1, 1, 1, 2, 1), "Alt P fired {:?}", counts());
        ensure!(heard() == "p", "the view heard {}", heard());
        checkpoint("Alt P fired and went on to the view")?;

        forget();
        inject_modifiers(Modifiers::ALT);
        inject_key('d');
        inject_modifiers(Modifiers::empty());
        ensure!(
            from_main(move || view.declined) == 1,
            "Alt D did not run its binding"
        );
        ensure!(heard() == "d", "the view heard {}", heard());
        checkpoint("Alt D ran, declined, and went on to the view")?;

        Ok(())
    }
}
