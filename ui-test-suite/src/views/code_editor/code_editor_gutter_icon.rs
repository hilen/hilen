use anyhow::{Result, ensure};
use hilen::{
    dispatch::{from_main, wait_for_next_frame},
    gm::ToF32,
    refs::Weak,
    ui::{
        BLACK, CodeEditor, CodePos, Color, DynamicColor, GutterIcon, Label, Setup, Theme, ThemeMode, UIColor,
        ViewData, ViewFrame, ViewTest, WHITE, view,
    },
    ui_test::{capture_screenshot, check_colors, inject_touches, set_record_probe_count},
};

use super::common::{SCAD, click_at, color_all, status_style};
use crate::text_points::click;

const GREEN: UIColor = UIColor::Dynamic(DynamicColor::new(Color::hex("#208a3c"), Color::hex("#57965c")));
const BLUE: UIColor = UIColor::Dynamic(DynamicColor::new(Color::hex("#0969da"), Color::hex("#58a6ff")));

/// The line with `module plate() {`.
const MODULE_LINE: usize = 3;
/// The line with `plate();`.
const CALL_LINE: usize = 11;
/// Where the test puts the caret first: after `size` on the second line.
const CARET: CodePos = CodePos { line: 1, byte: 4 };
/// The side of the box around the middle of an icon that `ink` reads, the
/// side of an icon at the text size of the editor.
const ICON_BOX: u32 = 16;
/// An icon is a thin outline, about 45 of its pixels have its color.
const ICON_INK: usize = 20;

/// A code editor with icons in its gutter, the way an editor app shows a
/// run button: a green play icon right of the number of `module plate()`
/// and a blue one right of the number of the call. A press on an icon
/// lights its line and leaves the caret and the keys where they are. The
/// icons move with their lines, show in the dark theme, and the room for
/// them goes with the last icon unless the app keeps it.
#[view]
struct CodeEditorGutterIcon {
    /// The lines whose icon was pressed, in the order of the presses.
    pressed: Vec<usize>,

    #[init]
    editor: CodeEditor,
    status: Label,
}

impl Setup for CodeEditorGutterIcon {
    fn setup(mut self: Weak<Self>) {
        self.set_color(WHITE);
        self.editor.place().t(10).lr(10).h(380);
        self.editor.set_text(SCAD);
        color_all(self.editor);
        self.editor.changed.val(move |_| color_all(self.editor));

        self.editor
            .set_gutter_icon(MODULE_LINE, GutterIcon::new("play.svg", GREEN, "Run plate"));
        self.editor
            .set_gutter_icon(CALL_LINE, GutterIcon::new("play.svg", BLUE, "Run the call"));
        self.editor.gutter_icon_pressed.val(move |line| {
            self.pressed.push(line);
            self.editor.set_highlight(Some(line..line + 1));
        });

        status_style(self.status);
        self.status.place().t(400).lr(10).b(10);
    }
}

fn say(view: Weak<CodeEditorGutterIcon>, text: &'static str) {
    from_main(move || {
        view.status.set_text(text);
    });
    wait_for_next_frame();
}

/// The middle of the icon in the gutter of `line`, on the screen.
fn icon_point(view: Weak<CodeEditorGutterIcon>, line: usize) -> (f32, f32) {
    from_main(move || {
        let point = view.editor.gutter_icon_point(line).expect("the line has no icon");
        let frame = view.editor.absolute_frame();
        (frame.x() + point.x, frame.y() + point.y)
    })
}

/// A click on the icon in the gutter of `line`.
fn press_icon(view: Weak<CodeEditorGutterIcon>, line: usize) {
    inject_touches(click(icon_point(view, line)));
    wait_for_next_frame();
}

/// How many pixels of the box of an icon around `middle` are green and
/// how many are blue. The color probes skip the edges of an icon, and an
/// outline is all edge, so only this count tells that an icon is drawn
/// and in which color.
fn ink(middle: (f32, f32)) -> Result<(usize, usize)> {
    let shot = capture_screenshot()?;
    let half = (ICON_BOX / 2).to_f32();
    let (mut green, mut blue) = (0, 0);
    for y in 0..ICON_BOX {
        for x in 0..ICON_BOX {
            let pixel = shot.get_pixel((middle.0 - half + x.to_f32(), middle.1 - half + y.to_f32()));
            if pixel.g > pixel.r.saturating_add(40) && pixel.g > pixel.b.saturating_add(40) {
                green += 1;
            }
            if pixel.b > pixel.r.saturating_add(40) && pixel.b > pixel.g.saturating_add(40) {
                blue += 1;
            }
        }
    }
    Ok((green, blue))
}

/// The box around `green_at` holds a green icon and the one around
/// `blue_at` a blue one, or with `shown` off neither holds any.
fn check_ink(green_at: (f32, f32), blue_at: (f32, f32), shown: bool, state: &str) -> Result<()> {
    let (first, second) = (ink(green_at)?, ink(blue_at)?);
    if shown {
        ensure!(
            first.0 >= ICON_INK && first.1 == 0,
            "{state}: the green icon has {} green and {} blue pixels",
            first.0,
            first.1
        );
        ensure!(
            second.1 >= ICON_INK && second.0 == 0,
            "{state}: the blue icon has {} blue and {} green pixels",
            second.1,
            second.0
        );
    } else {
        ensure!(
            first == (0, 0) && second == (0, 0),
            "{state}: the places of the icons have the pixels {first:?} and {second:?}"
        );
    }
    Ok(())
}

/// The x of the first char of the code, in the points of the editor.
fn code_x(view: Weak<CodeEditorGutterIcon>) -> f32 {
    wait_for_next_frame();
    from_main(move || {
        view.editor
            .point_of(CodePos::new(0, 0))
            .expect("the first line is not laid out")
            .x
    })
}

/// The middles of the green icon and of the blue one, on the screen.
type Places = ((f32, f32), (f32, f32));

/// A press on the green icon tells its line and lights it. The caret and
/// the keys stay where the click before put them.
fn press_keeps_the_caret(view: Weak<CodeEditorGutterIcon>) -> Result<()> {
    click_at(view.editor, CARET);
    press_icon(view, MODULE_LINE);
    let state = from_main(move || {
        (
            view.pressed.clone(),
            view.editor.cursor(),
            view.editor.is_editing(),
        )
    });
    ensure!(state.0 == [MODULE_LINE], "the pressed lines are {:?}", state.0);
    ensure!(state.1 == CARET, "the press moved the cursor to {:?}", state.1);
    ensure!(state.2, "the press took the keys from the editor");
    say(
        view,
        "a press on the green icon lit line 4, the caret stays after size on line 2",
    );
    check_colors(PRESSED)
}

/// A new first line moves both icons 1 line down, and a press on the blue
/// one tells its new line. Gives where the icons are now.
fn icons_move_with_their_lines(view: Weak<CodeEditorGutterIcon>, before: Places) -> Result<Places> {
    let moved = from_main(move || {
        let mut editor = view.editor;
        editor.set_highlight(None);
        let start = CodePos::new(0, 0);
        editor.replace(start, start, "// a new first line\n");
        (
            editor.gutter_icon(MODULE_LINE).is_some(),
            editor.gutter_icon(MODULE_LINE + 1).map(|icon| icon.tooltip.clone()),
            editor.gutter_icon(CALL_LINE + 1).map(|icon| icon.tooltip.clone()),
        )
    });
    ensure!(!moved.0, "the old line of the green icon still has an icon");
    ensure!(
        moved.1.as_deref() == Some("Run plate"),
        "the line of module plate has {:?}",
        moved.1
    );
    ensure!(
        moved.2.as_deref() == Some("Run the call"),
        "the line of the call has {:?}",
        moved.2
    );
    wait_for_next_frame();
    press_icon(view, CALL_LINE + 1);
    let pressed = from_main(move || view.pressed.clone());
    ensure!(
        pressed == [MODULE_LINE, CALL_LINE + 1],
        "the pressed lines are {pressed:?}"
    );
    say(
        view,
        "a new first line: the icons moved down with their lines, to 5 and 13, a press on the blue one lit \
         line 13",
    );
    check_colors(MOVED)?;
    let places = (icon_point(view, MODULE_LINE + 1), icon_point(view, CALL_LINE + 1));
    check_ink(places.0, places.1, true, "after the new first line")?;
    // The rows the icons left: `module plate` has no icon and no ink at
    // its old place, the old row of the call is an empty line now.
    check_ink(before.0, before.1, false, "the rows the icons left")?;
    Ok(places)
}

/// With the icons taken off their room goes too, and comes back with no
/// icon in it when the app keeps it. `with_icons` is where the code
/// started while the icons were there.
fn room_goes_and_is_kept(view: Weak<CodeEditorGutterIcon>, places: Places, with_icons: f32) -> Result<()> {
    from_main(move || {
        Theme::set_mode(ThemeMode::System);
        view.set_color(WHITE);
        view.status.set_text_color(BLACK);
        let mut editor = view.editor;
        editor.set_highlight(None);
        editor.clear_gutter_icons();
    });
    let without = code_x(view);
    ensure!(
        without < with_icons,
        "the code starts at {without} with no icon and at {with_icons} with icons"
    );
    say(
        view,
        "the icons are gone and their room with them, the code starts right after the numbers",
    );
    check_colors(CLEARED)?;
    let left = from_main(move || {
        (MODULE_LINE + 1..=CALL_LINE + 1)
            .filter(|line| view.editor.gutter_icon(*line).is_some())
            .count()
    });
    ensure!(left == 0, "{left} lines still have an icon after the clear");

    from_main(move || {
        view.editor.set_gutter_icon_room(true);
    });
    let kept = code_x(view);
    ensure!(
        (kept - with_icons).abs() < 0.01,
        "the code starts at {kept} with the room kept and at {with_icons} with icons"
    );
    say(
        view,
        "the app keeps the room: it is there with no icon in it, the code starts where it did with icons",
    );
    check_colors(ROOM)?;
    check_ink(places.0, places.1, false, "with the room kept")
}

impl ViewTest for CodeEditorGutterIcon {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        set_record_probe_count(64);
        say(
            view,
            "a green play icon right of the number 4 and a blue one right of 12, the numbers in 1 column, \
             the code starts after the room of the icons",
        );
        let with_icons = code_x(view);
        check_colors(LIGHT)?;
        let first_places = (icon_point(view, MODULE_LINE), icon_point(view, CALL_LINE));
        check_ink(first_places.0, first_places.1, true, "at the start")?;

        press_keeps_the_caret(view)?;
        let places = icons_move_with_their_lines(view, first_places)?;

        from_main(move || {
            Theme::set_mode(ThemeMode::Dark);
            view.set_color(BLACK);
            view.status.set_text_color(WHITE);
        });
        say(view, "the same in the dark theme");
        check_colors(DARK)?;
        check_ink(places.0, places.1, true, "in the dark theme")?;

        room_goes_and_is_kept(view, places, with_icons)
    }
}

/// Recorded with `--record-colors`.
const LIGHT: &str = r"
             592    4 - #ffffff
             408   16 - #ffffff
             104   24 - #6f7881
             136   24 - #6f7881
             192   24 - #747c86
             208   24 - #6f7881
             224   24 - #747c86
             100   44 - #282d33
              96   84 - #cf222e
              52   88 - #f6f8fa
              96   88 - #cf222e
             104   88 - #cf222e
             116   88 - #d02632
             152   88 - #8251df
             196  108 - #ffffff
             112  112 - #8250df
             148  112 - #a17ce7
             168  112 - #8453e0
             576  124 - #ffffff
             164  132 - #8453e0
             204  132 - #282d33
              28  148 - #bbc1c8
             452  152 - #ffffff
             148  156 - #a17ce7
             168  156 - #8453e0
             192  156 - #8251df
             344  172 - #ffffff
             208  176 - #8453e0
             228  176 - #a17ce7
             308  176 - #5b5f63
              32  196 - #8d96a0
             560  244 - #ffffff
              52  264 - #f6f8fa
              96  264 - #8251df
             108  264 - #8453e0
              96  284 - #24292f
             144  284 - #24292f
              80  288 - #24292f
              88  288 - #272c32
             128  288 - #272c32
             172  288 - #5b5f63
             196  288 - #ffffff
             404  316 - #ffffff
             292  364 - #ffffff
             592  364 - #ffffff
               4  388 - #ffffff
             296  484 - #0e0e0e
             360  484 - #121212
             412  484 - #000000
             476  484 - #ffffff
             532  484 - #464646
              76  488 - #333333
             144  488 - #272727
             224  488 - #ffffff
             256  488 - #444444
             348  488 - #000000
             404  488 - #ffffff
             568  488 - #0e0e0e
              84  504 - #464646
             188  504 - #ffffff
             256  504 - #000000
             276  504 - #000000
             292  504 - #000000
             400  504 - #000000
";
/// Recorded with `--record-colors`.
const PRESSED: &str = r"
             104   24 - #6f7881
             136   24 - #6f7881
             192   24 - #747c86
             208   24 - #6f7881
             224   24 - #747c86
             100   44 - #282d33
             496   76 - #fff8c5
             304   80 - #fff8c5
              96   84 - #cf222e
             108   84 - #fff8c5
             168   84 - #fff8c5
             180   84 - #fff8c5
              96   88 - #cf222e
             104   88 - #cf222e
             116   88 - #d02631
             152   88 - #8251df
             352   88 - #fff8c5
             448   88 - #fff8c5
              76   92 - #fff8c5
             156   92 - #fff8c5
             180   92 - #fff8c5
             592   92 - #ffffff
             244   96 - #fff8c5
             400   96 - #fff8c5
             112  112 - #8250df
             148  112 - #a17ce7
             164  132 - #8453e0
             204  132 - #282d33
              28  148 - #bbc1c8
             316  152 - #ffffff
             148  156 - #a17ce7
             168  156 - #8453e0
             192  156 - #8251df
             176  176 - #ffffff
             208  176 - #8453e0
             228  176 - #a17ce7
             308  176 - #5b5f63
             340  176 - #ffffff
              32  196 - #8d96a0
             500  212 - #ffffff
              52  264 - #f6f8fa
              96  264 - #8251df
             124  268 - #ffffff
              80  288 - #24292f
             144  288 - #24292f
             172  288 - #5b5f63
             196  288 - #ffffff
             592  312 - #ffffff
             420  324 - #ffffff
             592  444 - #ffffff
             432  492 - #0c0c0c
              32  496 - #000000
             116  496 - #272727
             148  496 - #525252
             168  496 - #000000
             184  496 - #ffffff
             248  496 - #525252
             288  496 - #525252
             312  496 - #000000
             404  496 - #525252
             456  496 - #000000
             472  496 - #1f1f1f
              40  500 - #010101
             592  592 - #ffffff
";
/// Recorded with `--record-colors`.
const MOVED: &str = r"
             592    4 - #ffffff
             120   24 - #707983
             164   24 - #9299a1
             216   24 - #707983
             104   44 - #6f7881
             148   44 - #717a83
             208   44 - #6f7881
             244   44 - #717a83
             424   64 - #ffffff
              52  108 - #f6f8fa
              96  108 - #cf222e
             104  108 - #cf222e
              96  112 - #cf222e
             104  112 - #cf222e
             152  112 - #8251df
             112  132 - #8251df
             148  132 - #a17ce7
             180  132 - #8453e0
              28  148 - #bbc1c8
             592  152 - #ffffff
             152  156 - #8250df
             148  176 - #a17ce7
             168  176 - #8453e0
             204  176 - #8453e0
             268  176 - #ffffff
             436  184 - #ffffff
              32  196 - #8d96a0
             348  196 - #ffffff
             208  200 - #8453e0
             228  200 - #a17ce7
             248  200 - #2d3137
             308  200 - #5b5f63
             240  276 - #fff8c5
             448  276 - #fff8c5
             512  276 - #fff8c5
              76  280 - #fff8c5
              68  284 - #fff8c5
              88  284 - #fff8c5
             104  284 - #fff8c5
             120  284 - #fff8c5
             132  284 - #fff8c5
             588  288 - #fff8c5
             292  292 - #fff8c5
             388  292 - #fff8c5
             144  304 - #24292f
             196  304 - #ffffff
              88  308 - #272c32
             128  308 - #272c32
             172  308 - #5b5f63
             592  368 - #ffffff
               4  388 - #ffffff
              40  484 - #000000
             148  488 - #333333
             212  488 - #010101
             264  488 - #000000
             328  488 - #333333
             392  488 - #ffffff
             464  488 - #ffffff
             488  488 - #050505
             564  488 - #000000
             512  492 - #0e0e0e
              28  504 - #000000
              56  504 - #ffffff
             168  504 - #353535
";
/// Recorded with `--record-colors`.
const DARK: &str = r"
             536    4 - #000000
              12   12 - #161b22
             104   24 - #8b939d
             164   24 - #6b737c
             216   24 - #89929c
             136   44 - #8b939d
             172   44 - #0d1117
             208   44 - #8b939d
             244   44 - #89919b
              20   80 - #161b22
              52  108 - #161b22
              96  108 - #ff7b72
             104  108 - #ff7b72
              96  112 - #ff7b72
             104  112 - #ff7b72
             152  112 - #d1a7fe
             112  132 - #d1a7fe
             148  132 - #a182c5
             196  132 - #0d1117
             452  136 - #0d1117
              28  148 - #474d57
             152  156 - #d2a8ff
             148  176 - #a182c5
             168  176 - #cfa6fb
             204  176 - #cea5fa
             268  176 - #0d1117
              32  196 - #6d7580
             348  196 - #0d1117
             208  200 - #cfa6fb
             228  200 - #a182c5
             248  200 - #dde4ea
             308  200 - #b0b6bc
              12  256 - #161b22
             264  276 - #3b2e00
             508  276 - #3b2e00
              68  284 - #3b2e00
              88  284 - #3b2e00
             104  284 - #3b2e00
             120  284 - #3b2e00
             132  284 - #3b2e00
             336  292 - #3b2e00
             432  292 - #3b2e00
             588  292 - #3b2e00
             144  304 - #e6edf3
             196  304 - #0d1117
              88  308 - #e3eaf0
             100  308 - #e2e9ef
             128  308 - #e3eaf0
             172  308 - #b0b6bc
              12  316 - #161b22
              12  384 - #161b22
             560  444 - #000000
             164  492 - #d9d9d9
             416  492 - #000000
              28  496 - #ffffff
              44  496 - #adadad
              76  496 - #ffffff
             124  496 - #cccccc
             128  496 - #ffffff
             176  496 - #fafafa
             192  496 - #adadad
             212  496 - #ffffff
             216  496 - #adadad
             592  592 - #000000
";
/// Recorded with `--record-colors`.
const CLEARED: &str = r"
             404    4 - #ffffff
             592    4 - #ffffff
              96   24 - #707983
             140   24 - #9299a1
             192   24 - #707983
              80   44 - #6f7881
             124   44 - #717a83
             168   44 - #747c86
             184   44 - #6f7881
             200   44 - #747c86
             220   44 - #717a83
              72   68 - #ffffff
              72  108 - #cf222e
              80  108 - #cf222e
              72  112 - #cf222e
              80  112 - #cf222e
             128  112 - #8251df
              88  132 - #8251df
             124  132 - #a17ce7
             156  132 - #8453e0
             476  144 - #ffffff
              28  148 - #bbc1c8
             128  156 - #8250df
             124  176 - #a17ce7
             144  176 - #8453e0
             168  176 - #8251df
             180  176 - #8453e0
             244  176 - #ffffff
             292  176 - #ffffff
              32  196 - #8d96a0
             260  196 - #ffffff
             324  196 - #ffffff
             184  200 - #8453e0
             204  200 - #a17ce7
             224  200 - #2d3137
             284  200 - #5b5f63
             592  252 - #ffffff
             100  284 - #ffffff
              72  288 - #8251df
             120  304 - #24292f
              56  308 - #24292f
              64  308 - #272c32
              76  308 - #282d33
             108  308 - #282d33
             148  308 - #5b5f63
             436  320 - #ffffff
             292  344 - #ffffff
             592  380 - #ffffff
              28  484 - #000000
             128  484 - #000000
             252  484 - #000000
             348  484 - #000000
             464  484 - #010101
              80  488 - #333333
             176  488 - #000000
             228  488 - #343434
             296  488 - #191919
             332  488 - #2b2b2b
             364  488 - #ffffff
             404  488 - #ffffff
             500  488 - #000000
             520  488 - #ffffff
              36  504 - #000000
             592  592 - #ffffff
";
/// Recorded with `--record-colors`.
const ROOM: &str = r"
             592    4 - #ffffff
             120   24 - #707983
             164   24 - #9299a1
             216   24 - #707983
             104   44 - #6f7881
             148   44 - #717a83
             192   44 - #747c86
             208   44 - #6f7881
             224   44 - #747c86
             244   44 - #717a83
             424   64 - #ffffff
              96  108 - #cf222e
             104  108 - #cf222e
              96  112 - #cf222e
             104  112 - #cf222e
             152  112 - #8250df
             112  132 - #8251df
             148  132 - #a17ce7
             180  132 - #8453e0
             544  136 - #ffffff
              28  148 - #bbc1c8
             152  156 - #8250df
             148  176 - #a17ce7
             168  176 - #8453e0
             192  176 - #8251df
             204  176 - #8453e0
             268  176 - #ffffff
             316  176 - #ffffff
              32  196 - #8d96a0
             348  196 - #ffffff
             208  200 - #8453e0
             228  200 - #a17ce7
             248  200 - #2d3137
             308  200 - #5b5f63
             592  268 - #ffffff
             124  284 - #ffffff
              96  288 - #8250df
              96  304 - #24292f
              80  308 - #24292f
              88  308 - #272c32
             100  308 - #282d33
             128  308 - #272c32
             144  308 - #252a30
             172  308 - #5b5f63
             196  308 - #ffffff
             432  320 - #ffffff
             312  356 - #ffffff
             536  372 - #ffffff
              28  484 - #000000
              84  484 - #343434
             136  484 - #000000
             216  484 - #080808
             284  484 - #000000
             328  484 - #010101
             400  484 - #000000
              56  488 - #ffffff
              72  488 - #000000
             248  488 - #ffffff
             284  488 - #000000
             444  488 - #000000
             496  488 - #ffffff
             544  488 - #ffffff
              36  504 - #383838
             176  592 - #ffffff
";
