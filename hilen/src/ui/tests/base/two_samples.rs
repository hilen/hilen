use anyhow::{Result, ensure};

use crate::{
    self as hilen,
    deps::{hreads::from_main, refs::Weak},
    gm::color::{BLUE, GREEN, LIGHT_GRAY, RED, WHITE},
    ui::{Container, DrawingView, Label, Setup, Shadow, TextAlignment, ViewData, ViewFrame, ViewTest, view},
    ui_test::check_colors,
    window::{msaa_sample_count, msaa_sample_counts, set_msaa_sample_count},
};

// An app offers the counts of `msaa_sample_counts`, and 2 is among them only
// on a GPU that draws it. wgpu ends the app on a pass with a count the
// device was not opened for, so the device asks for the formats of the GPU,
// and a count it cannot draw goes down to 1.
#[view]
struct TwoSamples {
    #[init]
    title:  Label,
    card:   Container,
    text:   Label,
    ramp:   Container,
    path:   DrawingView,
    status: Label,
}

impl Setup for TwoSamples {
    fn setup(self: Weak<Self>) {
        self.title.set_alignment(TextAlignment::Center);
        self.text.set_alignment(TextAlignment::Center);
        self.status.set_alignment(TextAlignment::Center);
        self.set_color(LIGHT_GRAY);

        self.title.set_text("two samples per pixel").set_text_size(22);
        self.title.set_frame((20, 10, 560, 34));

        self.card.set_color(WHITE).set_corner_radius(16).set_shadow(Shadow::default());
        self.card.set_frame((40, 80, 240, 140));

        self.text.set_text("a card, a text").set_text_size(18);
        self.text.set_frame((40, 130, 240, 40));

        self.ramp.set_gradient(BLUE, GREEN).set_corner_radius(10);
        self.ramp.set_frame((330, 80, 230, 140));

        self.path.set_frame((40, 270, 520, 220));
        self.path.add_path([(0, 220), (260, 0), (520, 220)], RED);

        self.status.set_text_size(18);
        self.status.set_frame((20, 540, 560, 40));
    }
}

/// Asks for `count` and shows the count the frame draws.
fn ask(view: Weak<TwoSamples>, count: u32) -> u32 {
    from_main(move || {
        set_msaa_sample_count(count);
        let drawn = msaa_sample_count();
        let samples = if drawn == 1 { "sample" } else { "samples" };
        view.status.set_text(format!("{drawn} {samples} per pixel"));
        drawn
    })
}

fn one_then_two(view: Weak<TwoSamples>) -> Result<()> {
    ensure!(ask(view, 1) == 1, "1 sample is drawn on every device");
    check_colors(ONE_SAMPLE)?;

    let counts = from_main(msaa_sample_counts);
    let drawn = ask(view, 2);
    if counts.contains(&2) {
        ensure!(drawn == 2, "the device lists 2 samples and draws {drawn}");
        check_colors(TWO_SAMPLES)
    } else {
        ensure!(drawn == 1, "the device lists {counts:?} and draws {drawn} for 2");
        check_colors(ONE_SAMPLE)
    }
}

impl ViewTest for TwoSamples {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        // The tests after this one are recorded for the count of the run.
        let of_the_run = from_main(msaa_sample_count);

        let result = one_then_two(view);

        from_main(move || set_msaa_sample_count(of_the_run));

        result
    }
}

const ONE_SAMPLE: &str = r"
             592    4 - #e7e7e7
             292   20 - #000000
             224   28 - #e7e7e7
              48   80 - #c9c9c9
             168   80 - #ffffff
             380   80 - #0001e6
             276   88 - #ffffff
             332   96 - #001ecc
             508  100 - #0025c5
             452  116 - #0042ab
             404  136 - #00678a
             556  136 - #00678a
             128  152 - #ffffff
             152  152 - #ffffff
             188  152 - #000000
             280  156 - #b1b1b1
             356  156 - #008b69
             440  156 - #008b69
             492  176 - #00b048
             536  176 - #00b048
             332  196 - #00d427
             420  196 - #00d427
             556  212 - #00f10c
             376  216 - #00f906
             264  220 - #9c9c9c
              44  224 - #cfcfcf
             172  228 - #d2d2d2
             420  388 - #ff0000
             592  476 - #e7e7e7
              44  488 - #ff0000
             340  560 - #e7e7e7
             232  564 - #131313
            ";

const TWO_SAMPLES: &str = r"
             592    4 - #e7e7e7
             292   20 - #000000
             196   28 - #000000
              48   80 - #c9c9c9
             140   80 - #ffffff
             380   80 - #0001e6
             276   88 - #ffffff
             332   96 - #001ecc
             508  100 - #0025c5
             452  116 - #0042ab
             404  136 - #00678a
             556  136 - #00678a
             128  152 - #ffffff
             152  152 - #ffffff
             188  152 - #010101
             280  156 - #b1b1b1
             356  156 - #008b69
             440  156 - #008b69
             492  176 - #00b048
             536  176 - #00b048
             332  196 - #00d427
             420  196 - #00d427
             556  212 - #00f10c
             376  216 - #00f906
             264  220 - #9c9c9c
              44  224 - #cfcfcf
             172  228 - #d2d2d2
             412  384 - #ff0000
             592  472 - #e7e7e7
              44  488 - #ff0000
             244  560 - #e7e7e7
             344  560 - #e7e7e7
            ";
