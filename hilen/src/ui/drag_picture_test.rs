use anyhow::{Result, ensure};

use crate::{
    self as hilen,
    deps::{
        hreads::from_main,
        refs::{Own, Weak},
    },
    gm::{ToF32, color::Color},
    ui::{
        Container, Drag, DragStart, DropEvent, Label, Setup, TextAlignment, View, ViewData, ViewFrame,
        ViewSubviews, ViewTest, view,
    },
    ui_test::{checkpoint, inject_mouse_touches},
};

const BOARD: f32 = 300.0;
const PICTURE: (f32, f32) = (80.0, 32.0);
const PIECES: [Color; 4] = [
    Color::hex("#E07A5F"),
    Color::hex("#81B29A"),
    Color::hex("#F2CC8F"),
    Color::hex("#3D85C6"),
];

/// 1 board of 4 pieces is 1 drag source. The press point tells which piece
/// lifts, and its picture is a small label at the pointer, not the whole
/// board. A drop on the box names the piece in the status line.
#[view]
struct DragPictureTest {
    dropped: Vec<usize>,
    picture: Weak<Label>,

    #[init]
    board:  Container,
    target: Container,
    status: Label,
}

/// The piece of the board at `point` of the board, 0 1 on top and 2 3 under.
fn piece_at(x: f32, y: f32) -> usize {
    usize::from(x >= BOARD / 2.0) + 2 * usize::from(y >= BOARD / 2.0)
}

impl Setup for DragPictureTest {
    fn setup(mut self: Weak<Self>) {
        self.set_color(Color::hex("#22252C"));
        self.board.place().tl(20).size(BOARD, BOARD);
        for (index, color) in PIECES.iter().enumerate() {
            let piece = self.board.add_view::<Label>();
            piece
                .set_text(format!("piece {index}"))
                .set_alignment(TextAlignment::Center)
                .set_text_color(Color::hex("#1C1C1E"));
            piece.set_color(*color);
            let (column, row) = ((index % 2).to_f32(), (index / 2).to_f32());
            piece.set_frame((column * BOARD / 2.0, row * BOARD / 2.0, BOARD / 2.0, BOARD / 2.0));
        }
        self.target.set_color(Color::hex("#4F6B8F"));
        self.target.place().t(20).l(360).size(200, 200);
        let box_label = self.target.add_view::<Label>();
        box_label
            .set_text("drop box")
            .set_alignment(TextAlignment::Center)
            .set_text_color(Color::hex("#E8E4D8"));
        box_label.place().back();
        self.status.set_text("dropped: nothing").set_text_color(Color::hex("#E8E4D8"));
        self.status.place().t(340).l(20).size(400, 40);

        Drag::source_at(self.board, move |point| {
            let piece = piece_at(point.x, point.y);
            let picture = Label::new();
            picture
                .set_text(format!("piece {piece}"))
                .set_text_size(14)
                .set_alignment(TextAlignment::Center)
                .set_text_color(Color::hex("#1C1C1E"));
            picture
                .set_color(Color::hex("#FFFFFF"))
                .set_border_color(PIECES[piece])
                .set_border_width(3);
            self.picture = picture.weak();
            let picture: Own<dyn View> = picture;
            let (width, height) = PICTURE;
            Some(DragStart::new(piece, picture).at((
                point.x - width / 2.0,
                point.y - height / 2.0,
                width,
                height,
            )))
        });
        Drag::target::<_, usize>(self.target, move |event| {
            if let DropEvent::Drop(piece, _) = event {
                self.dropped.push(piece);
                self.status.set_text(format!("dropped: piece {piece}"));
            }
        });
    }
}

impl ViewTest for DragPictureTest {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        // A press on piece 0, the top left, and a mouse move lift it.
        inject_mouse_touches("90 90 b\n90 105 m");
        let (frame, held) = from_main(move || (*view.picture.frame(), view.picture.is_ok()));
        ensure!(held, "a picture rides under the pointer");
        ensure!(
            (frame.width(), frame.height()) == PICTURE,
            "the picture is {:?}, not the whole board",
            frame.size
        );
        ensure!(
            frame.contains((90.0, 105.0)),
            "the picture {frame:?} is under the pointer"
        );
        checkpoint("piece 0 lifted, a small picture of it under the pointer, the board stays")?;
        inject_mouse_touches("460 120 m\n460 120 e");
        checkpoint("piece 0 dropped on the box")?;

        // The same board gives piece 3 for a press at its bottom right.
        inject_mouse_touches("250 250 b\n250 265 m\n460 120 m\n460 120 e");
        let dropped = from_main(move || view.dropped.clone());
        ensure!(dropped == [0, 3], "the box got {dropped:?}");
        checkpoint("piece 3 dropped on the box, the status names it")?;
        Ok(())
    }
}
