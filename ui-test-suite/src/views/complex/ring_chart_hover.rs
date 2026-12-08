use anyhow::{Context, Result, ensure};
use hilen::{
    dispatch::{from_main, wait_for_next_frame},
    refs::Weak,
    ui::{
        Color, Container, Hover, Label, Point, RingChart, RingHit, RingPiece, Setup, TextAlignment, ViewData,
        ViewFrame, ViewTest, view,
    },
    ui_test::{check_colors, checkpoint, inject_touches},
};

/// The pointer over a ring chart lights the piece under it, then the
/// center, and nothing on the free part of the ring or off the rings. The
/// red dot is where the pointer is, the status line names what is lit.
#[view]
struct RingChartHover {
    changes: Vec<Option<RingHit>>,

    #[init]
    title:   Label,
    chart:   RingChart,
    status:  Label,
    pointer: Container,
}

impl Setup for RingChartHover {
    fn setup(mut self: Weak<Self>) {
        self.set_color(Color::hex("#FFFFFF"));
        for label in [self.title, self.status] {
            label.set_alignment(TextAlignment::Center).set_text_color(Color::hex("#1C1C1E"));
        }
        self.title.set_text("ring chart under the pointer");
        self.title.place().t(10).lr(10).h(30);
        self.chart.place().t(50).center_x().size(400, 400);
        self.status.set_text("lit: nothing");
        self.status.place().t(470).lr(10).h(30);
        self.pointer.set_color(Color::hex("#FF2D55")).set_corner_radius(6);
        self.pointer.set_hidden(true);

        self.chart.set_total(Some(120.0)).set_pieces([
            RingPiece::new(50.0).children([RingPiece::new(30.0), RingPiece::new(15.0)]),
            RingPiece::new(30.0),
            RingPiece::new(10.0),
        ]);
        self.chart.hover_changed.val(move |hit: Option<RingHit>| {
            let text = match &hit {
                None => "nothing".to_string(),
                Some(RingHit::Center) => "center".to_string(),
                Some(RingHit::Piece(path)) => format!("piece {path:?}"),
            };
            self.status.set_text(format!("lit: {text}"));
            self.changes.push(hit);
        });
    }
}

fn move_to(view: Weak<RingChartHover>, point: Point) -> Option<RingHit> {
    inject_touches(format!("{:.0} {:.0} m", point.x, point.y));
    from_main(move || {
        view.pointer.set_hidden(false);
        view.pointer.set_frame((point.x - 6.0, point.y - 6.0, 12.0, 12.0));
    });
    wait_for_next_frame();
    // Read before the hold. In human mode the real mouse moves during it.
    from_main(move || view.chart.lit().cloned())
}

impl ViewTest for RingChartHover {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        // Cursor position and hover state can leak from previous tests.
        from_main(Hover::clear);
        for _ in 0..4 {
            wait_for_next_frame();
        }
        let (origin, folder) = from_main(move || -> Result<(Point, Point)> {
            let folder = view.chart.piece_center(&[0]).context("the first folder is drawn")?;
            Ok((view.chart.absolute_frame().origin, folder))
        })?;
        let at = |x: f32, y: f32| Point::new(origin.x + x, origin.y + y);

        let lit = move_to(view, at(folder.x, folder.y));
        ensure!(
            lit == Some(RingHit::Piece(vec![0])),
            "on the first folder {lit:?} is lit"
        );
        check_colors(PIECE_LIT)?;
        checkpoint("pointer on the first folder, it is outlined and lighter")?;

        let lit = move_to(view, at(200.0, 210.0));
        ensure!(lit == Some(RingHit::Center), "on the center {lit:?} is lit");
        check_colors(CENTER_LIT)?;
        checkpoint("pointer on the center, the center is outlined, the folder is plain again")?;

        // 315 degrees on the first ring is in the free quarter.
        let angle = 315f32.to_radians();
        let lit = move_to(view, at(200.0 + 78.0 * angle.sin(), 200.0 - 78.0 * angle.cos()));
        ensure!(lit.is_none(), "on the free quarter {lit:?} is lit");
        checkpoint("pointer on the free quarter, nothing is lit")?;

        let lit = move_to(view, at(200.0, 520.0));
        ensure!(lit.is_none(), "below the chart {lit:?} is lit");
        let changes = from_main(move || view.changes.clone());
        ensure!(
            changes == vec![Some(RingHit::Piece(vec![0])), Some(RingHit::Center), None],
            "the hover changes were {changes:?}"
        );
        checkpoint("pointer below the chart, nothing is lit, 3 changes were sent")?;
        Ok(())
    }
}

const PIECE_LIT: &str = r"
             212   20 - #1c1c1e
             476   20 - #1c1c1e
             152   24 - #ffffff
             348   24 - #ffffff
             264   28 - #1c1c1e
             312   32 - #ffffff
             396   36 - #1d1d1f
             304  124 - #f68a8a
             376  148 - #f68a8a
             312  196 - #e5e5ea
             248  224 - #e5e5ea
             376  224 - #ff2d55
             372  228 - #ff2d55
             380  228 - #ff2d55
             372  232 - #ff2d55
             232  252 - #06b88f
             428  252 - #f68a8a
             300  256 - #e5e5ea
             208  268 - #06b88f
             240  280 - #06b88f
             332  304 - #1c1c1e
             416  304 - #f68a8a
             276  308 - #f2ae2e
             240  320 - #f2ae2e
             292  340 - #f2ae2e
             592  360 - #ffffff
               4  364 - #ffffff
             240  476 - #1c1c1e
             312  484 - #ffffff
             376  496 - #1c1c1e
               4  592 - #ffffff
             588  592 - #ffffff
            ";

const CENTER_LIT: &str = r"
             344   16 - #1c1c1e
             128   20 - #1c1c1e
             212   20 - #1c1c1e
             292   24 - #ffffff
             472   24 - #ffffff
             176   28 - #ffffff
             396   36 - #1d1d1f
             328  124 - #f68a8a
             380  152 - #f68a8a
             312  188 - #f25c5c
             592  196 - #ffffff
             384  208 - #f25c5c
             428  236 - #f68a8a
             208  252 - #06b88f
             300  256 - #ff2d55
             296  260 - #ff2d55
             304  260 - #ff2d55
             300  264 - #ff2d55
             236  268 - #06b88f
             212  276 - #06b88f
             392  276 - #ffffff
             352  288 - #f25c5c
             224  296 - #f2ae2e
             288  308 - #1c1c1e
             404  324 - #f68a8a
             252  328 - #f2ae2e
             344  332 - #f2ae2e
               4  360 - #ffffff
             252  480 - #1c1c1e
             324  492 - #1d1d1f
               4  592 - #ffffff
             592  592 - #ffffff
            ";
