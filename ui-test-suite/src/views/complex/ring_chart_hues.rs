use anyhow::{Context, Result, ensure};
use hilen::{
    dispatch::{from_main, wait_for_next_frame},
    refs::Weak,
    ui::{
        Color, DynamicColor, Label, Point, RingChart, RingHit, RingPiece, Setup, TextAlignment, Theme,
        ThemeMode, ViewData, ViewTest, view,
    },
    ui_test::{check_colors, checkpoint},
};

const PAGE: DynamicColor = DynamicColor::new(Color::hex("#FFFFFF"), Color::hex("#1E1F24"));
const TEXT: DynamicColor = DynamicColor::new(Color::hex("#1C1C1E"), Color::hex("#F2F2F4"));
const CENTER: DynamicColor = DynamicColor::new(Color::hex("#F2F2F5"), Color::hex("#26272D"));
const BORDER: DynamicColor = DynamicColor::new(Color::hex("#C7C7CE"), Color::hex("#5A5B63"));

/// A ring chart in the style of a disk map: a hue for each piece by where
/// it sits, 6 rings that get thinner further out, a free quarter and a line
/// around the center. In the light theme and then the dark one.
#[view]
struct RingChartHues {
    #[init]
    title: Label,
    chart: RingChart,
}

/// A folder `depth` levels deep, each level 2 children of 60 and 40.
fn nested(value: f64, depth: usize) -> RingPiece {
    if depth == 0 {
        return RingPiece::new(value);
    }
    RingPiece::new(value).children([nested(value * 0.6, depth - 1), nested(value * 0.4, depth - 1)])
}

impl Setup for RingChartHues {
    fn setup(self: Weak<Self>) {
        self.set_color(PAGE);
        self.title
            .set_text("hues by angle, thinner rings")
            .set_text_color(TEXT)
            .set_alignment(TextAlignment::Center);
        self.title.place().t(10).lr(10).h(30);
        self.chart.place().t(50).center_x().size(500, 500);
        self.chart
            .set_rings(6)
            .set_ring_falloff(0.8)
            .set_hue_by_angle(true)
            .set_center_color(CENTER)
            .set_center_border(1.5, BORDER)
            .set_total(Some(120.0))
            .set_pieces([
                nested(50.0, 5),
                nested(25.0, 5),
                nested(15.0, 5),
                RingPiece::new(10.0).color(Color::hex("#8E8E93")),
            ]);
    }
}

fn set_theme(mode: ThemeMode) {
    from_main(move || Theme::set_mode(mode));
    wait_for_next_frame();
}

impl ViewTest for RingChartHues {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        set_theme(ThemeMode::Light);
        for _ in 0..4 {
            wait_for_next_frame();
        }
        from_main(move || -> Result<()> {
            let chart = view.chart;
            let first = chart.piece_center(&[0]).context("the first ring is drawn")?;
            let deepest = chart.piece_center(&[0, 0, 0, 0, 0, 0]).context("the sixth ring is drawn")?;
            let middle = |point: Point| (point.x - 250.0).hypot(point.y - 250.0);
            // The radius is 250 and the center takes 75. With a falloff of
            // 0.8 the first ring is 47 wide, the sixth 16.
            ensure!(
                (middle(first) - 98.0).abs() < 2.0,
                "the first ring sits at {}",
                middle(first)
            );
            ensure!(
                (middle(deepest) - 242.0).abs() < 2.0,
                "the sixth ring sits at {}",
                middle(deepest)
            );
            ensure!(
                chart.hit((250.0 - 70.0, 250.0 - 70.0)).is_none(),
                "the free quarter hits nothing"
            );
            ensure!(
                chart.hit((250.0, 250.0)) == Some(RingHit::Center),
                "the middle is the center"
            );
            Ok(())
        })?;
        check_colors(LIGHT)?;
        checkpoint("light: green at the top through blue and pink, a gray piece, the free quarter empty")?;

        set_theme(ThemeMode::Dark);
        check_colors(DARK)?;
        checkpoint("dark: the same hues a little lighter, a dark center with a gray line")?;
        set_theme(ThemeMode::System);
        Ok(())
    }
}

const LIGHT: &str = r"
             116   20 - #1c1c1e
             472   24 - #1c1c1e
             304   52 - #c5edd0
             416   84 - #c5ede1
             304  180 - #3a85df
             432  200 - #75e1bc
             592  224 - #ffffff
             192  244 - #8e8e93
             456  280 - #58dfde
             376  300 - #ffffff
             136  304 - #dbe175
             220  304 - #dfae3a
             544  336 - #c5c5ed
              56  344 - #ede9c5
             192  368 - #dfa158
             484  368 - #9291e3
             332  372 - #df3a7b
             100  416 - #e7cdab
             216  420 - #df5a58
             388  420 - #8a58df
             276  424 - #df58b3
             508  432 - #d5c5ed
             164  448 - #e3a591
             456  472 - #d5abe7
             232  476 - #e1757f
             156  480 - #e7b6ab
             392  492 - #e391de
             280  496 - #e391b9
             196  508 - #e7abad
             324  524 - #e7abd1
             364  524 - #e7abde
             316  544 - #edc5dd
            ";

const DARK: &str = r"
             280   16 - #f2f2f4
             116   20 - #f2f2f4
             488   20 - #f2f2f4
             420   84 - #c9eee3
             304  172 - #6de3e2
             440  220 - #1e1f24
             532  220 - #c9ddee
             224  260 - #8e8e93
             548  292 - #c9d0ee
             376  300 - #1e1f24
             172  304 - #e3de6d
             476  304 - #978ae5
              72  308 - #e9edbf
             224  328 - #e2b750
             140  348 - #e5db8a
             280  372 - #5a5b63
             220  388 - #e2508a
             528  388 - #cfc9ee
             372  396 - #5093e2
             260  420 - #e36f6d
              96  428 - #eedcc9
             164  448 - #e9b6a5
             228  460 - #e58a92
             484  464 - #dfc9ee
             120  468 - #eed5c9
             296  488 - #e58ab1
             400  488 - #e9a5e4
             348  508 - #e9a5d4
             172  512 - #eecac9
             236  524 - #edbfc8
             300  548 - #eec9dd
             592  592 - #1e1f24
            ";
