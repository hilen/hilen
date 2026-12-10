//! A main window with no title bar of the system, for an app that draws its
//! own, like a row of tabs. On macOS the window keeps its frame and its 3
//! buttons, the views draw under the title bar and a press there reaches
//! them, it does not move the window. On Windows and Linux the window has no
//! frame of the system, a press near an edge resizes it, and the app draws
//! its own buttons with `minimize` and `set_maximized`.

use log::{debug, warn};
use plat::Platform;
use winit::{
    dpi::PhysicalPosition,
    window::{CursorIcon, ResizeDirection},
};

use crate::{
    deps::refs::main_lock::MainLock,
    gm::flat::Rect,
    ui::{Hover, UIEvent},
    window::{Window, app_handler::AppHandler},
};

/// How close to an edge a press resizes a window with no frame, in pixels
/// of the screen.
const EDGE: f64 = 6.0;
/// How close to the bottom right corner a press resizes a window with no
/// frame, in pixels of the screen. People aim for that corner, and 6 pixels
/// are a small target there. `ResizeGrip` marks it.
const CORNER: f64 = 40.0;

#[derive(Default)]
struct TitleBarState {
    own:               bool,
    maximized:         bool,
    maximized_changed: UIEvent<bool>,
    /// Where the pointer is, in pixels of the window.
    pointer:           Option<PhysicalPosition<f64>>,
    /// The pointer is on an edge and shows a resize cursor.
    on_edge:           bool,
}

static TITLE_BAR: MainLock<TitleBarState> = MainLock::new();

impl Window {
    /// Takes the title bar of the system away, or gives it back. Called in
    /// `App::before_launch` it holds from the first frame. On macOS the 3
    /// window buttons stay, see `title_bar_buttons`. On a phone and in a
    /// browser there is no title bar, nothing changes.
    pub fn set_own_title_bar(own: bool) {
        TITLE_BAR.get_mut().own = own;
        debug!("own title bar: {own}");
        #[cfg(desktop)]
        if let Some(window) = live() {
            apply(window, own);
        }
    }

    pub fn has_own_title_bar() -> bool {
        TITLE_BAR.own
    }

    /// Where the 3 window buttons of macOS are, in the points of the window,
    /// so a title bar of the app starts right of them. `None` where the
    /// views have no such buttons over them: with the title bar of the
    /// system, in full screen, and on other systems.
    pub fn title_bar_buttons() -> Option<Rect> {
        if !TITLE_BAR.own || Self::is_fullscreen() {
            return None;
        }
        #[cfg(macos)]
        if let Some(window) = live() {
            return mac::buttons(window);
        }
        None
    }

    /// The system moves the window with the pointer until the button goes
    /// up, for a press on a title bar of the app. Call it on the press of
    /// the left button.
    pub fn start_drag() {
        if let Some(window) = live()
            && let Err(err) = window.drag_window()
        {
            warn!("the window cannot be dragged: {err}");
        }
    }

    pub fn minimize() {
        if let Some(window) = live() {
            window.set_minimized(true);
        }
    }

    /// Maximizes the window, or gives it back its size before.
    pub fn set_maximized(maximized: bool) {
        if let Some(window) = live() {
            window.set_maximized(maximized);
        }
    }

    pub fn is_maximized() -> bool {
        TITLE_BAR.maximized
    }

    /// Fires with `true` when the window gets maximized and `false` when it
    /// gets its size before, by `set_maximized` or by the system alike.
    pub fn on_maximized() -> &'static UIEvent<bool> {
        &TITLE_BAR.maximized_changed
    }
}

/// The main window of winit, none before it is up.
fn live() -> Option<&'static winit::window::Window> {
    if !AppHandler::main_window_up() {
        return None;
    }
    Window::winit_window()
}

/// The attributes of the main window for an own title bar asked for before
/// it was made.
#[cfg(not_wasm)]
pub(crate) fn attributes(attributes: winit::window::WindowAttributes) -> winit::window::WindowAttributes {
    if !TITLE_BAR.own || !Platform::DESKTOP {
        return attributes;
    }
    #[cfg(macos)]
    {
        use winit::platform::macos::WindowAttributesExtMacOS;

        attributes
            .with_title_hidden(true)
            .with_titlebar_transparent(true)
            .with_fullsize_content_view(true)
    }
    #[cfg(not(macos))]
    attributes.with_decorations(false)
}

/// What the attributes cannot say, right after the main window is made.
#[cfg(not_wasm)]
pub(crate) fn created(window: &winit::window::Window) {
    #[cfg(macos)]
    if TITLE_BAR.own {
        mac::set_movable(window, false);
    }
    #[cfg(not(macos))]
    let _ = window;
}

#[cfg(desktop)]
fn apply(window: &winit::window::Window, own: bool) {
    #[cfg(macos)]
    mac::apply(window, own);
    #[cfg(not(macos))]
    window.set_decorations(!own);
}

/// Reads the state back after the window changed its size, that is how a
/// maximize by the system is seen.
pub(crate) fn sync_maximized() {
    let Some(window) = live() else {
        return;
    };
    let maximized = window.is_maximized();
    if maximized != TITLE_BAR.maximized {
        TITLE_BAR.get_mut().maximized = maximized;
        debug!("maximized: {maximized}");
        TITLE_BAR.maximized_changed.trigger(maximized);
    }
}

/// The pointer moved. On an edge of a window with no frame it shows the
/// resize cursor, off it the cursor hover asks for.
pub(crate) fn pointer_moved(position: PhysicalPosition<f64>) {
    TITLE_BAR.get_mut().pointer = Some(position);
    let Some(window) = live() else {
        return;
    };
    let direction = edge_direction(window);
    let state = TITLE_BAR.get_mut();
    match direction {
        Some(direction) => {
            window.set_cursor(resize_cursor(direction));
            state.on_edge = true;
        }
        None if state.on_edge => {
            window.set_cursor(Hover::cursor());
            state.on_edge = false;
        }
        None => {}
    }
}

/// A left press on an edge of a window with no frame resizes it, and no
/// view gets the press.
pub(crate) fn edge_pressed() -> bool {
    let Some(window) = live() else {
        return false;
    };
    let Some(direction) = edge_direction(window) else {
        return false;
    };
    if let Err(err) = window.drag_resize_window(direction) {
        warn!("the window cannot be resized from its edge: {err}");
        return false;
    }
    true
}

/// The edge the pointer is on, while the window has no frame of the system
/// and can change its size.
fn edge_direction(window: &winit::window::Window) -> Option<ResizeDirection> {
    let state = &*TITLE_BAR;
    if !state.own || Platform::MAC || !Platform::DESKTOP || state.maximized || Window::is_fullscreen() {
        return None;
    }
    let pointer = state.pointer?;
    let size = window.inner_size();
    direction_at(
        pointer.x,
        pointer.y,
        f64::from(size.width),
        f64::from(size.height),
    )
}

/// The edge or the corner within `EDGE` of `x y` in a window of `width` by
/// `height`, all in pixels. The bottom right corner reaches `CORNER` into
/// the window both ways.
fn direction_at(x: f64, y: f64, width: f64, height: f64) -> Option<ResizeDirection> {
    if x + CORNER >= width && y + CORNER >= height {
        return Some(ResizeDirection::SouthEast);
    }
    let left = x <= EDGE;
    let right = x + EDGE >= width;
    let top = y <= EDGE;
    let bottom = y + EDGE >= height;
    Some(match (top, bottom, left, right) {
        (true, _, true, _) => ResizeDirection::NorthWest,
        (true, _, _, true) => ResizeDirection::NorthEast,
        (_, true, true, _) => ResizeDirection::SouthWest,
        (_, true, _, true) => ResizeDirection::SouthEast,
        (true, ..) => ResizeDirection::North,
        (_, true, ..) => ResizeDirection::South,
        (_, _, true, _) => ResizeDirection::West,
        (_, _, _, true) => ResizeDirection::East,
        _ => return None,
    })
}

fn resize_cursor(direction: ResizeDirection) -> CursorIcon {
    match direction {
        ResizeDirection::North => CursorIcon::NResize,
        ResizeDirection::South => CursorIcon::SResize,
        ResizeDirection::East => CursorIcon::EResize,
        ResizeDirection::West => CursorIcon::WResize,
        ResizeDirection::NorthEast => CursorIcon::NeResize,
        ResizeDirection::NorthWest => CursorIcon::NwResize,
        ResizeDirection::SouthEast => CursorIcon::SeResize,
        ResizeDirection::SouthWest => CursorIcon::SwResize,
    }
}

#[cfg(macos)]
mod mac {
    use log::warn;
    use objc2_app_kit::{NSWindowButton, NSWindowStyleMask, NSWindowTitleVisibility};

    use crate::{gm::flat::Rect, window::extra_mac::ns_window};

    /// A title bar of the app: the title bar of the system is see-through
    /// and has no title, the views reach under it, and it does not move the
    /// window, a press there is the view's.
    pub(super) fn apply(window: &winit::window::Window, own: bool) {
        let ns = match ns_window(window) {
            Ok(ns) => ns,
            Err(err) => {
                warn!("the title bar cannot change: {err:#}");
                return;
            }
        };
        let mask = ns.styleMask();
        ns.setStyleMask(if own {
            mask | NSWindowStyleMask::FullSizeContentView
        } else {
            mask & !NSWindowStyleMask::FullSizeContentView
        });
        ns.setTitlebarAppearsTransparent(own);
        ns.setTitleVisibility(if own {
            NSWindowTitleVisibility::Hidden
        } else {
            NSWindowTitleVisibility::Visible
        });
        ns.setMovable(!own);
    }

    pub(super) fn set_movable(window: &winit::window::Window, movable: bool) {
        match ns_window(window) {
            Ok(ns) => ns.setMovable(movable),
            Err(err) => warn!("the window cannot stop moving by its title bar: {err:#}"),
        }
    }

    /// The close button and the zoom button span the 3, in the points of
    /// the content, which starts at the top of the window here.
    pub(super) fn buttons(window: &winit::window::Window) -> Option<Rect> {
        let ns = ns_window(window).ok()?;
        let close = ns.standardWindowButton(NSWindowButton::CloseButton)?;
        let zoom = ns.standardWindowButton(NSWindowButton::ZoomButton)?;
        let height = ns.contentView()?.frame().size.height;
        let first = close.convertRect_toView(close.bounds(), None);
        let last = zoom.convertRect_toView(zoom.bounds(), None);
        let x = first.origin.x;
        let top = height - (first.origin.y + first.size.height);
        #[allow(clippy::cast_possible_truncation)]
        Some(Rect::new(
            x as f32,
            top as f32,
            (last.origin.x + last.size.width - x) as f32,
            first.size.height as f32,
        ))
    }
}

#[cfg(test)]
mod test {
    use winit::window::ResizeDirection;

    use super::direction_at;

    #[test]
    fn a_press_near_an_edge_picks_its_direction() {
        assert_eq!(
            direction_at(3.0, 300.0, 800.0, 600.0),
            Some(ResizeDirection::West)
        );
        assert_eq!(
            direction_at(797.0, 300.0, 800.0, 600.0),
            Some(ResizeDirection::East)
        );
        assert_eq!(
            direction_at(400.0, 2.0, 800.0, 600.0),
            Some(ResizeDirection::North)
        );
        assert_eq!(
            direction_at(400.0, 598.0, 800.0, 600.0),
            Some(ResizeDirection::South)
        );
        assert_eq!(
            direction_at(2.0, 2.0, 800.0, 600.0),
            Some(ResizeDirection::NorthWest)
        );
        assert_eq!(
            direction_at(799.0, 599.0, 800.0, 600.0),
            Some(ResizeDirection::SouthEast)
        );
        assert_eq!(direction_at(400.0, 300.0, 800.0, 600.0), None);
        assert_eq!(direction_at(7.0, 7.0, 800.0, 600.0), None);
    }

    #[test]
    fn the_bottom_right_corner_takes_a_bigger_square() {
        assert_eq!(
            direction_at(770.0, 570.0, 800.0, 600.0),
            Some(ResizeDirection::SouthEast)
        );
        assert_eq!(
            direction_at(770.0, 598.0, 800.0, 600.0),
            Some(ResizeDirection::SouthEast)
        );
        assert_eq!(
            direction_at(700.0, 598.0, 800.0, 600.0),
            Some(ResizeDirection::South)
        );
        assert_eq!(direction_at(755.0, 570.0, 800.0, 600.0), None);
    }
}
