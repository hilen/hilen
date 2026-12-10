//! A row of tabs like a browser. A tab is as wide as its title, a click
//! picks it, its `×` or a middle click asks to close it, the `+` after the
//! tabs asks for a new one, and a drag moves it along the row. Closed tabs
//! wait narrow and red at the right end, a click asks to bring one back.
//! The app owns the list: it hears what the user asks and gives the new
//! tabs with `set_tabs`. The sizes count in cells, the width of a `0` in the
//! font of the row, so a row in a mono font looks like the strip of a
//! terminal.

mod cell;
#[cfg(feature = "ui-tests")]
mod drag_test;
#[cfg(feature = "ui-tests")]
mod full_test;
/// Hover needs a pointer, a touch screen has none, the gate of `Hover`.
#[cfg(all(feature = "ui-tests", any(desktop, wasm)))]
mod hover_test;
#[cfg(feature = "ui-tests")]
mod row_test;
#[cfg(feature = "ui-tests")]
mod strip_test;
#[cfg(feature = "ui-tests")]
mod test_points;

use log::debug;

use self::cell::TabCell;
use crate::{
    self as hilen,
    deps::{refs::Weak, vents::Event},
    gm::{color::Color, flat::Point},
    text::Font,
    ui::{
        Drag, DragStart, DropEvent, DynamicColor, Label, MouseButton, Setup, TextAlignment, TouchStack,
        UIEvents, View, ViewData, ViewFrame, ViewSubviews, ViewTouch, view,
    },
};

/// The narrowest open tab, so short titles look even.
const MIN_TAB: f32 = 12.0;
/// The narrowest an open tab gets when the row is full.
const MIN_SHRUNK: f32 = 7.0;
/// The room before a title.
const LEAD: f32 = 1.0;
/// The room of the `×` at the right of a tab.
const MARK: f32 = 3.0;
/// A closed tab, and the narrowest it gets when the row is full.
const CLOSED_TAB: f32 = 10.0;
const CLOSED_SHRUNK: f32 = 4.0;
/// The `+` after the open tabs.
const NEW_TAB: f32 = 3.0;
const GAP: f32 = 1.0;
/// The space above and below a tab and the round of its top corners, as
/// parts of the height of the row.
const PAD: f32 = 0.05;
const RADIUS: f32 = 0.0875;

/// 1 tab of a `TabRow`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowTab {
    pub title:  String,
    /// Waits narrow and red at the right end, a click asks to bring it back.
    pub closed: bool,
}

impl RowTab {
    pub fn open(title: impl ToString) -> Self {
        Self {
            title:  title.to_string(),
            closed: false,
        }
    }

    pub fn closed(title: impl ToString) -> Self {
        Self {
            title:  title.to_string(),
            closed: true,
        }
    }
}

/// The colors of a `TabRow`, each a pair for the light and the dark theme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TabRowColors {
    /// Behind the tabs.
    pub row:            DynamicColor,
    pub tab:            DynamicColor,
    /// A tab under the pointer.
    pub hovered:        DynamicColor,
    pub selected:       DynamicColor,
    pub text:           DynamicColor,
    pub selected_text:  DynamicColor,
    /// The `×` under the pointer.
    pub close_hovered:  DynamicColor,
    pub closed:         DynamicColor,
    pub closed_hovered: DynamicColor,
    pub closed_text:    DynamicColor,
}

impl Default for TabRowColors {
    fn default() -> Self {
        Self {
            row:            DynamicColor::new(Color::hex("#DEDEDE"), Color::hex("#1E1E1E")),
            tab:            DynamicColor::new(Color::hex("#D2D2D2"), Color::hex("#2A2A2A")),
            hovered:        DynamicColor::new(Color::hex("#EAEAEA"), Color::hex("#333333")),
            selected:       DynamicColor::new(Color::hex("#F5F5F5"), Color::hex("#3A3A3A")),
            text:           DynamicColor::new(Color::hex("#3C3C3C"), Color::hex("#D0D0D0")),
            selected_text:  DynamicColor::new(Color::hex("#111111"), Color::hex("#F2F2F2")),
            close_hovered:  DynamicColor::new(Color::hex("#EC5F5F"), Color::hex("#EC5F5F")),
            closed:         DynamicColor::new(Color::hex("#D38080"), Color::hex("#903D3D")),
            closed_hovered: DynamicColor::new(Color::hex("#D44A4A"), Color::hex("#D44A4A")),
            closed_text:    DynamicColor::new(Color::hex("#F6F6F6"), Color::hex("#F6F6F6")),
        }
    }
}

/// The look of a `TabRow`. With no font the titles keep the font of a
/// label.
#[derive(Clone, Copy)]
pub struct TabRowStyle {
    pub font:      Option<Weak<Font>>,
    pub text_size: f32,
    pub colors:    TabRowColors,
}

impl Default for TabRowStyle {
    fn default() -> Self {
        Self {
            font:      None,
            text_size: 14.0,
            colors:    TabRowColors::default(),
        }
    }
}

/// What a drag of a tab carries: the row it came from, so a row takes
/// only its own tabs.
#[derive(Clone, Copy, Debug)]
struct Carried {
    row: usize,
}

/// The tab a drag holds.
#[derive(Clone, Copy)]
struct Dragging {
    /// Its place in the list before the drag.
    from:    usize,
    /// Its place in the list now.
    at:      usize,
    /// The picked tab before the drag.
    picked:  Option<usize>,
    /// What follows the pointer.
    #[cfg_attr(
        not(feature = "ui-tests"),
        expect(dead_code, reason = "only the drag test reads it")
    )]
    picture: Weak<TabCell>,
}

/// A row of tabs like a browser, see the module doc.
#[view]
pub struct TabRow {
    /// A left click picked the open tab at this index, the row marks it.
    pub selected:       Event<usize>,
    /// The `×` or a middle click asks to close the open tab at this index.
    pub close_tapped:   Event<usize>,
    /// A click asks to bring back the closed tab at this index.
    pub restore_tapped: Event<usize>,
    /// The `+` asks for a new tab.
    pub add_tapped:     Event,
    /// A drag moved the tab at the first index to the second, as 1 remove
    /// and 1 insert. The row shows the new order already.
    pub moved:          Event<(usize, usize)>,

    tabs:     Vec<RowTab>,
    cells:    Vec<Weak<TabCell>>,
    picked:   Option<usize>,
    style:    TabRowStyle,
    dragging: Option<Dragging>,

    #[init]
    /// Never shown, they measure a cell, see `cell_width`.
    probe:     Label,
    probe_ten: Label,
    add:       Label,
}

impl Setup for TabRow {
    fn setup(mut self: Weak<Self>) {
        // Centered, so the measure has no text inset in it.
        for (probe, text) in [(self.probe, "0"), (self.probe_ten, "0000000000")] {
            probe.set_text(text).set_alignment(TextAlignment::Center).set_hidden(true);
        }
        self.add.set_text("+").set_alignment(TextAlignment::Center);
        self.add.enable_touch();
        self.add.touch().up_inside.sub(self, move || self.add_tapped.trigger(()));
        self.style = TabRowStyle::default();
        self.size_changed().sub(move || self.layout());
        Drag::target::<_, Carried>(self, move |event| self.dragged(event));
        // A middle click reaches no view, the engine gives it only here.
        UIEvents::touch_began().val(self, move |touch| {
            if touch.button == MouseButton::Middle {
                self.middle_pressed(touch.position);
            }
        });
        self.apply_style();
    }
}

impl TabRow {
    /// The tabs, in the order of the app. The picked tab stays picked while
    /// it is still an open tab of the list.
    pub fn set_tabs(mut self: Weak<Self>, tabs: Vec<RowTab>) {
        for mut cell in self.cells.drain(..) {
            Drag::remove(cell);
            cell.remove_from_superview();
        }
        self.picked = self.picked.filter(|&index| tabs.get(index).is_some_and(|tab| !tab.closed));
        self.tabs = tabs;
        self.dragging = None;
        for index in 0..self.tabs.len() {
            let cell = self.add_view::<TabCell>();
            cell.clicked.sub(move || self.clicked(cell));
            cell.close_clicked.sub(move || {
                if let Some(index) = self.index_of(cell) {
                    self.close_tapped.trigger(index);
                }
            });
            Drag::source_at(cell, move |point| self.lift(cell, point));
            self.cells.push(cell);
            self.fill(index);
        }
        debug!(
            "a tab row shows {} tabs, a cell is {:.1} points",
            self.tabs.len(),
            self.cell_width()
        );
        self.layout();
    }

    /// Marks the open tab at `index`, with no event.
    pub fn set_selected(mut self: Weak<Self>, index: usize) {
        self.picked = self.tabs.get(index).filter(|tab| !tab.closed).map(|_| index);
        for index in 0..self.tabs.len() {
            self.fill(index);
        }
    }

    /// The open tab that is marked.
    pub fn selected_index(&self) -> Option<usize> {
        self.picked
    }

    pub fn set_style(mut self: Weak<Self>, style: TabRowStyle) {
        self.style = style;
        self.apply_style();
        for index in 0..self.tabs.len() {
            self.fill(index);
        }
        self.layout();
    }

    fn apply_style(self: Weak<Self>) {
        let style = self.style;
        for label in [self.probe, self.probe_ten, self.add] {
            if let Some(font) = style.font {
                label.set_font(font);
            }
            label.set_text_size(style.text_size);
        }
        self.add.set_text_color(style.colors.text);
        self.set_color(style.colors.row);
    }

    /// The step from 1 `0` to the next in the font of the row. The width of
    /// a lone `0` also holds the room the font gives around a glyph.
    fn cell_width(&self) -> f32 {
        let one = self.probe.content_size().width;
        let ten = self.probe_ten.content_size().width;
        ((ten - one) / 9.0).max(1.0)
    }

    fn index_of(&self, cell: Weak<TabCell>) -> Option<usize> {
        self.cells.iter().position(|each| each.raw().addr() == cell.raw().addr())
    }

    /// Gives the cell at `index` its tab and its look.
    fn fill(self: Weak<Self>, index: usize) {
        let (Some(tab), Some(mut cell)) = (self.tabs.get(index), self.cells.get(index).copied()) else {
            return;
        };
        let height = self.height();
        cell.title.clone_from(&tab.title);
        cell.closed = tab.closed;
        cell.picked = self.picked == Some(index);
        cell.style = self.style;
        cell.lead = LEAD * self.cell_width();
        cell.mark = MARK * self.cell_width();
        cell.radius = height * RADIUS;
        cell.show();
    }

    fn clicked(mut self: Weak<Self>, cell: Weak<TabCell>) {
        let Some(index) = self.index_of(cell) else {
            return;
        };
        if self.tabs[index].closed {
            self.restore_tapped.trigger(index);
            return;
        }
        self.picked = Some(index);
        for each in 0..self.tabs.len() {
            self.fill(each);
        }
        self.selected.trigger(index);
    }

    /// A middle press asks to close the open tab under it, by the rules a
    /// press on a view has: shown, under the point and not covered by a view
    /// in front, like a modal. `point` is in the points of the window.
    fn middle_pressed(self: Weak<Self>, point: Point) {
        let found = (0..self.tabs.len()).find(|&index| {
            let cell = self.cells[index];
            !self.tabs[index].closed
                && !cell.is_hidden_in_tree()
                && cell.contains_visible(point)
                && !TouchStack::covered(cell.weak_view(), point)
        });
        if let Some(index) = found {
            self.close_tapped.trigger(index);
        }
    }

    /// Lays the tabs out: the open ones from the left, each as wide as its
    /// title and the widest shrunk first when the row is full, the `+`
    /// after them, the closed ones at the right end.
    fn layout(self: Weak<Self>) {
        if self.dragging.is_some() {
            self.place_cells();
            return;
        }
        for index in 0..self.tabs.len() {
            self.fill(index);
        }
        self.place_cells();
    }

    fn place_cells(self: Weak<Self>) {
        let size = self.size();
        let cell = self.cell_width();
        let pad = (size.height * PAD).round();
        let height = (size.height - 2.0 * pad).max(0.0);
        let gap = GAP * cell;

        let open: Vec<usize> = (0..self.tabs.len()).filter(|&index| !self.tabs[index].closed).collect();
        let closed: Vec<usize> = (0..self.tabs.len()).filter(|&index| self.tabs[index].closed).collect();
        let natural: Vec<f32> = open
            .iter()
            .map(|&index| (self.cells[index].title_width() + (LEAD + MARK) * cell).max(MIN_TAB * cell))
            .collect();
        let open_gaps = gap * gaps(open.len());
        let closed_gaps = gap * gaps(closed.len());
        let group_gap = if closed.is_empty() { 0.0 } else { gap };
        let available = (size.width - NEW_TAB * cell - gap - group_gap - closed_gaps).max(0.0);
        let open_total: f32 = natural.iter().sum::<f32>() + open_gaps;
        let closed_width = closed_span(open_total, closed.len(), available, cell);
        let budget = available - closed_width * count(closed.len()) - open_gaps;
        let cap = cap_for(&natural, budget, MIN_SHRUNK * cell);

        let closed_start = size.width - closed_width * count(closed.len()) - closed_gaps;
        let open_end = closed_start - group_gap - NEW_TAB * cell - gap;
        let mut x = 0.0;
        for (&index, &width) in open.iter().zip(&natural) {
            let width = width.min(cap);
            let tab = self.cells[index];
            let fits = x + width <= open_end + 0.5;
            // The tab a drag holds keeps its slot empty, the picture
            // shows it.
            let held = self.dragging.is_some_and(|dragging| dragging.at == index);
            tab.set_hidden(!fits || held);
            tab.set_frame((x, pad, width, height));
            if fits {
                x += width + gap;
            }
        }
        self.add.set_frame((x, pad, NEW_TAB * cell, height));

        let mut x = closed_start;
        for &index in &closed {
            let tab = self.cells[index];
            tab.set_hidden(false);
            tab.set_frame((x, pad, closed_width, height));
            x += closed_width + gap;
        }
    }

    /// A drag lifts the open tab under the press, a press on its `×` lifts
    /// none.
    fn lift(mut self: Weak<Self>, cell: Weak<TabCell>, point: Point) -> Option<DragStart<Carried>> {
        let index = self.index_of(cell)?;
        if self.tabs[index].closed || point.x > cell.width() - cell.mark {
            return None;
        }
        let mut picture = TabCell::new();
        picture.title.clone_from(&self.tabs[index].title);
        picture.picked = self.picked == Some(index);
        picture.style = self.style;
        picture.lead = cell.lead;
        picture.mark = cell.mark;
        picture.radius = cell.radius;
        let origin = cell.frame().origin;
        let bounds = (-origin.x, -origin.y, self.width(), self.height());
        self.dragging = Some(Dragging {
            from:    index,
            at:      index,
            picked:  self.picked,
            picture: picture.weak(),
        });
        cell.set_hidden(true);
        debug!("a tab row lifted the tab {index}");
        let carried = Carried {
            row: self.raw().addr(),
        };
        Some(
            DragStart::new(carried, picture)
                .within(bounds)
                .on_end(move |dropped| self.drag_ended(dropped)),
        )
    }

    fn dragged(self: Weak<Self>, event: DropEvent<Carried>) {
        match event {
            DropEvent::Enter(carried, point) | DropEvent::Over(carried, point) => {
                if carried.row == self.raw().addr() {
                    self.follow(point.x);
                }
            }
            DropEvent::Leave => self.put_back(),
            DropEvent::Drop(carried, _) => {
                if carried.row == self.raw().addr() {
                    self.drop_tab();
                }
            }
        }
    }

    /// The held tab passes the middle of an open neighbor, so they swap.
    /// `middle` is the middle of its picture, what a drag kept in the row
    /// tells, see `DragStart::within`.
    fn follow(self: Weak<Self>, middle: f32) {
        loop {
            let Some(dragging) = self.dragging else {
                return;
            };
            let at = dragging.at;
            let next = (at + 1..self.tabs.len()).find(|&index| !self.tabs[index].closed);
            let before = (0..at).rev().find(|&index| !self.tabs[index].closed);
            if let Some(next) = next
                .filter(|&next| middle > center(self.cells[next].frame().origin.x, self.cells[next].width()))
            {
                self.shift(at, next);
            } else if let Some(before) = before.filter(|&before| {
                middle < center(self.cells[before].frame().origin.x, self.cells[before].width())
            }) {
                self.shift(at, before);
            } else {
                return;
            }
        }
    }

    /// Takes the tab out at `from` and puts it in at `to`, with its cell and
    /// the mark of the picked tab.
    fn shift(mut self: Weak<Self>, from: usize, to: usize) {
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        let cell = self.cells.remove(from);
        self.cells.insert(to, cell);
        self.picked = self.picked.map(|picked| moved_index(picked, from, to));
        if let Some(dragging) = &mut self.dragging {
            dragging.at = to;
        }
        self.place_cells();
    }

    /// The drag left the row or went back: the tab goes to its place before.
    fn put_back(mut self: Weak<Self>) {
        let Some(dragging) = self.dragging else {
            return;
        };
        if dragging.at != dragging.from {
            self.shift(dragging.at, dragging.from);
        }
        self.picked = dragging.picked;
        self.place_cells();
    }

    fn drop_tab(mut self: Weak<Self>) {
        let Some(dragging) = self.dragging.take() else {
            return;
        };
        debug!("a tab row moved the tab {} to {}", dragging.from, dragging.at);
        self.layout();
        if dragging.at != dragging.from {
            self.moved.trigger((dragging.from, dragging.at));
        }
    }

    fn drag_ended(mut self: Weak<Self>, dropped: bool) {
        if !dropped {
            self.put_back();
        }
        self.dragging = None;
        self.layout();
    }
}

fn gaps(count: usize) -> f32 {
    self::count(count.saturating_sub(1))
}

#[allow(clippy::cast_precision_loss)]
fn count(count: usize) -> f32 {
    count as f32
}

fn center(x: f32, width: f32) -> f32 {
    x + width / 2.0
}

/// The width of each closed tab: the room the open tabs leave, split
/// between them, from `CLOSED_SHRUNK` to `CLOSED_TAB` cells.
fn closed_span(open_total: f32, closed: usize, available: f32, cell: f32) -> f32 {
    if closed == 0 {
        return 0.0;
    }
    let spare = (available - open_total).max(0.0) / count(closed);
    spare.clamp(CLOSED_SHRUNK * cell, CLOSED_TAB * cell)
}

/// The largest width no open tab may pass so all of them fit in `budget`,
/// so the widest shrink first and short tabs keep their width. Never
/// below `floor`, and no cap at all while they fit.
fn cap_for(natural: &[f32], budget: f32, floor: f32) -> f32 {
    let total: f32 = natural.iter().sum();
    if total <= budget {
        return f32::INFINITY;
    }
    let widest = natural.iter().copied().fold(floor, f32::max);
    let (mut low, mut high) = (floor, widest);
    for _ in 0..32 {
        let middle = f32::midpoint(low, high);
        let capped: f32 = natural.iter().map(|width| width.min(middle)).sum();
        if capped <= budget {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

/// Where the item at `index` is after 1 remove at `from` and 1 insert at
/// `to`.
fn moved_index(index: usize, from: usize, to: usize) -> usize {
    if index == from {
        to
    } else if from < index && index <= to {
        index - 1
    } else if to <= index && index < from {
        index + 1
    } else {
        index
    }
}

#[cfg(test)]
mod test {
    use super::{cap_for, moved_index};

    #[test]
    fn the_widest_tabs_shrink_first() {
        let cap = cap_for(&[100.0, 40.0, 60.0], 150.0, 20.0);
        assert!((cap - 55.0).abs() < 0.01, "{cap}");
        assert!(cap_for(&[10.0, 20.0], 100.0, 5.0).is_infinite());
        assert!((cap_for(&[100.0, 100.0], 10.0, 20.0) - 20.0).abs() < 0.01);
    }

    #[test]
    fn an_index_follows_1_remove_and_1_insert() {
        assert_eq!(moved_index(0, 0, 2), 2);
        assert_eq!(moved_index(1, 0, 2), 0);
        assert_eq!(moved_index(2, 0, 2), 1);
        assert_eq!(moved_index(3, 0, 2), 3);
        assert_eq!(moved_index(0, 2, 0), 1);
        assert_eq!(moved_index(2, 2, 0), 0);
    }
}
