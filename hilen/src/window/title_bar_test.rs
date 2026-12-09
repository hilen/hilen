//! A window with its own title bar: a row of tabs right of the 3 buttons of
//! macOS, or left of the own window buttons on Windows and Linux, a strip
//! behind it that moves the window, and buttons that minimize and maximize
//! it. `--present` shows it in a real window to try,
//! a run of the suite checks the state only and gives the title bar of the
//! system back, so no later test has the own one.

use anyhow::{Result, ensure};

use crate::{
    self as hilen,
    deps::{hreads::from_main, refs::Weak},
    gm::flat::Rect,
    ui::{
        Button, Container, Label, RowTab, Setup, TabRow, TabRowColors, ViewData, ViewFrame, ViewTest,
        ViewTouch, WindowButtons, view,
    },
    window::Window,
};

/// The height of the title bar of the app.
const BAR: f32 = 38.0;
/// The room right of the buttons of macOS before the first tab.
const AFTER_BUTTONS: f32 = 8.0;

#[view]
struct OwnTitleBar {
    tabs:  Vec<RowTab>,
    added: usize,

    #[init]
    /// Behind the row, a press on it moves the window.
    strip:    Container,
    row:      TabRow,
    buttons:  WindowButtons,
    state:    Label,
    minimize: Button,
    maximize: Button,
}

impl Setup for OwnTitleBar {
    fn setup(mut self: Weak<Self>) {
        Window::set_own_title_bar(true);
        self.strip.set_color(TabRowColors::default().row);
        self.strip.place().t(0).lr(0).h(BAR);
        self.strip.enable_touch();
        self.strip.touch().began.sub(Window::start_drag);
        self.buttons.place().t(0).r(0).h(BAR).w(WindowButtons::WIDTH);
        self.row.place().custom(move |frame: &mut Rect| {
            let left = Window::title_bar_buttons().map_or(0.0, |buttons| buttons.max_x() + AFTER_BUTTONS);
            let right = if WindowButtons::needed() {
                self.width() - WindowButtons::WIDTH
            } else {
                self.width()
            };
            *frame = Rect::new(left, 0.0, (right - left).max(0.0), BAR);
        });
        self.tabs = vec![
            RowTab::open("zsh"),
            RowTab::open("cargo build"),
            RowTab::closed("htop"),
        ];
        self.row.set_tabs(self.tabs.clone());
        self.row.set_selected(0);
        self.row.add_tapped.sub(move || {
            self.added += 1;
            let title = format!("new {}", self.added);
            self.tabs.push(RowTab::open(title));
            self.row.set_tabs(self.tabs.clone());
        });
        self.row.close_tapped.val(move |index| {
            self.tabs[index].closed = true;
            self.row.set_tabs(self.tabs.clone());
        });
        self.row.restore_tapped.val(move |index| {
            self.tabs[index].closed = false;
            self.row.set_tabs(self.tabs.clone());
        });
        self.row.moved.val(move |(from, to)| {
            let tab = self.tabs.remove(from);
            self.tabs.insert(to, tab);
        });

        self.state.set_text_size(14).set_multiline(true);
        self.state.place().t(BAR + 16.0).lr(16).h(60);
        self.minimize.set_text("Minimize");
        self.minimize.place().t(BAR + 90.0).l(16).size(140, 36);
        self.minimize.on_tap(Window::minimize);
        self.maximize.set_text("Maximize");
        self.maximize.place().t(BAR + 90.0).l(170).size(140, 36);
        self.maximize.on_tap(|| Window::set_maximized(!Window::is_maximized()));
        Window::on_maximized().val(self, move |_| self.show_state());
        Window::on_fullscreen().val(self, move |_| self.show_state());
        self.size_changed().sub(move || self.show_state());
        self.show_state();
    }
}

impl OwnTitleBar {
    fn show_state(self: Weak<Self>) {
        let buttons = Window::title_bar_buttons().map_or("none".to_string(), |buttons| {
            format!(
                "x {:.0} y {:.0} w {:.0} h {:.0}",
                buttons.origin.x, buttons.origin.y, buttons.size.width, buttons.size.height
            )
        });
        self.state.set_text(format!(
            "buttons of the system: {buttons}\nmaximized: {}, full screen: {}",
            Window::is_maximized(),
            Window::is_fullscreen()
        ));
        self.maximize.set_text(if Window::is_maximized() {
            "Restore"
        } else {
            "Maximize"
        });
    }
}

impl ViewTest for OwnTitleBar {
    fn perform_test(_view: Weak<Self>) -> Result<()> {
        let (own, maximized) = from_main(|| (Window::has_own_title_bar(), Window::is_maximized()));
        from_main(|| Window::set_own_title_bar(false));
        ensure!(own, "the fixture asked for its own title bar");
        ensure!(!maximized, "a test window is not maximized");
        Ok(())
    }
}
