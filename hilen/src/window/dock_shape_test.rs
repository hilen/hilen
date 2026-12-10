use std::io::Cursor;

use image::{ImageFormat, Rgba, RgbaImage, load_from_memory};

use super::{CANVAS, SIDE, coverage, dock_png};

/// How far the edge of the shape is from the side of the square in each pixel
/// row from the top of the 256 px `application-x-executable` of Yaru, read
/// from its alpha. The Dock icon must have the corner of the system icons.
const YARU_INSET: [f32; 12] = [
    21.57, 15.0, 11.73, 9.5, 7.82, 6.61, 5.55, 4.74, 3.96, 3.44, 2.92, 2.49,
];

#[test]
fn the_corner_matches_the_yaru_icons() {
    let inset = |row: u32| (0..SIDE / 2).map(|x| 1.0 - coverage(x, row)).sum::<f32>();
    for (row, yaru) in (0u32..).zip(YARU_INSET) {
        // 2 rows of the 448 px square make 1 row of the 224 px Yaru square.
        let ours = (inset(row * 2) + inset(row * 2 + 1)) / 4.0;
        assert!((ours - yaru).abs() < 0.5, "row {row}: {ours} against {yaru}");
    }
}

#[test]
fn the_icon_is_a_rounded_square_with_a_margin() {
    let source = RgbaImage::from_pixel(64, 64, Rgba([10, 20, 30, 255]));
    let mut bytes = Vec::new();
    source.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Bmp).unwrap();
    let icon = load_from_memory(&dock_png(&bytes).unwrap()).unwrap().into_rgba8();
    assert_eq!(icon.dimensions(), (CANVAS, CANVAS));
    let margin = (CANVAS - SIDE) / 2;
    let alpha = |x: u32, y: u32| icon.get_pixel(x, y).0[3];
    assert_eq!(alpha(margin - 1, CANVAS / 2), 0);
    assert_eq!(alpha(margin, CANVAS / 2), 255);
    assert_eq!(alpha(margin, margin), 0);
    assert_eq!(alpha(CANVAS / 2, CANVAS / 2), 255);
    assert_eq!(icon.get_pixel(CANVAS / 2, CANVAS / 2).0[..3], [10, 20, 30]);
}
