//! Where the panel of a tray icon opens, in points on the screens of
//! `Display::all`.

#[cfg(any(windows, linux, test))]
use crate::gm::flat::Point;
use crate::{
    gm::flat::{Rect, Size},
    tray::TrayClick,
    window::Display,
};

/// The space between the icon and the panel.
const GAP: f32 = 4.0;
/// The panel keeps this far from the edges of its screen.
const MARGIN: f32 = 8.0;

/// The frame of a panel of `size` for `click`. The panel opens under an icon
/// in the upper half of its screen, like the menu bar of a Mac, and over an
/// icon in the lower half, like the taskbar of Windows. Its left edge is at
/// the left edge of the icon, and it stays whole on that screen.
pub(crate) fn panel_frame(click: &TrayClick, size: Size, displays: &[Display]) -> Rect {
    let anchor = click.icon.unwrap_or_else(|| Rect::new(click.point.x, click.point.y, 0.0, 0.0));
    let center = anchor.center();
    let screen = displays
        .iter()
        .find(|display| display.frame.contains(center))
        .or_else(|| displays.first())
        .map_or(
            Rect::new(center.x, center.y, size.width, size.height),
            |display| display.frame,
        );

    let below = center.y < screen.center().y;
    let y = if below {
        anchor.max_y() + GAP
    } else {
        anchor.y() - GAP - size.height
    };

    Rect::new(
        keep_within(anchor.x(), size.width, screen.x(), screen.max_x()),
        keep_within(y, size.height, screen.y(), screen.max_y()),
        size.width,
        size.height,
    )
}

/// `start` moved so that a run of `length` from it stays between `low` and
/// `high` with the margin. A run longer than the space starts at the margin.
fn keep_within(start: f32, length: f32, low: f32, high: f32) -> f32 {
    start.min(high - MARGIN - length).max(low + MARGIN)
}

/// A point of the desktop in physical pixels, the way Windows and Linux
/// report a click, in points. Each screen has its own scale, so the screen
/// under the point decides, the way winit gives the frames of `Display`.
#[cfg(any(windows, linux, test))]
pub(crate) fn to_points(physical: Point, displays: &[Display]) -> Point {
    let scale = displays
        .iter()
        .find(|display| {
            let frame = display.frame;
            let scale = display.scale;
            Rect::new(
                frame.x() * scale,
                frame.y() * scale,
                frame.width() * scale,
                frame.height() * scale,
            )
            .contains(physical)
        })
        .or_else(|| displays.first())
        .map_or(1.0, |display| display.scale);
    Point::new(physical.x / scale, physical.y / scale)
}

#[cfg(test)]
mod test {
    use super::{panel_frame, to_points};
    use crate::{
        gm::flat::{Point, Rect, Size},
        tray::TrayClick,
        window::Display,
    };

    fn display(x: f32, y: f32, width: f32, height: f32, scale: f32) -> Display {
        Display {
            name: None,
            frame: Rect::new(x, y, width, height),
            scale,
        }
    }

    fn icon(x: f32, y: f32) -> TrayClick {
        TrayClick {
            icon:  Some(Rect::new(x, y, 24.0, 24.0)),
            point: Point::new(x + 12.0, y + 12.0),
        }
    }

    #[test]
    fn an_icon_in_the_menu_bar_opens_the_panel_under_it_from_its_left_edge() {
        let screens = [display(0.0, 0.0, 1512.0, 982.0, 2.0)];
        let frame = panel_frame(&icon(1000.0, 0.0), Size::new(300.0, 400.0), &screens);
        assert_eq!(frame, Rect::new(1000.0, 28.0, 300.0, 400.0));
    }

    #[test]
    fn an_icon_in_a_taskbar_at_the_bottom_opens_the_panel_over_it() {
        let screens = [display(0.0, 0.0, 1920.0, 1080.0, 1.0)];
        let frame = panel_frame(&icon(1500.0, 1050.0), Size::new(300.0, 400.0), &screens);
        assert_eq!(frame, Rect::new(1500.0, 646.0, 300.0, 400.0));
    }

    #[test]
    fn a_panel_at_the_right_edge_moves_left_to_stay_whole() {
        let screens = [display(0.0, 0.0, 1512.0, 982.0, 2.0)];
        let frame = panel_frame(&icon(1480.0, 0.0), Size::new(300.0, 400.0), &screens);
        assert_eq!(frame.x(), 1512.0 - 8.0 - 300.0);
    }

    #[test]
    fn the_screen_under_the_icon_decides_on_a_second_screen() {
        let screens = [
            display(0.0, 0.0, 1512.0, 982.0, 2.0),
            display(1512.0, 0.0, 1920.0, 1080.0, 1.0),
        ];
        let frame = panel_frame(&icon(3400.0, 1050.0), Size::new(300.0, 400.0), &screens);
        assert_eq!(frame, Rect::new(3432.0 - 8.0 - 300.0, 646.0, 300.0, 400.0));
    }

    #[test]
    fn a_click_with_no_icon_opens_the_panel_at_the_click() {
        let screens = [display(0.0, 0.0, 1920.0, 1080.0, 1.0)];
        let click = TrayClick {
            icon:  None,
            point: Point::new(900.0, 10.0),
        };
        let frame = panel_frame(&click, Size::new(300.0, 400.0), &screens);
        assert_eq!(frame, Rect::new(900.0, 14.0, 300.0, 400.0));
    }

    /// Windows places screens side by side in physical pixels, and winit
    /// divides the place of each by its own scale. So the second screen
    /// starts at 3024, the physical width of the first one.
    #[test]
    fn a_physical_point_takes_the_scale_of_the_screen_under_it() {
        let screens = [
            display(0.0, 0.0, 1512.0, 982.0, 2.0),
            display(3024.0, 0.0, 1920.0, 1080.0, 1.0),
        ];
        assert_eq!(
            to_points(Point::new(2000.0, 100.0), &screens),
            Point::new(1000.0, 50.0)
        );
        assert_eq!(
            to_points(Point::new(3100.0, 100.0), &screens),
            Point::new(3100.0, 100.0)
        );
    }
}
