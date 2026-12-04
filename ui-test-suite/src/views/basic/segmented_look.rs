use anyhow::{Result, ensure};
use hilen::{
    dispatch::{from_main, wait_for_next_frame},
    refs::Weak,
    text::Font,
    ui::{
        Color, DynamicColor, Label, SegmentedControl, SegmentedStyle, Setup, TextAlignment, Theme, ThemeMode,
        ViewData, ViewFrame, ViewTest, view,
    },
    ui_test::{check_colors, checkpoint, inject_touches},
};

/// The look of a segmented control after Radix Themes: a see through track,
/// a pill with a ring and a bolder text on the picked segment, and a thin
/// line between 2 segments that are not picked. The second control has a
/// style of its own from `set_style`: taller, round, no ring, thick short
/// lines, a larger bold text and warm colors.
#[view]
struct SegmentedLook {
    #[init]
    status:        Label,
    default_title: Label,
    default:       SegmentedControl,
    custom_title:  Label,
    custom:        SegmentedControl,
}

impl Setup for SegmentedLook {
    fn setup(self: Weak<Self>) {
        self.set_color(pair("#FFFFFF", "#111113"));
        self.status
            .set_text("Inbox and Week picked by code")
            .set_text_size(18)
            .set_alignment(TextAlignment::Left);
        self.status.set_text_color(pair("#202020", "#EDEEF0"));
        self.status.place().t(10).lr(10).h(30);

        title(self.default_title, "default look");
        self.default_title.place().t(60).lr(20).h(24);
        self.default.set_texts(["Inbox", "Drafts", "Sent", "Spam"]);
        self.default.place().t(90).l(20).w(360);

        title(
            self.custom_title,
            "own style: taller, round, no ring, thick lines, bold 16",
        );
        self.custom_title.place().t(150).lr(20).h(24);
        self.custom.set_style(custom_style());
        self.custom.set_texts(["Day", "Week", "Month", "Year"]);
        self.custom.set_picked(1);
        self.custom.place().t(180).l(20).w(360);
    }
}

impl ViewTest for SegmentedLook {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        settle();
        check_colors(PICKED_BY_CODE)?;
        checkpoint(
            "Inbox in a pill with a ring, lines before Sent and Spam, Week in a round orange pill, a thick line before Year",
        )?;

        let control = from_main(move || *view.default.frame());
        let (x, y) = (
            (control.origin.x + 225.0).round(),
            (control.origin.y + 16.0).round(),
        );
        inject_touches(format!("{x} {y} b\n{x} {y} e"));
        settle();
        from_main(move || {
            ensure!(
                view.default.picked_text() == "Sent",
                "{}",
                view.default.picked_text()
            );
            view.status.set_text("Sent picked by a tap");
            Ok(())
        })?;
        settle();
        check_colors(TAPPED)?;
        checkpoint("Sent in the pill, the line before Drafts is back, the lines at Sent are gone")?;

        from_main(|| Theme::set_mode(ThemeMode::Dark));
        settle();
        check_colors(DARK)?;
        checkpoint("the same in the dark theme")?;
        from_main(|| Theme::set_mode(ThemeMode::System));

        Ok(())
    }
}

fn title(label: Weak<Label>, text: &str) {
    label.set_text(text).set_text_size(14).set_alignment(TextAlignment::Left);
    label.set_text_color(pair("#646464", "#B0B4BA"));
}

fn custom_style() -> SegmentedStyle {
    SegmentedStyle {
        track:         pair("#F3E9DD", "#2A221B").into(),
        picked:        pair("#E8590C", "#E8590C").into(),
        picked_text:   pair("#FFFFFF", "#FFFFFF").into(),
        text:          pair("#6B5B4D", "#C9B8A6").into(),
        line:          pair("#CDB59A", "#5A4A3B").into(),
        hover:         pair("#EADBC9", "#3A2F25").into(),
        height:        40.0,
        corner_radius: 20.0,
        ring_width:    0.0,
        line_width:    2.0,
        line_inset:    10.0,
        text_size:     16.0,
        picked_font:   Some(Font::bold()),
        font:          None,
    }
}

fn pair(light: &str, dark: &str) -> DynamicColor {
    DynamicColor::new(Color::hex(light), Color::hex(dark))
}

fn settle() {
    for _ in 0..3 {
        wait_for_next_frame();
    }
}

const PICKED_BY_CODE: &str = r"
             592    4 - #ffffff
              28   20 - #202020
             264   20 - #282828
             176   24 - #ffffff
              32   28 - #3f3f3f
              92   28 - #323232
             216   28 - #202020
              40   72 - #ffffff
              84   72 - #6e6e6e
             200   96 - #dadada
              20  104 - #dadada
             140  108 - #f0f0f0
             252  108 - #4c4c4c
             264  160 - #9d9d9d
             316  160 - #6e6e6e
              56  164 - #8f8f8f
             112  164 - #646464
             140  164 - #9e9e9e
             164  164 - #858585
             172  164 - #646464
             140  180 - #e8590c
              56  196 - #f3e9dd
              56  200 - #f3e9dd
             168  200 - #ffffff
             240  200 - #f3e9dd
             112  204 - #e8590c
             376  208 - #f3e9dd
             140  216 - #e8590c
             300  216 - #f3e9dd
             300  504 - #ffffff
               4  592 - #ffffff
             592  592 - #ffffff
";

const TAPPED: &str = r"
             592    4 - #ffffff
             116   20 - #3f3f3f
              32   28 - #ffffff
              92   28 - #202020
             168   28 - #202020
              68   32 - #212121
              40   72 - #ffffff
              76   72 - #959595
             200   96 - #dadada
             140  104 - #f0f0f0
             256  108 - #202020
             316  160 - #6e6e6e
              56  164 - #8f8f8f
              92  164 - #ffffff
             140  164 - #9e9e9e
             164  164 - #858585
             240  164 - #656565
             268  164 - #646464
             132  180 - #e8590c
             188  184 - #e8590c
              56  196 - #f3e9dd
             336  196 - #f3e9dd
              56  200 - #f3e9dd
              60  200 - #6b5b4d
             240  200 - #f3e9dd
             376  208 - #f3e9dd
             124  216 - #e8590c
             184  216 - #e8590c
             300  216 - #f3e9dd
             300  520 - #ffffff
               4  592 - #ffffff
             592  592 - #ffffff
";

const DARK: &str = r"
             592    4 - #111113
             116   20 - #cfd0d2
              48   24 - #edeef0
              92   28 - #edeef0
             168   28 - #edeef0
              68   32 - #ecedef
              84   68 - #a5a9af
              40   72 - #111113
              76   72 - #7d8085
             260   92 - #2c2e32
             288   92 - #2e3135
             236  104 - #2c2e32
             140  108 - #1d1e21
             200  116 - #323639
             268  120 - #2c2e32
             264  160 - #75787c
              56  164 - #84878c
              92  164 - #111113
             140  164 - #75777c
             172  164 - #b0b4ba
             240  164 - #afb3b9
             316  164 - #a6aab0
             188  184 - #e8590c
              56  196 - #2a221b
             168  200 - #ffffff
             256  200 - #c3b2a1
             112  204 - #e8590c
             196  208 - #e8590c
             140  216 - #e8590c
             300  504 - #111113
               4  592 - #111113
             592  592 - #111113
";
