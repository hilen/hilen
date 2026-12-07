use std::sync::atomic::{AtomicU64, Ordering};

use crate::{
    deps::{hreads::after, refs::Own},
    gm::{
        color::{BLACK, Color, WHITE},
        flat::{Point, Rect},
    },
    ui::{
        DynamicColor, Label, Setup, Shadow, TextAlignment, UIManager, View, ViewData, ViewFrame,
        ViewSubviews, WeakView,
    },
    window::slots::{self, WindowLock},
};

const BACKGROUND: DynamicColor = DynamicColor::new(Color::rgb(0.2, 0.2, 0.22), Color::rgb(0.85, 0.85, 0.87));
const TEXT: DynamicColor = DynamicColor::new(WHITE, BLACK);

const TEXT_SIZE: f32 = 13.0;
const HEIGHT: f32 = 24.0;
const SIDE_PADDING: f32 = 8.0;
const CORNER_RADIUS: f32 = 4.0;

/// Below and to the right of the cursor, so the pointer does not cover
/// the first letters.
const CURSOR_OFFSET: Point = Point::new(12.0, 18.0);
/// The gap to the edge of the view, under it for the focus ring and above
/// it when there is no room below. Clear of the ring around the view.
const VIEW_GAP: f32 = 8.0;

/// What a view shows as its tooltip, set through `ViewTooltip`.
pub enum TooltipContent {
    Text(String),
    View(Box<dyn Fn() -> Own<dyn View> + Send + Sync>),
}

#[derive(Default)]
struct State {
    /// The view the cursor rests on, waiting for the delay to pass.
    pending: WeakView,
    /// The floating view on screen.
    shown:   WeakView,
    /// The pending or shown tooltip is the one of the view under the focus
    /// ring, not under the cursor.
    of_ring: bool,
}

static STATE: WindowLock<State> = WindowLock::new();
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// The one floating tooltip. Shows after the cursor or the focus ring rests
/// on a view with a tooltip for `DELAY`, hides when it leaves the view or
/// anything is pressed. Never takes touches, so it hides nothing under it.
pub struct Tooltip;

impl Tooltip {
    pub(crate) const DELAY: f32 = 0.5;

    /// The floating view on screen, null while none is shown.
    pub fn shown() -> WeakView {
        STATE.shown
    }

    pub(crate) fn hover_changed(view: WeakView) {
        Self::hide();

        if view.is_null() || view.__base_view().tooltip.is_none() {
            return;
        }

        Self::wait_for(view, false);
    }

    /// The focus ring moved onto `view`, a null view when it hid.
    pub(crate) fn focus_changed(view: WeakView) {
        let state = STATE.get_mut();
        // The cursor may rest on another view, its tooltip stays.
        if !state.of_ring && view.is_null() {
            return;
        }
        Self::hide();

        if view.is_null() || view.__base_view().tooltip.is_none() {
            return;
        }

        Self::wait_for(view, true);
    }

    fn wait_for(view: WeakView, of_ring: bool) {
        let state = STATE.get_mut();
        state.pending = view;
        state.of_ring = of_ring;
        let generation = GENERATION.load(Ordering::Relaxed);
        // The delay runs as queued work, which runs as the main window. The
        // state is kept per window, so it goes back to the window it began
        // in, else a tooltip in a second window never shows.
        let slot = slots::current();

        after(Self::DELAY, move || {
            slots::within(slot, || Self::show_pending(generation));
        });
    }

    fn show_pending(generation: u64) {
        if GENERATION.load(Ordering::Relaxed) != generation {
            return;
        }

        let pending = STATE.pending;

        if pending.is_null() || pending.is_hidden_in_tree() {
            return;
        }

        if STATE.of_ring {
            let frame = *pending.absolute_frame();
            Self::show_at(pending, Point::new(frame.x(), frame.max_y() + VIEW_GAP), true);
        } else {
            Self::show(pending, UIManager::cursor_position());
        }
    }

    /// `at` is an absolute screen position in points, the floating view
    /// opens a little below and right of it. With no room below it goes
    /// above the source view, see `show_at`, and it slides sideways back
    /// inside the screen.
    pub(crate) fn show(source: WeakView, at: Point) {
        Self::show_at(source, at + CURSOR_OFFSET, false);
    }

    /// `corner` is where the top left corner of the floating view goes.
    /// When the view would go past the bottom of the screen, it goes above
    /// the source view instead. Only sliding it up would put it over the
    /// view the pointer rests on, like a button in the bottom corner.
    fn show_at(source: WeakView, corner: Point, of_ring: bool) {
        Self::hide();

        let Some(content) = &source.__base_view().tooltip else {
            return;
        };

        let (view, size): (Own<dyn View>, _) = match content {
            TooltipContent::Text(text) => {
                let label = Label::new();
                label
                    .set_alignment(TextAlignment::Center)
                    .set_text(text)
                    .set_text_size(TEXT_SIZE)
                    .set_text_color(TEXT);
                label
                    .set_color(BACKGROUND)
                    .set_corner_radius(CORNER_RADIUS)
                    .set_shadow(Shadow::default());
                let width = (label.content_size().width + SIDE_PADDING * 2.0).ceil();
                (label, (width, HEIGHT))
            }
            TooltipContent::View(make) => {
                let view = make();
                let size = view.size();
                (view, (size.width, size.height))
            }
        };

        view.set_z_position(UIManager::TOAST_Z_OFFSET);
        let mut view = UIManager::root_view().add_subview_to_root(view);
        view.set_label("Tooltip");

        let (width, height) = size;
        let at = corner;
        let above = source.absolute_frame().y() - VIEW_GAP - height;

        view.place().custom(move |rect: &mut Rect| {
            let screen = UIManager::root_view().frame().size;
            let x = at.x.min(screen.width - width).max(0.0);
            let y = if at.y + height <= screen.height {
                at.y
            } else {
                above
            };
            let y = y.min(screen.height - height).max(0.0);
            *rect = Rect::new(x.round(), y.round(), width, height);
        });

        let state = STATE.get_mut();
        state.shown = view;
        state.of_ring = of_ring;
    }

    pub fn hide() {
        GENERATION.fetch_add(1, Ordering::Relaxed);

        let state = STATE.get_mut();
        state.pending = WeakView::default();
        state.of_ring = false;

        let mut shown = state.shown;
        state.shown = WeakView::default();

        if shown.is_ok() {
            shown.remove_from_superview();
        }
    }
}
