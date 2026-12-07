use anyhow::{Result, ensure};
use hilen::{
    dispatch::{from_main, wait_for_next_frame},
    refs::Weak,
    ui::{
        CodeEditor, CodePos, Color, Container, DynamicColor, GutterIcon, Hover, Label, Setup, Tooltip,
        UIColor, ViewData, ViewFrame, ViewTest, WHITE, view,
    },
    ui_test::{check_colors, inject_touches, set_record_probe_count, wait_for_tooltip},
};

use super::common::{SCAD, color_all, screen_point, status_style};

const GREEN: UIColor = UIColor::Dynamic(DynamicColor::new(Color::hex("#208a3c"), Color::hex("#57965c")));
const POINTER: Color = Color::hex("#e5484d");
const POINTER_SIZE: f32 = 8.0;

/// The line with `module plate() {`.
const MODULE_LINE: usize = 3;
/// The line with the `}` of `difference`, 5 bytes long. The pointer
/// leaves the icon to the empty room right of it, where its red square
/// covers no code of the short line below.
const BRACE_LINE: usize = 8;
const BRACE_END: usize = 5;
/// How far right of the end of that line the pointer goes.
const BESIDE: f32 = 60.0;

/// The pointer over an icon in the gutter of a code editor. The icon gets
/// a gray ground under the pointer, its tooltip after a rest, a darker
/// ground while it is pressed, and loses the ground when the pointer
/// leaves. The red square is where the test put the pointer, under the
/// row so it covers no part of the icon.
#[view]
struct CodeEditorGutterIconHover {
    pressed: Vec<usize>,

    #[init]
    editor:  CodeEditor,
    status:  Label,
    pointer: Container,
}

impl Setup for CodeEditorGutterIconHover {
    fn setup(mut self: Weak<Self>) {
        self.set_color(WHITE);
        self.editor.place().t(10).lr(10).h(380);
        self.editor.set_text(SCAD);
        color_all(self.editor);
        self.editor
            .set_gutter_icon(MODULE_LINE, GutterIcon::new("play.svg", GREEN, "Run plate"));
        self.editor.gutter_icon_pressed.val(move |line| self.pressed.push(line));

        status_style(self.status);
        self.status.place().t(400).lr(10).b(10);
        self.pointer.set_color(POINTER);
        self.pointer.set_hidden(true);
    }
}

/// Sends 1 event of the pointer at a point of the window, `m` for a move
/// with no button down, and puts the red square under that point.
fn pointer(view: Weak<CodeEditorGutterIconHover>, at: (f32, f32), event: &str) {
    from_main(move || {
        view.pointer.set_hidden(false);
        view.pointer.set_frame((
            at.0 - POINTER_SIZE / 2.0,
            at.1 + POINTER_SIZE * 2.0,
            POINTER_SIZE,
            POINTER_SIZE,
        ));
    });
    inject_touches(format!("{} {} {event}", at.0, at.1));
    wait_for_next_frame();
}

fn say(view: Weak<CodeEditorGutterIconHover>, text: &'static str) {
    from_main(move || {
        view.status.set_text(text);
    });
    wait_for_next_frame();
}

impl ViewTest for CodeEditorGutterIconHover {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        set_record_probe_count(64);
        from_main(Hover::clear);
        let (on_icon, beside) = from_main(move || {
            let point = view.editor.gutter_icon_point(MODULE_LINE).expect("the line has no icon");
            let frame = view.editor.absolute_frame();
            let end = screen_point(view.editor, CodePos::new(BRACE_LINE, BRACE_END));
            (
                (frame.x() + point.x, frame.y() + point.y),
                (end.0 + BESIDE, end.1),
            )
        });

        pointer(view, on_icon, "m");
        ensure!(
            from_main(|| Tooltip::shown().is_null()),
            "the tooltip showed at once"
        );
        say(
            view,
            "the pointer is on the green icon of line 4, the icon is on a gray ground",
        );
        check_colors(HOVERED)?;

        wait_for_tooltip();
        ensure!(
            from_main(|| Tooltip::shown().is_ok()),
            "no tooltip after a rest on the icon"
        );
        say(view, "the pointer rested on the icon, the tooltip says Run plate");
        check_colors(TOOLTIP)?;

        pointer(view, on_icon, "b");
        ensure!(
            from_main(|| Tooltip::shown().is_null()),
            "the tooltip stayed over a press"
        );
        say(
            view,
            "the icon is pressed, its ground is darker, the tooltip is gone",
        );
        check_colors(HELD)?;

        pointer(view, on_icon, "e");
        let pressed = from_main(move || view.pressed.clone());
        ensure!(pressed == [MODULE_LINE], "the pressed lines are {pressed:?}");

        pointer(view, beside, "m");
        say(
            view,
            "the press told line 4 once, the pointer left to the right of line 9, the icon has no ground",
        );
        check_colors(LEFT)?;

        Ok(())
    }
}

/// Recorded with `--record-colors`.
const HOVERED: &str = r"
             592    4 - #ffffff
             408   16 - #ffffff
             104   24 - #6f7881
             136   24 - #6f7881
             192   24 - #747c86
             208   24 - #6f7881
             224   24 - #747c86
             100   44 - #282d33
              48   76 - #e4e8ec
              64   80 - #e4e8ec
              44   84 - #e4e8ec
              96   84 - #cf222e
              52   88 - #e4e8ec
              96   88 - #cf232f
             104   88 - #cf222e
             116   88 - #d02632
             152   88 - #8251df
              64   92 - #e4e8ec
              44   96 - #e4e8ec
              56   96 - #e4e8ec
              52  104 - #e5484d
              56  104 - #e5484d
              52  108 - #e5484d
              56  108 - #e5484d
             112  112 - #8250df
             148  112 - #a17ce7
             196  112 - #ffffff
             164  132 - #8453e0
             204  132 - #282d33
              28  148 - #bbc1c8
             148  156 - #a17ce7
             168  156 - #8453e0
             192  156 - #8251df
             344  172 - #ffffff
             208  176 - #8453e0
             228  176 - #a17ce7
             308  176 - #5b5f63
              32  196 - #8d96a0
             512  196 - #ffffff
              96  264 - #8251df
             124  268 - #ffffff
              96  284 - #24292f
              80  288 - #24292f
             144  288 - #24292f
             172  288 - #5b5f63
             196  288 - #ffffff
             400  336 - #ffffff
             592  384 - #ffffff
              28  492 - #000000
              44  496 - #525252
              76  496 - #000000
              92  496 - #525252
             108  496 - #000000
             156  496 - #000000
             172  496 - #000000
             216  496 - #383838
             260  496 - #1d1d1d
             288  496 - #525252
             332  496 - #525252
             428  496 - #ffffff
             464  496 - #ffffff
             480  496 - #000000
             504  496 - #ffffff
             592  592 - #ffffff
";
/// Recorded with `--record-colors`.
const TOOLTIP: &str = r"
             420    4 - #ffffff
             104   24 - #6f7881
             136   24 - #6f7881
             192   24 - #747c86
             208   24 - #6f7881
             224   24 - #747c86
             100   44 - #282d33
              60   76 - #e4e8ec
              96   84 - #cf222e
              52   88 - #e4e8ec
              96   88 - #cf232f
             104   88 - #cf222e
             116   88 - #d02632
             164   88 - #8453e0
             592   92 - #ffffff
              52  104 - #e5484d
              56  104 - #e5484d
              52  108 - #e5484d
              56  108 - #e3474c
              80  108 - #333338
             124  108 - #333338
             148  112 - #a17ce7
             196  112 - #ffffff
              68  116 - #333338
              88  116 - #bdbdbe
             108  116 - #c3c3c4
             140  120 - #dadada
             124  124 - #333338
             140  124 - #dadada
              64  128 - #c4c6c7
              92  128 - #333338
              68  132 - #c5c5c5
             164  132 - #8453e0
             204  132 - #282d33
             104  136 - #e1e1e1
             120  136 - #e1e1e1
             136  136 - #e6e6e6
              28  148 - #bbc1c8
             148  156 - #a17ce7
             192  156 - #8251df
             344  172 - #ffffff
             208  176 - #8453e0
             228  176 - #a17ce7
             308  176 - #5b5f63
              32  196 - #8d96a0
             108  264 - #8453e0
             144  284 - #24292f
              88  288 - #272c32
             168  288 - #252a30
             196  288 - #ffffff
             420  324 - #ffffff
             592  336 - #ffffff
              28  492 - #000000
             292  492 - #050505
              44  496 - #525252
              72  496 - #000000
              92  496 - #525252
             116  496 - #525252
             132  496 - #ffffff
             196  496 - #525252
             220  496 - #ffffff
             256  496 - #000000
             408  496 - #050505
             592  592 - #ffffff
";
/// Recorded with `--record-colors`.
const HELD: &str = r"
             412    4 - #ffffff
             592    4 - #ffffff
             104   24 - #6f7881
             136   24 - #6f7881
             192   24 - #747c86
             208   24 - #6f7881
             224   24 - #747c86
             100   44 - #282d33
              48   76 - #d0d7de
              56   80 - #d0d7de
              60   80 - #d0d7de
              64   80 - #d0d7de
              44   84 - #d0d7de
              96   84 - #cf222e
              52   88 - #d0d7de
              64   88 - #d0d7de
              96   88 - #cf232f
             104   88 - #cf222e
             116   88 - #d02632
             152   88 - #8251df
              60   92 - #d0d7de
              48   96 - #d0d7de
              56   96 - #d0d7de
              52  104 - #e5484d
              56  104 - #e5484d
              52  108 - #e5484d
              56  108 - #e5484d
             112  112 - #8250df
             148  112 - #a17ce7
             196  112 - #ffffff
             164  132 - #8453e0
             204  132 - #282d33
             508  144 - #ffffff
              28  148 - #bbc1c8
             148  156 - #a17ce7
             192  156 - #8251df
             344  172 - #ffffff
             208  176 - #8453e0
             228  176 - #a17ce7
             308  176 - #5b5f63
              32  196 - #8d96a0
              96  264 - #8251df
             124  268 - #ffffff
             592  284 - #ffffff
              80  288 - #24292f
             144  288 - #24292f
             172  288 - #5b5f63
             196  288 - #ffffff
             424  324 - #ffffff
              28  492 - #000000
             316  492 - #000000
              44  496 - #525252
              80  496 - #333333
              88  496 - #000000
             172  496 - #383838
             232  496 - #ffffff
             288  496 - #ffffff
             328  496 - #525252
             348  496 - #000000
             376  496 - #ffffff
             408  496 - #000000
             432  496 - #525252
             104  500 - #010101
             592  592 - #ffffff
";
/// Recorded with `--record-colors`.
const LEFT: &str = r"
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
              96   88 - #cf232f
             104   88 - #cf222e
             116   88 - #d02632
             152   88 - #8251df
             180   88 - #ffffff
             196  108 - #ffffff
             112  112 - #8250df
             148  112 - #a17ce7
             168  112 - #8453e0
             588  128 - #ffffff
             164  132 - #8453e0
             204  132 - #282d33
              28  148 - #bbc1c8
             444  148 - #ffffff
             148  156 - #a17ce7
             168  156 - #8453e0
             192  156 - #8251df
             344  172 - #ffffff
             208  176 - #8453e0
             228  176 - #a17ce7
             308  176 - #5b5f63
              32  196 - #8d96a0
             172  216 - #e5484d
             176  216 - #e5484d
             172  220 - #e5484d
             176  220 - #e5484d
             544  244 - #ffffff
              96  264 - #8251df
             108  264 - #8453e0
              96  284 - #24292f
              80  288 - #24292f
             128  288 - #272c32
             144  288 - #24292f
             172  288 - #5b5f63
             196  288 - #ffffff
             396  316 - #ffffff
             592  364 - #ffffff
              28  484 - #000000
             128  484 - #050505
             136  484 - #000000
             392  484 - #000000
             120  488 - #000000
             148  488 - #ffffff
             200  488 - #ffffff
             232  488 - #ffffff
             300  488 - #ffffff
             348  488 - #191919
             364  488 - #1a1a1a
             388  488 - #000000
             432  488 - #191919
             512  488 - #343434
             560  488 - #000000
              56  504 - #000000
               4  592 - #ffffff
";
