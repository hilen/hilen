use anyhow::Result;
use hilen::{
    dispatch::{from_main, wait_for_next_frame},
    refs::Weak,
    ui::{
        BLACK, Color, Container, DynamicColor, Hover, Label, SegmentedControl, SegmentedStyle, Setup,
        TextAlignment, ViewData, ViewFrame, ViewSubviews, ViewTest, WHITE, view,
    },
    ui_test::{check_colors, checkpoint, inject_touches},
};

/// The fill of the `hover` color of `SegmentedStyle` under the pointer. A
/// segment that is not picked takes it, the picked pill keeps its own fill.
/// The hover of the default style is a faint gray a probe cannot tell from
/// the track, so this control has a blue one.
///
/// A pointer move draws nothing on its own, so a black square marks the
/// cursor.
#[view]
struct SegmentedHover {
    pointer: Weak<Container>,

    #[init]
    status:   Label,
    segments: SegmentedControl,
}

impl Setup for SegmentedHover {
    fn setup(mut self: Weak<Self>) {
        self.set_color(WHITE);
        self.status
            .set_text("pointer away, List picked")
            .set_text_size(18)
            .set_alignment(TextAlignment::Left);
        self.status.set_text_color(BLACK);
        self.status.place().t(10).lr(10).h(30);

        self.segments.set_style(SegmentedStyle {
            hover: DynamicColor::new(Color::hex("#B9CCFF"), Color::hex("#33406A")).into(),
            ..SegmentedStyle::DEFAULT
        });
        self.segments.set_texts(["List", "Grid", "Map"]);
        self.segments.place().t(80).l(20).w(360);

        let pointer = Container::new();
        pointer.set_z_position(0.1);
        pointer
            .set_color(BLACK)
            .set_border_width(2)
            .set_border_color(WHITE)
            .set_size(10, 10);
        pointer.set_hidden(true);
        self.pointer = self.add_subview(pointer);
    }
}

impl SegmentedHover {
    fn move_to(view: Weak<Self>, x: u32, y: u32, status: &'static str) {
        inject_touches(format!("{x} {y} m"));
        from_main(move || {
            view.pointer.set_hidden(false);
            view.pointer.set_center((x, y));
            view.status.set_text(status);
        });
        for _ in 0..3 {
            wait_for_next_frame();
        }
    }
}

impl ViewTest for SegmentedHover {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        from_main(Hover::clear);

        Self::move_to(view, 250, 104, "pointer on Grid, it takes the blue hover");
        check_colors(ON_GRID)?;
        checkpoint("pointer on Grid, Grid is blue, List keeps its pill")?;

        Self::move_to(view, 130, 104, "pointer on the picked List, its pill stays");
        check_colors(ON_LIST)?;
        checkpoint("pointer on List, the pill stays white, Grid is back to the track")?;

        Self::move_to(view, 300, 400, "pointer away, no segment is lit");
        check_colors(AWAY)?;
        checkpoint("pointer away, no segment is lit")?;

        Ok(())
    }
}

const ON_GRID: &str = r"
             580    4 - #ffffff
             256   20 - #2c2c2c
              28   24 - #000000
             172   24 - #ffffff
             228   24 - #000000
             256   24 - #2c2c2c
              52   28 - #0b0b0b
              72   28 - #ffffff
             104   28 - #161616
             184   28 - #000000
             208   28 - #010101
             236   28 - #ffffff
             256   28 - #2c2c2c
             316   28 - #ffffff
              28   32 - #232323
              28   80 - #dadada
              52   80 - #dadada
             112   80 - #dadada
             144   80 - #b9ccff
             176   80 - #b9ccff
             236   80 - #b9ccff
              88   96 - #464646
             208   96 - #b9ccff
             316   96 - #202020
             200  100 - #b9ccff
              20  104 - #dadada
             164  108 - #b9ccff
             252  108 - #ffffff
             592  268 - #ffffff
             324  400 - #ffffff
              96  592 - #ffffff
             592  592 - #ffffff
";

const ON_LIST: &str = r"
             576    4 - #ffffff
             200   20 - #000000
             276   20 - #191919
              28   24 - #000000
             160   24 - #ffffff
             188   24 - #ffffff
             224   24 - #0e0e0e
             264   24 - #ffffff
             276   24 - #191919
              48   28 - #000000
              72   28 - #ffffff
             104   28 - #161616
             132   28 - #ffffff
             200   28 - #000000
             276   28 - #191919
             312   28 - #ffffff
              28   32 - #232323
              28   80 - #dadada
              52   80 - #dadada
              76   80 - #dadada
             116   80 - #dadada
              88   96 - #464646
             208   96 - #f0f0f0
             316   96 - #202020
              20  104 - #dadada
             132  104 - #000000
             260  104 - #dadada
             592  268 - #ffffff
               4  356 - #ffffff
             324  400 - #ffffff
              96  592 - #ffffff
             592  592 - #ffffff
";

const AWAY: &str = r"
             564    4 - #ffffff
              28   24 - #000000
             196   24 - #000000
             264   24 - #282828
              48   28 - #000000
              72   28 - #ffffff
              88   28 - #000000
             120   28 - #ffffff
             164   28 - #ffffff
             216   28 - #000000
             236   28 - #010101
              28   32 - #232323
              28   80 - #dadada
              52   80 - #dadada
             108   80 - #dadada
             132   80 - #dadada
             260   88 - #dadada
              72   92 - #ffffff
              80   92 - #ffffff
              84   92 - #ffffff
              88   96 - #464646
             208   96 - #f0f0f0
             316   96 - #202020
              20  104 - #dadada
             260  104 - #dadada
             592  264 - #ffffff
              56  348 - #ffffff
             300  400 - #000000
             492  428 - #ffffff
               4  592 - #ffffff
             216  592 - #ffffff
             592  592 - #ffffff
";
