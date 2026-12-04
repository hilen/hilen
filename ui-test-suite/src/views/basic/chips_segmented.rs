use anyhow::{Result, ensure};
use hilen::{
    dispatch::{from_main, wait_for_next_frame},
    refs::{Own, Weak},
    ui::{
        ChipPick, Chips, Color, DynamicColor, Label, SegmentedControl, Setup, TextAlignment, Theme,
        ThemeMode, ViewData, ViewFrame, ViewTest, view,
    },
    ui_test::{check_colors, checkpoint, inject_touches},
};

/// Chips in rows that wrap, picked 1 or many at a time, and a segmented
/// control. Taps fire `changed`, the setters called by code do not.
#[view]
struct ChipsSegmented {
    events: Own<Vec<String>>,

    #[init]
    status:   Label,
    many:     Chips,
    one:      Chips,
    segments: SegmentedControl,
}

impl Setup for ChipsSegmented {
    fn setup(self: Weak<Self>) {
        self.set_color(DynamicColor::new(Color::hex("#F7F7FA"), Color::hex("#1C1C1E")));
        self.status
            .set_text("tap the chips")
            .set_text_size(18)
            .set_alignment(TextAlignment::Left);
        self.status
            .set_text_color(DynamicColor::new(Color::hex("#1C1C1E"), Color::hex("#F2F2F4")));
        self.status.place().t(10).lr(10).h(30);

        self.many.set_pick(ChipPick::Many);
        self.many.set_texts(["Air", "Soil", "Light", "Water level", "CO2", "Humidity"]);
        self.many.place().t(50).l(20).w(300);

        self.one.set_texts(["Day", "Week", "Month"]);
        self.one.place().t(200).l(20).w(400);

        self.segments.set_texts(["List", "Grid", "Map"]);
        self.segments.place().t(260).l(20).w(300);

        let mut events = self.events.weak();
        self.many.changed.val(move |on| {
            events.push(format!("many {on:?}"));
            self.status.set_text(format!("many on: {on:?}"));
        });
        self.one.changed.val(move |on| events.push(format!("one {on:?}")));
        self.segments.changed.val(move |index| events.push(format!("segment {index}")));
    }
}

impl ViewTest for ChipsSegmented {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        settle();
        from_main(move || {
            let first = view.many.chip(0).unwrap();
            let last = view.many.chip(5).unwrap();
            ensure!(last.y() > first.y(), "the chips wrap to a second row");
            ensure!(
                near(view.many.height(), last.max_y()),
                "the height follows the rows {}",
                view.many.height()
            );
            ensure!(
                view.one.picked() == Some(0),
                "a pick of 1 starts on the first chip"
            );

            view.many.set_on_indexes([1, 3]);
            view.segments.set_picked(2);
            ensure!(view.events.is_empty(), "setters fire nothing {:?}", *view.events);
            Ok(())
        })?;
        check_colors(SET_BY_CODE)?;
        checkpoint("Soil and Water level on, Day picked, Map picked, all set by code")?;

        tap_chip(view.many.chip(0));
        tap_chip(view.many.chip(1));
        tap_chip(view.one.chip(2));
        tap_chip(view.one.chip(2));
        let segment = from_main(move || *view.segments.frame());
        tap((segment.origin.x + 50.0, segment.origin.y + 16.0));

        from_main(move || {
            ensure!(
                *view.events == ["many [0, 1, 3]", "many [0, 3]", "one [2]", "segment 0"],
                "events {:?}",
                *view.events
            );
            ensure!(
                view.many.on_texts() == ["Air", "Water level"],
                "{:?}",
                view.many.on_texts()
            );
            ensure!(view.segments.picked_text() == "List");
            Ok(())
        })?;
        check_colors(TAPPED)?;
        checkpoint("Air and Water level on, Month picked, List picked by taps")?;

        from_main(|| Theme::set_mode(ThemeMode::Dark));
        settle();
        check_colors(DARK)?;
        checkpoint("the same in the dark theme")?;
        from_main(|| Theme::set_mode(ThemeMode::System));

        Ok(())
    }
}

fn tap_chip(chip: Option<Weak<hilen::ui::ToolButton>>) {
    let chip = chip.unwrap();
    let center = from_main(move || chip.absolute_frame().center());
    tap((center.x, center.y));
}

fn tap(at: (f32, f32)) {
    let (x, y) = (at.0.round(), at.1.round());
    inject_touches(format!("{x} {y} b\n{x} {y} e"));
    settle();
}

fn settle() {
    for _ in 0..3 {
        wait_for_next_frame();
    }
}

const SET_BY_CODE: &str = r"
              64   20 - #242426
              28   24 - #1c1c1e
             124   24 - #f7f7fa
              64   28 - #242426
             188   60 - #e1ecff
              56   64 - #d8d8dd
              96   64 - #0a6cff
             128   64 - #4e4e50
             252   64 - #589bff
             272   64 - #d9d9de
              40   68 - #414143
              44   68 - #58585a
              96   68 - #0a6cff
             252   68 - #589bff
             272   68 - #d7d7db
              36  100 - #f7f7fa
              72  108 - #6d6d6f
             592  156 - #f7f7fa
              40  200 - #0a6cff
              44  200 - #0a6cff
             176  200 - #d1d1d6
             104  216 - #7a7a7c
             312  260 - #d9d9da
              60  276 - #202020
             160  276 - #efeff0
             280  276 - #ffffff
             276  280 - #dfdfdf
             120  284 - #d9d9da
             220  284 - #d9d9da
             300  572 - #f7f7fa
               4  592 - #f7f7fa
             592  592 - #f7f7fa
            ";
const TAPPED: &str = r"
              28   24 - #1c1c1e
              92   24 - #1d1d1f
             136   24 - #f7f7fa
              28   28 - #3c3c3e
             188   60 - #e1ecff
             128   64 - #4e4e50
             252   64 - #589bff
             272   64 - #d9d9de
              40   68 - #2e82ff
              44   68 - #458fff
              96   68 - #1c1c1e
             252   68 - #589bff
             272   68 - #d7d7db
              72  108 - #6d6d6f
             592  156 - #f7f7fa
              40  200 - #d1d1d6
             152  200 - #0a6cff
             164  200 - #0a6cff
             172  200 - #0a6cff
             176  200 - #0a6cff
              20  216 - #d3d3d8
             104  216 - #7a7a7c
              84  260 - #d9d9da
             112  260 - #d9d9da
              60  272 - #202020
             160  276 - #efeff0
             280  276 - #efeff0
              20  284 - #d9d9da
             220  284 - #d9d9da
             352  516 - #f7f7fa
             108  592 - #f7f7fa
             592  592 - #f7f7fa
            ";
const DARK: &str = r"
              92   24 - #f1f1f3
             136   24 - #1c1c1e
              28   28 - #d3d3d5
              32   60 - #1f3352
             188   60 - #1f3352
             128   64 - #c1c1c3
             252   64 - #447bc0
             296   64 - #1c1c1e
              40   68 - #5092e2
              44   68 - #4a86d0
              96   68 - #f2f2f4
             216   68 - #1f3352
             252   68 - #447bc0
              72  108 - #a3a3a5
             592  128 - #1c1c1e
              40  200 - #48484e
              44  200 - #48484e
              88  200 - #48484e
             108  200 - #48484e
             152  200 - #5aa5ff
             164  200 - #5aa5ff
             172  200 - #5aa5ff
             188  208 - #1f3352
              20  216 - #45454b
             104  216 - #979799
              60  276 - #edeef0
             160  276 - #252628
             280  276 - #252628
             220  284 - #393d40
             112  288 - #333538
               4  592 - #1c1c1e
             592  592 - #1c1c1e
            ";

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}
