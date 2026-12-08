use anyhow::{Context, Result, ensure};
use hilen::{
    dispatch::{from_main, wait_for_next_frame},
    refs::Weak,
    ui::{
        Color, DynamicColor, Label, Point, RingChart, RingHit, RingPiece, Setup, TextAlignment, Theme,
        ThemeMode, ViewData, ViewFrame, ViewTest, view,
    },
    ui_test::{check_colors, checkpoint, inject_touches},
};

const PAGE: DynamicColor = DynamicColor::new(Color::hex("#FFFFFF"), Color::hex("#111114"));
const TEXT: DynamicColor = DynamicColor::new(Color::hex("#1C1C1E"), Color::hex("#F2F2F4"));

/// A ring chart of a disk: 3 folders with what they hold, and a total
/// bigger than their sum, so the last quarter of the first ring stays empty
/// like free space. A tap on a piece and on the center names it in the
/// status line, then the chart turns dark with the page.
#[view]
struct RingCharts {
    last: Option<RingHit>,

    #[init]
    title:  Label,
    chart:  RingChart,
    status: Label,
}

impl Setup for RingCharts {
    fn setup(mut self: Weak<Self>) {
        self.set_color(PAGE);
        for label in [self.title, self.status] {
            label.set_alignment(TextAlignment::Center).set_text_color(TEXT);
        }
        self.title.set_text("ring chart: 3 folders, a free quarter");
        self.title.place().t(10).lr(10).h(30);
        self.chart.place().t(50).center_x().size(400, 400);
        self.status.set_text("tapped: nothing");
        self.status.place().t(470).lr(10).h(30);

        self.chart.set_total(Some(120.0)).set_pieces([
            RingPiece::new(50.0).children([
                RingPiece::new(30.0).children([RingPiece::new(20.0), RingPiece::new(6.0)]),
                RingPiece::new(15.0),
            ]),
            RingPiece::new(30.0).children([RingPiece::new(30.0).children([RingPiece::new(12.0)])]),
            RingPiece::new(10.0).color(Color::hex("#7F8C8D")),
        ]);
        self.chart.tapped.val(move |hit: RingHit| {
            self.status.set_text(format!("tapped: {}", name(&hit)));
            self.last = Some(hit);
        });
    }
}

fn name(hit: &RingHit) -> String {
    match hit {
        RingHit::Center => "center".to_string(),
        RingHit::Piece(path) => format!("piece {path:?}"),
    }
}

/// The point of the window at `radius` and `degrees` from the top of the
/// chart, which is 400 by 400 points.
fn on_chart(origin: Point, radius: f32, degrees: f32) -> Point {
    let angle = degrees.to_radians();
    Point::new(
        origin.x + 200.0 + radius * angle.sin(),
        origin.y + 200.0 - radius * angle.cos(),
    )
}

fn tap(point: Point) {
    inject_touches(format!(
        "{x:.0} {y:.0} b\n{x:.0} {y:.0} e",
        x = point.x,
        y = point.y
    ));
    wait_for_next_frame();
}

fn set_theme(mode: ThemeMode) {
    from_main(move || Theme::set_mode(mode));
    wait_for_next_frame();
}

impl ViewTest for RingCharts {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        for _ in 0..4 {
            wait_for_next_frame();
        }
        let (origin, folder) = from_main(move || -> Result<(Point, Point)> {
            let chart = view.chart;
            ensure!(
                chart.hit((200.0, 200.0)) == Some(RingHit::Center),
                "the middle is the center"
            );
            let deep = chart.piece_center(&[0, 0, 1]).context("the third ring is drawn")?;
            ensure!(
                chart.hit(deep) == Some(RingHit::Piece(vec![0, 0, 1])),
                "the middle of a piece hits it"
            );
            // The radius is 200, the center takes 60 and each of the 4
            // rings 35, the first ring runs from 62 to 95.
            let free = on_chart(Point::new(0.0, 0.0), 78.0, 315.0);
            ensure!(chart.hit(free).is_none(), "the free quarter hits nothing");
            let gap = on_chart(Point::new(0.0, 0.0), 96.0, 75.0);
            ensure!(chart.hit(gap).is_none(), "the gap between 2 rings hits nothing");
            ensure!(
                chart.hit((5.0, 5.0)).is_none(),
                "a corner of the view hits nothing"
            );
            let folder = chart.piece_center(&[1]).context("the second folder is drawn")?;
            Ok((chart.absolute_frame().origin, folder))
        })?;

        tap(Point::new(origin.x + folder.x, origin.y + folder.y));
        let last = from_main(move || view.last.clone());
        ensure!(
            last == Some(RingHit::Piece(vec![1])),
            "a tap on the second folder sent {last:?}"
        );
        checkpoint("the second folder was tapped, the status line names piece [1]")?;

        tap(on_chart(origin, 20.0, 0.0));
        let last = from_main(move || view.last.clone());
        ensure!(last == Some(RingHit::Center), "a tap on the center sent {last:?}");
        check_colors(LIGHT)?;
        checkpoint("light: 3 folders in red, yellow and gray, the free quarter empty, center tapped")?;

        set_theme(ThemeMode::Dark);
        check_colors(DARK)?;
        checkpoint("dark: the page and the chart turned dark, the pieces brighter")?;
        set_theme(ThemeMode::System);
        Ok(())
    }
}

const LIGHT: &str = r"
             188   16 - #1c1c1e
             300   20 - #1c1c1e
             424   24 - #ffffff
             524   24 - #ffffff
             108   36 - #1d1d1f
               4   48 - #ffffff
             372  104 - #f8abab
             304  124 - #f68a8a
             436  160 - #f8abab
             348  172 - #f25c5c
             288  192 - #e5e5ea
             448  216 - #f8abab
             388  224 - #f25c5c
             324  248 - #e5e5ea
             220  252 - #7f8c8d
             272  256 - #e5e5ea
             240  272 - #7f8c8d
             424  276 - #f68a8a
             212  284 - #7f8c8d
             368  284 - #f25c5c
             244  300 - #f2ae2e
             300  312 - #f2ae2e
             344  332 - #f2ae2e
             396  332 - #f68a8a
             208  340 - #f6c569
             268  372 - #f6c569
             332  396 - #f8d593
             200  480 - #1c1c1e
             300  480 - #1c1c1e
             384  492 - #ffffff
               4  592 - #ffffff
             592  592 - #ffffff
            ";

const DARK: &str = r"
             188   16 - #f2f2f4
             356   20 - #f2f2f4
             524   24 - #111114
             100   28 - #111114
             268   32 - #f2f2f4
               4   48 - #111114
             308  124 - #bc5253
             380  128 - #8c4041
             352  184 - #ff6b6b
             288  192 - #3a3a3c
             456  212 - #8c4041
             368  244 - #ff6b6b
             220  252 - #7f8c8d
             308  252 - #3a3a3c
             240  272 - #7f8c8d
             424  280 - #bc5253
             212  284 - #7f8c8d
             344  288 - #3a3a3c
             244  300 - #ffd166
             300  312 - #ffd166
             348  328 - #ff6b6b
             264  336 - #ffd166
             392  336 - #bc5253
             208  340 - #bc9b4f
             320  364 - #bc9b4f
             276  376 - #bc9b4f
             352  404 - #8c753f
             200  480 - #f2f2f4
             300  480 - #f2f2f4
             384  492 - #111114
               4  592 - #111114
             592  592 - #111114
            ";
