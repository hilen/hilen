use anyhow::{Result, ensure};
use hilen::{
    refs::Weak,
    ui::{Setup, Slider, ViewData, ViewTest, view},
    ui_test::{helpers::check_colors, inject_touches},
};

/// A thick slider with its thumb inside the track, like the big sliders of
/// a menu on a Mac. The track spans the whole 400 points from 100 to 500,
/// the thumb of radius 10 keeps its middle 14 points, half the track, from
/// each end, so it moves over 372 points, and the fill reaches the far
/// edge of the thumb.
#[view]
pub struct SliderThumbInside {
    #[init]
    slider: Slider,
}

impl Setup for SliderThumbInside {
    fn setup(self: Weak<Self>) {
        self.slider
            .set_horizontal()
            .set_thumb_inside(true)
            .set_track_thickness(28)
            .set_thumb_radius(10)
            .set_thumb_shadow(None)
            .place()
            .size(400, 28)
            .center();
    }
}

fn value_after(view: Weak<SliderThumbInside>, touches: &'static str, expected: f32) -> Result<()> {
    inject_touches(touches);
    let value = view.slider.value();
    ensure!(
        (value - expected).abs() < f32::EPSILON,
        "the slider is at {value}, not {expected}"
    );
    Ok(())
}

impl ViewTest for SliderThumbInside {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        // 93 of the 372 points of travel from 114.
        value_after(view, "207 300 b\n207 300 e", 0.25)?;
        value_after(view, "300 300 b\n300 300 e", 0.5)?;
        // The thumb, the fill under it and the track after it.
        check_colors(
            r"
             300  300 - #ffffff
             200  300 - #0a84ff
             400  300 - #d1d1d6
            ",
        )?;

        // At the minimum the fill is a circle under the thumb, its left edge
        // at the left edge of the track. The thumb does not stick out.
        value_after(view, "300 300 b\n150 300 m\n101 300 m\n101 300 e", 0.0)?;
        check_colors(
            r"
              98  300 - #597c95
             102  300 - #0a84ff
             114  300 - #ffffff
             300  300 - #d1d1d6
            ",
        )?;

        value_after(view, "114 300 b\n300 300 m\n499 300 m\n499 300 e", 1.0)?;
        check_colors(
            r"
             300  300 - #0a84ff
             486  300 - #ffffff
             498  300 - #0a84ff
             502  300 - #597c95
            ",
        )?;
        Ok(())
    }
}
