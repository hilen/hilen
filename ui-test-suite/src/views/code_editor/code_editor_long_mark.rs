use anyhow::{Result, ensure};
use hilen::{
    dispatch::{from_main, wait_for_next_frame},
    refs::Weak,
    ui::{CodeEditor, CodePos, Label, MarkKind, Point, Setup, ViewData, ViewFrame, ViewTest, WHITE, view},
    ui_test::{check_colors, inject_touches, set_record_probe_count},
};

use super::common::{SCAD, color_all, status_style};
use crate::text_points::click;

/// The line with `size = [40, 30, 10];`, its note has 2 lines.
const SIZE_LINE: usize = 1;
/// The line with `cylinder(h = 12, r = 5);`, deep in, with little room
/// after its code in a narrow editor.
const CYLINDER_LINE: usize = 7;
/// The line with `plate();`, its error is longer than the editor is wide.
const CALL_LINE: usize = 11;
const ERROR: &str = r"unknown module `plate`, no file of the project and no library defines a module with this name. Write the module or include the file that has it";

/// A mark whose message does not fit in 1 row after its code stands under
/// the code, from the indent of its line, wrapped at the right edge, and
/// its line grows by a row for each line of the message. A message with a
/// line break of its own stands under the code too, the break stays. The
/// rows of a message hold no code, a press on them puts the cursor on its
/// line. A narrower editor wraps the message into more rows.
#[view]
struct CodeEditorLongMark {
    #[init]
    status: Label,
    editor: CodeEditor,
}

impl Setup for CodeEditorLongMark {
    fn setup(self: Weak<Self>) {
        self.set_color(WHITE);
        status_style(self.status);
        self.status.place().t(10).lr(10).h(80);
        self.editor.set_frame((10.0, 100.0, 580.0, 490.0));
        self.editor.set_text(SCAD);
        color_all(self.editor);
        self.editor
            .set_mark_kind(SIZE_LINE, MarkKind::Note, "used in 2 places\nline 6 reads it");
        self.editor.set_mark_kind(CALL_LINE, MarkKind::Error, ERROR);
    }
}

/// The rows a line takes: from the middle of its first row to the middle
/// of the first row of the next line.
fn rows_of(editor: Weak<CodeEditor>, line: usize) -> f32 {
    from_main(move || {
        let top = editor.point_of(CodePos::new(line, 0)).unwrap().y;
        let next = editor.point_of(CodePos::new(line + 1, 0)).unwrap().y;
        (next - top) / editor.line_height()
    })
}

impl ViewTest for CodeEditorLongMark {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        set_record_probe_count(64);
        let editor = view.editor;
        from_main(move || {
            view.status.set_text(
                r"line 2 is blue with its note in 2 rows under the code, line 12 is red with its error
under the code wrapped at the right edge, line 13 stands under the error",
            );
        });
        wait_for_next_frame();
        let note = rows_of(editor, SIZE_LINE);
        ensure!(
            (note - 3.0).abs() < 0.01,
            "the note takes {note} rows with the code"
        );
        let wide = rows_of(editor, CALL_LINE);
        ensure!(
            wide >= 3.0 && (wide - wide.round()).abs() < 0.01,
            "the error takes {wide} rows with the code"
        );
        check_colors(WIDE)?;

        // The first row of the note holds no code, a press there puts the
        // cursor on the line of the note.
        let (row, under) = from_main(move || {
            let code = editor.point_of(CodePos::new(SIZE_LINE, 2)).unwrap();
            let row = Point::new(code.x, code.y + editor.line_height());
            let frame = editor.absolute_frame();
            ((frame.x() + row.x, frame.y() + row.y), editor.text_at(row))
        });
        ensure!(under.is_none(), "the row of the note holds {under:?}");
        inject_touches(click(row));
        wait_for_next_frame();
        let cursor = from_main(move || editor.cursor());
        ensure!(
            cursor.line == SIZE_LINE,
            "a press on the row of the note put the cursor on {cursor:?}"
        );

        from_main(move || {
            editor.set_frame((10.0, 100.0, 380.0, 490.0));
            view.status.set_text(
                r"the editor is narrower, the error of line 12 wraps into more rows
and line 13 moved down under them",
            );
        });
        wait_for_next_frame();
        let narrow = rows_of(editor, CALL_LINE);
        ensure!(
            narrow > wide,
            "the narrow error takes {narrow} rows, the wide one {wide}"
        );
        check_colors(NARROW)?;

        from_main(move || {
            editor.set_mark_kind(
                CYLINDER_LINE,
                MarkKind::Warning,
                "r is smaller than the wall of the plate",
            );
            view.status.set_text(
                r"line 8 is yellow, its warning stands under the code from the c of cylinder,
wrapped at the right edge",
            );
        });
        wait_for_next_frame();
        let under = rows_of(editor, CYLINDER_LINE);
        ensure!(
            under >= 3.0,
            "the warning under the code takes {under} rows with the code"
        );
        check_colors(UNDER)?;
        Ok(())
    }
}

/// Recorded with `--record-colors`.
const WIDE: &str = r"
             104   40 - #464646
             240   40 - #000000
             324   40 - #000000
             400   40 - #000000
             180   44 - #010101
             220   44 - #272727
             288   44 - #282828
              76   56 - #e6e6e6
              36   60 - #000000
              72   60 - #383838
             364   60 - #ffffff
             448   60 - #ffffff
             528   60 - #010101
              80  112 - #6f7881
             112  112 - #6f7881
             168  112 - #747c86
             184  112 - #6f7881
             200  112 - #747c86
             220  112 - #717a83
             592  128 - #ffffff
              80  152 - #0969da
              56  156 - #0969da
             104  156 - #0c6bdb
             164  156 - #0d6cdb
             136  176 - #0969da
              72  180 - #0c6bdb
             108  180 - #3e8ce3
             128  224 - #8251df
              28  240 - #8c959f
              88  240 - #8250df
             124  244 - #a17ce7
             156  244 - #8453e0
             460  244 - #ffffff
             128  268 - #8250df
             124  288 - #a17ce7
             180  288 - #8453e0
             292  288 - #ffffff
             592  296 - #ffffff
             324  308 - #ffffff
             204  312 - #a17ce7
             224  312 - #2d3137
             284  312 - #5b5f63
              72  400 - #8251df
             156  420 - #d02632
             200  420 - #cf232f
             284  420 - #ffebe9
             372  420 - #db545d
             440  420 - #d02531
             508  420 - #db545d
             524  420 - #db545d
             232  440 - #ffebe9
              88  444 - #d02531
             324  444 - #db545d
             416  444 - #cf222e
             460  444 - #db545d
             552  444 - #d12a35
              72  484 - #24292f
             120  484 - #24292f
              56  488 - #24292f
             104  488 - #272c32
             148  488 - #5b5f63
             260  592 - #ffffff
             416  592 - #ffffff
             592  592 - #ffffff
";

/// Recorded with `--record-colors`.
const NARROW: &str = r"
              28   40 - #000000
              44   40 - #ffffff
              76   40 - #0a0a0a
             252   40 - #ffffff
             396   40 - #000000
             132   44 - #343434
             280   44 - #000000
             344   44 - #000000
              36   60 - #000000
             144   60 - #060606
             196   60 - #333333
             592   80 - #ffffff
              80  112 - #6f7881
             112  112 - #6f7881
             168  112 - #747c86
             184  112 - #6f7881
             200  112 - #747c86
             220  112 - #717a83
              80  152 - #0969da
              56  156 - #0969da
             104  156 - #0c6bdb
             164  156 - #0d6cdb
             136  176 - #0969da
              72  180 - #0c6bdb
             108  180 - #3e8ce3
             428  212 - #ffffff
             128  224 - #8251df
              28  240 - #8c959f
              88  240 - #8250df
             124  244 - #a17ce7
             144  244 - #8453e0
             128  268 - #8250df
             592  280 - #ffffff
             124  288 - #a17ce7
             168  288 - #8251df
             244  288 - #ffffff
             324  308 - #ffffff
             204  312 - #a17ce7
             224  312 - #2d3137
             284  312 - #5b5f63
              36  396 - #f6f8fa
              72  400 - #8251df
             104  420 - #d02531
             156  420 - #d02632
             292  420 - #d02632
             348  420 - #d02632
             504  436 - #ffffff
              60  444 - #db545d
             196  444 - #db545d
             212  444 - #db545d
              96  464 - #ffebe9
             144  464 - #cf232f
             188  464 - #db545d
             280  464 - #cf232f
             324  464 - #db545d
              64  480 - #ffebe9
             240  488 - #cf232f
             120  504 - #24292f
              56  508 - #24292f
              76  508 - #282d33
             104  508 - #272c32
             148  508 - #5b5f63
             428  592 - #ffffff
             592  592 - #ffffff
";

/// Recorded with `--record-colors`.
const UNDER: &str = r"
             316   40 - #000000
             344   40 - #ffffff
             500   40 - #000000
              40   44 - #191919
              84   44 - #ffffff
             280   44 - #282828
             424   44 - #000000
             172   56 - #ffffff
             128   60 - #060606
             152   60 - #000000
             204   60 - #060606
              80  112 - #6f7881
             124  112 - #717a83
             168  112 - #747c86
             200  112 - #747c86
             220  112 - #717a83
             592  144 - #ffffff
              56  156 - #0969da
             104  156 - #0c6bdb
             164  156 - #0d6cdb
             136  176 - #0969da
              72  180 - #0c6bdb
             108  180 - #3e8ce3
             476  220 - #ffffff
             128  224 - #8251df
              28  240 - #8c959f
              88  240 - #8250df
             124  244 - #a17ce7
             172  244 - #ffffff
             128  268 - #8250df
             124  288 - #a17ce7
             168  288 - #8251df
             292  288 - #ffffff
             184  312 - #8453df
             204  312 - #a178dd
             224  312 - #2d3136
             284  312 - #5b5b59
             148  332 - #b38a36
             236  332 - #b38a36
             264  332 - #9e6c08
             304  332 - #9e6c08
             336  332 - #9a6801
             184  356 - #9e6c08
             224  356 - #9a6801
             592  356 - #ffffff
              72  444 - #8251df
             472  456 - #ffffff
             136  464 - #cf232f
             212  464 - #d02632
             284  464 - #ffebe9
             348  464 - #d02632
              60  488 - #db545d
             196  488 - #db545d
             212  488 - #db545d
             188  508 - #db545d
             280  508 - #cf232f
             324  508 - #db545d
              64  532 - #d02531
             240  532 - #cf232f
              56  552 - #24292f
              76  552 - #282d33
             104  552 - #272c32
             148  552 - #5b5f63
             552  592 - #ffffff
";
