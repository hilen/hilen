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
/// every kind that gets a color, and names that get none: a parameter, a
/// local and a field. No keyword starts a function or a struct.
const CODE: [&str; 5] = [
    "// The area of a circle.",
    "let TAU = 2 * 3.14159;",
    "area(radius: R) -> R { TAU / 2 * radius^2 }",
    "Point { x: R, y: R }",
    "main { let z = 4i; if z.r < 1.5e-7 { print(area(3)); } }",
];

/// How many pieces of each line of `CODE` get a color.
const RUNS: [usize; 5] = [1, 4, 6, 3, 8];

const LIGHT_STATUS: &str = r"light theme. `let` and `if` are keywords, `area`, `main` and `print` functions, `R` and `Point`
types, `TAU` a constant. The comment and the numbers have their colors, a parameter has none.";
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
             576    4 - #ffffff
             632    4 - #ffffff
              36   20 - #46484e
              60   20 - #ffffff
              80   20 - #67696e
              84   20 - #35383e
              88   20 - #1a1d24
             140   20 - #ffffff
             184   20 - #ffffff
             232   20 - #21242b
             264   20 - #1a1d24
             308   20 - #5b5d62
             360   20 - #ffffff
             364   20 - #1a1d24
             376   20 - #21242b
             400   20 - #ffffff
             412   20 - #ffffff
             428   20 - #65676c
             484   20 - #1a1d24
             488   20 - #4c4f54
             508   20 - #ffffff
             524   28 - #ffffff
              76   32 - #727478
              92   32 - #ffffff
             312   32 - #ffffff
             392   32 - #1a1d24
              36   36 - #ffffff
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
             284   72 - #ffffff
             296   72 - #6b7280
             304   72 - #9da2ab
             336   72 - #ffffff
             356   72 - #a8acb4
             364   72 - #a7abb3
             384   72 - #707684
             420   72 - #868c97
             156   76 - #707684
             488   80 - #ffffff
             596   80 - #ffffff
             200   92 - #a0a5af
              64   96 - #9399a4
             136   96 - #8d939e
             176   96 - #6f7583
              36  108 - #9871e3
              80  108 - #bf7034
              36  112 - #9871e3
              44  112 - #8d60e1
             176  112 - #bc692a
             228  128 - #b45309
             524  128 - #eef1f5
             108  132 - #30333a
             292  132 - #61646a
             460  132 - #eef1f5
              44  148 - #eef1f5
             632  156 - #ffffff
             136  164 - #20232a
             404  164 - #eef1f5
             572  164 - #eef1f5
             184  168 - #8251df
             340  168 - #0a6ada
               4  196 - #ffffff
             156  196 - #797f8c
             232  196 - #6b7280
             328  196 - #979ca6
              92  200 - #ffffff
             108  200 - #6b7280
             128  200 - #ffffff
             156  200 - #797f8c
             168  200 - #ffffff
             232  200 - #6b7280
             256  200 - #a9adb5
             268  200 - #7e8490
             436  200 - #ffffff
             532  208 - #ffffff
              92  232 - #eef1f5
             132  232 - #acb1ba
             156  232 - #eef1f5
             196  232 - #eef1f5
             208  232 - #9197a2
             220  232 - #eef1f5
             380  236 - #eef1f5
             192  244 - #eef1f5
              76  248 - #a381e6
             140  252 - #c07338
             312  252 - #eef1f5
             600  252 - #eef1f5
               4  264 - #ffffff
             124  264 - #1f2229
             436  264 - #eef1f5
              76  280 - #4391a8
              92  280 - #0e7490
             192  280 - #217f99
             500  280 - #eef1f5
              92  284 - #0e7490
              64  300 - #2278dd
             116  300 - #9b75e4
             124  300 - #9167e2
             164  300 - #d3d6da
             184  300 - #eef1f5
             280  300 - #bc692a
             348  300 - #277bdd
             384  300 - #eef1f5
             588  312 - #eef1f5
             488  336 - #ffffff
               4  352 - #ffffff
              92  352 - #ffffff
             224  352 - #ffffff
             316  352 - #ffffff
             432  352 - #ffffff
             544  352 - #ffffff
             632  352 - #ffffff
            ";

const CHECK_2: &str = r"
             320    4 - #14171c
             408    4 - #14171c
             476    4 - #14171c
             560    4 - #14171c
             632    4 - #14171c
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
              56   28 - #14171c
              64   28 - #14171c
              72   28 - #14171c
              88   28 - #14171c
             104   32 - #eceff4
             168   32 - #b4b7bc
             172   32 - #e7eaef
             596   52 - #14171c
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
             244   72 - #14171c
             284   72 - #14171c
             296   72 - #9aa3b2
             304   72 - #6c737f
             336   72 - #14171c
             356   72 - #636974
             364   72 - #646a75
             384   72 - #969fad
             420   72 - #818996
             536   72 - #14171c
             156   76 - #969fad
             200   92 - #505864
              64   96 - #5b6370
             136   96 - #606876
             176   96 - #798393
             476   96 - #0f1319
             632  100 - #14171c
              36  108 - #a163b5
              80  108 - #ad8158
              36  112 - #a163b5
              44  112 - #b46eca
             176  112 - #b6875b
             572  120 - #0f1319
             228  128 - #d19a66
              96  132 - #12161c
             108  132 - #d5d8dd
             292  132 - #a2a6ab
              44  148 - #0f1319
             504  152 - #0f1319
             136  164 - #e6e9ee
             404  164 - #0f1319
             184  168 - #c578dc
             340  168 - #61aeee
             584  180 - #14171c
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
               4  216 - #14171c
             524  224 - #0f1319
              92  232 - #0f1319
             132  232 - #464d58
             156  232 - #0f1319
             196  232 - #0f1319
             208  232 - #5c6572
             220  232 - #0f1319
             376  236 - #0f1319
             192  244 - #0f1319
              76  248 - #8e59a1
             140  252 - #aa7f57
             312  252 - #0f1319
             632  260 - #14171c
             124  264 - #e7eaef
             440  264 - #0f1319
               4  280 - #14171c
              76  280 - #45909a
              80  280 - #0f1319
              88  280 - #0f1319
              92  280 - #56b6c2
             192  280 - #50a8b3
              92  284 - #56b6c2
             564  284 - #0f1319
             496  296 - #0f1319
              64  300 - #589ed8
             116  300 - #9c61b0
             124  300 - #ac6ac1
             164  300 - #2c2f35
             184  300 - #0f1319
             280  300 - #b6875b
             348  300 - #569bd3
             384  300 - #0f1319
               4  352 - #14171c
              92  352 - #14171c
             232  352 - #14171c
             316  352 - #14171c
             440  352 - #14171c
             552  352 - #14171c
             632  352 - #14171c
            ";
