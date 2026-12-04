use anyhow::{Result, ensure};
use hilen::{
    dispatch::{from_main, wait_for_next_frame},
    refs::Weak,
    ui::{
        Color, DynamicColor, Label, SegmentedControl, SegmentedStyle, Setup, TextAlignment, Theme, ThemeMode,
        ViewData, ViewFrame, ViewTest, view,
    },
    ui_test::{check_colors, checkpoint, inject_touches},
};

/// A segmented control under a global `SegmentedStyle` of an app: its own
/// track, picked segment and picked text, in the light and the dark theme.
#[view]
struct SegmentedStyleTest {
    #[init]
    status:   Label,
    caption:  Label,
    segments: SegmentedControl,
}

impl Setup for SegmentedStyleTest {
    fn setup(self: Weak<Self>) {
        self.set_color(pair("#F4F6FC", "#0E1222"));
        self.status
            .set_text("Quarters picked by code")
            .set_text_size(18)
            .set_alignment(TextAlignment::Left);
        self.status.set_text_color(pair("#1C1C1E", "#F2F2F4"));
        self.status.place().t(10).lr(10).h(30);

        self.caption
            .set_text("segmented control with the style of the app")
            .set_text_size(14)
            .set_alignment(TextAlignment::Left);
        self.caption.set_text_color(pair("#55596A", "#9AA0B4"));
        self.caption.place().t(60).lr(20).h(24);

        self.segments.set_texts(["Weeks", "Months", "Quarters"]);
        self.segments.set_picked(2);
        self.segments.place().t(100).l(20).w(360);
    }
}

impl ViewTest for SegmentedStyleTest {
    fn before_start() {
        from_main(|| {
            SegmentedStyle {
                track: pair("#DCE3F5", "#1B2340").into(),
                picked: pair("#3D5AFE", "#5B73FF").into(),
                picked_text: pair("#FFFFFF", "#FFFFFF").into(),
                ..SegmentedStyle::DEFAULT
            }
            .apply_globally();
        });
    }

    fn perform_test(view: Weak<Self>) -> Result<()> {
        settle();
        check_colors(STYLED)?;
        checkpoint("the track, the picked Quarters and its text in the colors of the style")?;

        let segment = from_main(move || *view.segments.frame());
        let (x, y) = (
            (segment.origin.x + 60.0).round(),
            (segment.origin.y + 16.0).round(),
        );
        inject_touches(format!("{x} {y} b\n{x} {y} e"));
        settle();
        from_main(move || {
            ensure!(
                view.segments.picked_text() == "Weeks",
                "{}",
                view.segments.picked_text()
            );
            view.status.set_text("Weeks picked by a tap");
            Ok(())
        })?;
        settle();
        check_colors(TAPPED)?;
        checkpoint("Weeks picked by a tap, in the picked color of the style")?;

        from_main(|| Theme::set_mode(ThemeMode::Dark));
        settle();
        check_colors(DARK)?;
        checkpoint("the same in the dark theme, with the dark colors of the style")?;
        from_main(|| Theme::set_mode(ThemeMode::System));

        Ok(())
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

const STYLED: &str = r"
              32   24 - #f4f6fc
              40   24 - #1c1c1e
             112   24 - #1c1c1e
             204   24 - #f4f6fc
              60   28 - #242426
             104   68 - #757988
             176   68 - #55596a
             192   68 - #616575
             264   68 - #55596a
              56   72 - #55596a
              64   72 - #55596a
             168   72 - #565a6b
             188   72 - #797c8b
             252   72 - #6d7180
             300   72 - #f4f6fc
             272  100 - #c8cfdf
             328  100 - #c8cfdf
             348  104 - #3d5afe
             372  104 - #3d5afe
             312  112 - #3d5afe
              80  116 - #202020
             208  116 - #dce3f5
             296  116 - #3d5afe
             300  116 - #ffffff
             140  124 - #c8cfdf
             260  124 - #c8cfdf
             336  128 - #3d5afe
             376  128 - #3d5afe
             592  308 - #f4f6fc
             300  448 - #f4f6fc
               4  592 - #f4f6fc
             592  592 - #f4f6fc
";

const TAPPED: &str = r"
              88   24 - #f4f6fc
             180   24 - #1c1c1e
             180   28 - #1c1c1e
             104   68 - #757988
             176   68 - #55596a
             192   68 - #616575
             264   68 - #55596a
              56   72 - #55596a
             168   72 - #565a6b
             188   72 - #797c8b
             252   72 - #6d7180
             300   72 - #f4f6fc
             108  100 - #c8cfdf
             132  100 - #c8cfdf
              40  104 - #3d5afe
              20  108 - #c8cfdf
              68  112 - #3d5afe
              76  112 - #3d5afe
              92  116 - #3d5afe
             208  116 - #dce3f5
             296  116 - #dce3f5
             304  116 - #46474b
             336  116 - #202020
              64  120 - #3d5afe
              44  124 - #3d5afe
             260  124 - #c8cfdf
              24  128 - #3d5afe
             120  128 - #3d5afe
             592  284 - #f4f6fc
             332  404 - #f4f6fc
             116  592 - #f4f6fc
             592  592 - #f4f6fc
";

const DARK: &str = r"
              56   24 - #0e1222
             180   24 - #f2f2f4
             180   28 - #f2f2f4
             104   68 - #7d8396
             176   68 - #9aa0b4
             192   68 - #9095a9
             264   68 - #9aa0b4
              56   72 - #9aa0b4
             168   72 - #999fb3
             188   72 - #7b8093
             252   72 - #858a9e
             300   72 - #0e1222
              40  104 - #5b73ff
             120  104 - #5b73ff
             260  108 - #303a55
              68  112 - #5b73ff
              76  112 - #5b73ff
              80  116 - #ffffff
              92  116 - #5b73ff
             192  116 - #1b2340
             260  116 - #303a55
             296  116 - #1b2340
             304  116 - #c3c5cd
             336  116 - #edeef0
              64  120 - #5b73ff
             260  124 - #303a55
              24  128 - #5b73ff
             136  128 - #5b73ff
             592  284 - #0e1222
             332  404 - #0e1222
             116  592 - #0e1222
             592  592 - #0e1222
";
