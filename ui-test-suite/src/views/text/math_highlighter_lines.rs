use std::ops::Range;

use anyhow::{Result, ensure};
use hilen::{
    dispatch::from_main,
    refs::Weak,
    ui::{
        CodeHighlighter, Color, DynamicColor, Font, Label, MarkdownStyle, MarkdownView, Setup, TextAlignment,
        Theme, ThemeMode, UIColor, VerticalAlignment, ViewData, ViewFrame, ViewSubviews, ViewTest, view,
    },
    ui_test::{check_colors, set_record_probe_count},
};

const BACKGROUND: DynamicColor = DynamicColor::new(Color::hex("#ffffff"), Color::hex("#14171c"));

const LEFT: f32 = 16.0;
const WIDTH: f32 = 608.0;
const ROW: f32 = 18.0;
const CODE_SIZE: f32 = 13.0;

const LINES_TOP: f32 = 84.0;
const MARKDOWN_TOP: f32 = 212.0;

/// A file of Math, the language the engine reads itself. The lines hold
/// every kind that gets a color, and names that get none: the parameters.
const CODE: [&str; 5] = [
    "// The area of a rectangle.",
    "fn area(width: Real, height: Real) -> Real {",
    "    width * height * 1.5e-7",
    "}",
    "fn main() { print(area(3, 4)); }",
];

/// How many pieces of each line of `CODE` get a color.
const RUNS: [usize; 5] = [1, 5, 1, 0, 6];

const LIGHT_STATUS: &str = r"light theme. `fn` is a keyword, a name after it or before a bracket is a function,
`Real` is a type. The comment and the numbers have their colors, a parameter has none.";
const DARK_STATUS: &str = r"dark theme. The same picture in the dark colors of the style,
no label got new color runs.";

type Runs = Vec<(Range<usize>, UIColor)>;

/// Lines of Math, each in its own label, colored by `CodeHighlighter`
/// through the name of a file. Under them the same code as a block of a
/// `MarkdownView` named `math`, for the same colors.
#[view]
struct MathHighlighterLines {
    lines: Vec<Weak<Label>>,

    #[init]
    status:           Label,
    lines_caption:    Label,
    markdown_caption: Label,
    markdown:         MarkdownView,
}

impl MathHighlighterLines {
    fn caption(label: Weak<Label>, text: &str, y: f32) {
        label.set_text_size(13).set_alignment(TextAlignment::Left);
        label.set_text(text);
        label.set_text_color(MarkdownStyle::DEFAULT.dim_text);
        label.set_frame((LEFT, y, WIDTH, ROW));
    }

    /// 1 line of code in its own label, the way a table cell shows it.
    fn code(self: Weak<Self>, text: &str, runs: Runs, y: f32) -> Weak<Label> {
        let label = self.add_view::<Label>();
        label.set_text_size(CODE_SIZE).set_alignment(TextAlignment::Left);
        label.set_font(Font::mono());
        label.set_text(text);
        label.set_text_color(MarkdownStyle::DEFAULT.text);
        label.set_color(MarkdownStyle::DEFAULT.code_background);
        label.set_color_runs(runs);
        label.set_frame((LEFT, y, WIDTH, ROW));
        label
    }

    fn code_lines(self: Weak<Self>) -> Vec<Weak<Label>> {
        let mut math = CodeHighlighter::for_file("examples/area.math").expect("Math has no highlighter");
        let mut y = LINES_TOP;
        let mut labels = vec![];
        for line in CODE {
            labels.push(self.code(line, math.color_runs(line), y));
            y += ROW;
        }
        labels
    }

    fn show_markdown(self: Weak<Self>) {
        self.markdown.set_text(&format!("```math\n{}\n```\n", CODE.join("\n")));
        let height = self.markdown.height_for_width(WIDTH);
        self.markdown.set_frame((LEFT, MARKDOWN_TOP, WIDTH, height));
    }
}

impl Setup for MathHighlighterLines {
    fn setup(mut self: Weak<Self>) {
        self.set_color(BACKGROUND);

        self.status
            .set_multiline(true)
            .set_text_size(13)
            .set_alignment(TextAlignment::Left)
            .set_vertical_alignment(VerticalAlignment::Top);
        self.status.set_text(LIGHT_STATUS);
        self.status.set_text_color(MarkdownStyle::DEFAULT.text);
        self.status.set_frame((LEFT, 10.0, WIDTH, 44.0));

        Self::caption(
            self.lines_caption,
            "a file of Math, 1 label per line, the language comes from the file name",
            LINES_TOP - 22.0,
        );
        Self::caption(
            self.markdown_caption,
            "the same code as a block of MarkdownView named math, the same colors",
            MARKDOWN_TOP - 22.0,
        );

        self.lines = self.code_lines();
        self.show_markdown();
    }
}

impl ViewTest for MathHighlighterLines {
    fn canvas() -> (u32, u32) {
        (640, 360)
    }

    fn perform_test(view: Weak<Self>) -> Result<()> {
        // The picture is small text, the default leaves most lines unpinned.
        set_record_probe_count(120);
        from_main(|| Theme::set_mode(ThemeMode::Light));

        let runs_of =
            move || -> Vec<usize> { view.lines.iter().map(|label| label.color_runs_len()).collect() };
        let light = from_main(runs_of);
        ensure!(
            light == RUNS,
            "the lines have {light:?} colored pieces, not {RUNS:?}"
        );
        check_colors(CHECK_1)?;

        // The runs are pairs of the style, a theme switch needs no new call.
        from_main(move || {
            Theme::set_mode(ThemeMode::Dark);
            view.status.set_text(DARK_STATUS);
        });
        let dark = from_main(runs_of);
        ensure!(dark == light, "the theme switch changed the runs");
        check_colors(CHECK_2)?;

        from_main(|| Theme::set_mode(ThemeMode::System));
        Ok(())
    }
}

const CHECK_1: &str = r"
             632    4 - #ffffff
             428   16 - #1a1d24
              36   20 - #46484e
              60   20 - #ffffff
              80   20 - #67696e
              84   20 - #35383e
              88   20 - #1a1d24
             128   20 - #65676c
             168   20 - #ffffff
             232   20 - #ffffff
             320   20 - #ffffff
             404   20 - #1a1d24
             428   20 - #1a1d24
             436   20 - #1a1d24
             452   20 - #ffffff
             468   20 - #21242b
             472   20 - #1e2128
             352   28 - #ffffff
             268   32 - #1a1d24
             308   32 - #1a1d24
             360   32 - #1a1d24
             420   32 - #1a1d24
             520   32 - #e8e8e9
              96   36 - #ffffff
             208   68 - #7a808c
             384   68 - #707684
              44   72 - #8e949e
              72   72 - #828894
             156   72 - #6b7280
             184   72 - #6b7280
             188   72 - #7c838f
             204   72 - #8b909b
             212   72 - #9a9fa8
             240   72 - #6c7380
             296   72 - #6b7280
             304   72 - #9da2ab
             336   72 - #ffffff
             356   72 - #a8acb4
             364   72 - #a7abb3
             384   72 - #707684
             420   72 - #868c97
             156   76 - #707684
             600   88 - #eef1f5
              64   96 - #9399a4
             136   96 - #8d939e
             116  108 - #5f6268
             176  108 - #147793
             228  108 - #30333a
             356  108 - #529aae
             116  112 - #5f6268
             160  112 - #24809a
             176  112 - #147793
             208  112 - #2f3238
             228  112 - #30333a
             340  112 - #24809a
             356  112 - #529aae
              76  124 - #eef1f5
               4  128 - #ffffff
             200  128 - #c5814d
              96  132 - #5e6167
             100  132 - #1c1f26
             200  132 - #c5814d
             456  132 - #eef1f5
             528  140 - #eef1f5
             212  164 - #eef1f5
             240  164 - #c88859
             244  164 - #eef1f5
              56  168 - #0969da
              80  168 - #0969da
              84  168 - #629ee4
             136  168 - #5596e3
             384  168 - #eef1f5
             632  172 - #ffffff
             568  192 - #ffffff
             156  196 - #797f8c
             232  196 - #6b7280
             328  196 - #979ca6
             500  196 - #ffffff
              92  200 - #ffffff
             108  200 - #6b7280
             128  200 - #ffffff
             156  200 - #797f8c
             168  200 - #ffffff
             232  200 - #6b7280
             256  200 - #a9adb5
             268  200 - #7e8490
             436  200 - #ffffff
             132  232 - #acb1ba
             156  232 - #eef1f5
             200  232 - #8d939f
             220  232 - #eef1f5
             240  232 - #eef1f5
             380  232 - #eef1f5
             132  248 - #1b1e25
             148  248 - #eef1f5
             196  248 - #127692
             264  248 - #5d6066
               4  252 - #ffffff
             240  252 - #44474e
             312  252 - #3b8da4
             476  256 - #eef1f5
             544  256 - #eef1f5
             108  260 - #eef1f5
             164  260 - #eef1f5
             632  260 - #ffffff
             184  264 - #1a1d24
             416  284 - #eef1f5
              88  300 - #5f9ce4
             156  300 - #eef1f5
             176  300 - #2177dd
             204  300 - #0a6ada
             208  300 - #4b90e2
             232  300 - #1a1d24
             552  340 - #ffffff
               4  352 - #ffffff
             124  352 - #ffffff
             284  352 - #ffffff
             360  352 - #ffffff
             472  352 - #ffffff
             632  352 - #ffffff
            ";

const CHECK_2: &str = r"
             320    4 - #14171c
             412    4 - #14171c
             484    4 - #14171c
             632    4 - #14171c
             556    8 - #14171c
              52   16 - #d1d4d9
              68   20 - #14171c
              80   20 - #e4e7ec
              84   20 - #e9ecf1
              88   20 - #b8bbc0
             112   20 - #acafb4
             148   20 - #a7aaaf
             152   20 - #dadde2
             172   20 - #acafb4
             208   20 - #eceff4
              64   28 - #14171c
             104   32 - #eceff4
             168   32 - #b4b7bc
             172   32 - #e7eaef
             208   68 - #8d95a3
             384   68 - #969fad
              44   72 - #7a828e
              72   72 - #858d9a
             156   72 - #9aa3b2
             184   72 - #9aa3b2
             188   72 - #8a93a0
             204   72 - #7d8592
             212   72 - #6f7782
             240   72 - #99a2b1
             284   72 - #14171c
             296   72 - #9aa3b2
             304   72 - #6c737f
             336   72 - #14171c
             356   72 - #636974
             364   72 - #646a75
             384   72 - #969fad
             420   72 - #818996
             156   76 - #969fad
             540   80 - #14171c
             632   92 - #14171c
              64   96 - #5b6370
             136   96 - #606876
             220   96 - #10141a
             116  108 - #a4a7ad
             176  108 - #54b2bd
             228  108 - #d5d8dd
             356  108 - #41858f
             116  112 - #a4a7ad
             160  112 - #4fa6b1
             176  112 - #54b2bd
             208  112 - #d6d9df
             228  112 - #d5d8dd
             340  112 - #4fa6b1
             356  112 - #41858f
              76  124 - #0f1319
              88  124 - #0f1319
             224  124 - #0f1319
               4  128 - #14171c
             200  128 - #997350
              96  132 - #a5a8ae
             100  132 - #eaedf2
             200  132 - #997350
             456  132 - #0f1319
              96  164 - #0f1319
             212  164 - #0f1319
             240  164 - #906c4c
             244  164 - #0f1319
              56  168 - #61afef
              80  168 - #61afef
              84  168 - #41729c
             136  168 - #467ba8
             520  168 - #0f1319
             608  176 - #14171c
             156  196 - #8d96a4
             232  196 - #9aa3b2
             328  196 - #727985
              92  200 - #14171c
             108  200 - #9aa3b2
             128  200 - #14171c
             156  200 - #8d96a4
             168  200 - #14171c
             232  200 - #9aa3b2
             256  200 - #626873
             268  200 - #89919f
             428  200 - #14171c
             436  200 - #14171c
             132  232 - #464d58
             156  232 - #0f1319
             200  232 - #5f6875
             220  232 - #0f1319
             240  232 - #0f1319
             380  232 - #0f1319
             248  244 - #0f1319
             132  248 - #ebeef3
             148  248 - #0f1319
             196  248 - #55b3bf
             264  248 - #a6a9ae
               4  252 - #14171c
             240  252 - #c0c3c8
             312  252 - #4895a0
             476  252 - #0f1319
             108  260 - #0f1319
             164  260 - #0f1319
             184  264 - #eceff4
             540  264 - #0f1319
             628  264 - #14171c
             416  284 - #0f1319
              88  300 - #42749e
             156  300 - #0f1319
             176  300 - #589ed8
             204  300 - #61aeee
             208  300 - #4982b1
             232  300 - #eceff4
             552  344 - #14171c
               4  352 - #14171c
             124  352 - #14171c
             284  352 - #14171c
             360  352 - #14171c
             472  352 - #14171c
             632  352 - #14171c
            ";
