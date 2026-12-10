//! What the window tells the app: its start, each frame and every input.

use std::{path::PathBuf, sync::Once};

use log::{debug, info};
use plat::Platform;
#[cfg(desktop)]
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
use winit::{
    event::{KeyEvent, TouchPhase},
    keyboard::{Key, PhysicalKey},
};

#[cfg(not_wasm)]
use super::WINDOW_READY;
use super::{AppRunner, CURSOR_POSITION, damage};
#[cfg(feature = "scene")]
use crate::scene_drawer::SceneDrawer;
use crate::{
    deps::hreads::invoke_dispatched,
    gm::flat::{Point, Size},
    pipelines::Pipelines,
    ui::{
        Cursor, ElementState, Focus, Hover, Input, MouseButton, NamedKey, ScreenKeyboard, Theme, Touch,
        TouchEvent, TouchSource, UIDrawer, UIEvents, UIManager, ViewData, ViewFrame, ViewSubviews, WeakView,
        damage::Damage, key_latin, latin_candidate, privacy_cover,
    },
    window::{RenderFrame, Theme as OsTheme, Window, slots, winit_keys},
};
#[cfg(feature = "level")]
use crate::{level::LevelManager, level_drawer::LevelDrawer};

impl crate::window::WindowEvents for AppRunner {
    fn window_ready(&mut self) {
        static INIT: Once = Once::new();

        INIT.call_once(|| {
            Pipelines::initialize();

            let mut root = UIManager::root_view();
            let view = root.add_subview_to_root(crate::app::app().make_root_view());
            view.place().back();

            UIManager::on_scale_changed(root, move |scale| {
                root.rescale_root(scale);
            });

            self.update();

            crate::window::state::State::resize();

            self.resize(
                Window::inner_position(),
                Window::outer_position(),
                Window::inner_size(),
                Window::outer_size(),
            );

            debug!("UI initialized");
            #[cfg(wasm)]
            crate::web_visit::step("ui");

            if let Some(theme) = Window::system_theme() {
                Theme::set_system(theme.into());
            }

            #[cfg(linux)]
            crate::window::wsl::theme::start();

            #[cfg(not_wasm)]
            {
                #[cfg(desktop)]
                {
                    let app = crate::app::app();
                    // The main window of an app in the tray never shows, a
                    // placement could show it, a maximize does on some systems.
                    if !crate::window::tray_only() {
                        match app.window_placement() {
                            Some(placement) => Window::current().apply_placement(&placement),
                            None => Window::current().apply_initial_size(app.initial_size()),
                        }
                    }
                }
                #[cfg(feature = "inspect")]
                crate::inspect::InspectService::start_listening();

                #[cfg(feature = "ui-tests")]
                Self::spawn_test_autorun();
            }

            #[cfg(wasm)]
            crate::assets::start_boot_preload();

            #[cfg(all(wasm, feature = "inspect"))]
            crate::inspect::web_transport::start_if_requested();

            #[cfg(all(wasm, feature = "ui-tests"))]
            Self::spawn_test_autorun();

            UIManager::keymap().add(UIManager::root_view(), 'i', || {
                fn call_inspect(mut view: WeakView) {
                    view.__internal_inspect();
                    for sub in view.subviews() {
                        call_inspect(sub.weak());
                    }
                }

                call_inspect(UIManager::root_view());
            });

            crate::app::app().after_launch();

            #[cfg(all(desktop, feature = "updater"))]
            crate::system::UpdateState::check_after_launch();

            #[cfg(not_wasm)]
            crate::deps::hreads::spawn(async {
                debug!("window ready");
                WINDOW_READY.lock().trigger(());
            });
        });
    }

    fn update(&mut self) {
        UIManager::free_deleted_views();
        invoke_dispatched();
        #[cfg(feature = "scene")]
        SceneDrawer::update();
        #[cfg(feature = "level")]
        LevelDrawer::update();
        ScreenKeyboard::update();
        UIDrawer::update();
        // A hidden `VideoView` gets no update, its element is hidden here.
        #[cfg(all(wasm, feature = "video"))]
        crate::video::hide_unplaced();
        // After layout, so a row that replaced the dead hovered one, or a
        // row a scroll moved under the cursor, has its frame when hover
        // re-picks.
        #[cfg(any(desktop, wasm))]
        Hover::after_layout();
        Focus::update();
    }

    fn update_window(&mut self) {
        UIDrawer::update();
        #[cfg(any(desktop, wasm))]
        Hover::after_layout();
        Focus::update();
    }

    #[cfg(any(feature = "scene", feature = "level"))]
    fn prepare(&mut self, encoder: &mut wgpu::CommandEncoder) {
        // A scene and a level draw in the main window only.
        if UIManager::window_resolution().has_no_area() || !slots::is_main() {
            return;
        }

        #[cfg(feature = "scene")]
        SceneDrawer::prepare(encoder);
        #[cfg(feature = "level")]
        LevelDrawer::prepare(encoder);
    }

    fn render(&mut self, frame: &mut RenderFrame) {
        if UIManager::window_resolution().has_no_area() {
            return;
        }
        // The frame starts from the clear color, so with no view it is the
        // privacy cover. A frame drawn into the scene texture still has to
        // reach the screen, the simulator gave a black cover without it.
        if privacy_cover::shown() {
            UIDrawer::present(frame);
            return;
        }

        if slots::is_main() {
            #[cfg(feature = "scene")]
            SceneDrawer::draw(frame.pass());
            #[cfg(feature = "level")]
            LevelDrawer::draw(frame.pass());
        }
        UIDrawer::draw(frame);
    }

    fn damage(&mut self) -> Damage {
        let damage = damage::of_frame();
        if privacy_cover::shown() {
            return Damage::Whole("the privacy cover");
        }
        damage
    }

    fn needs_sampleable_frame(&self) -> bool {
        UIDrawer::needs_sampleable_frame()
    }

    fn resize(&mut self, inner_pos: Point, outer_pos: Point, inner_size: Size, outer_size: Size) {
        UIManager::set_scale(UIManager::display_scale());
        UIManager::root_view().resize_root(inner_pos, outer_pos, inner_size, outer_size, UIManager::scale());

        if !slots::is_main() {
            self.update_window();
            return;
        }

        #[cfg(feature = "level")]
        LevelManager::set_scale(UIManager::display_scale());
        UIEvents::size_changed().trigger(());
        if let Some(class) = crate::ui::width_class::changed_to(UIManager::root_view().width()) {
            UIEvents::width_class_changed().trigger(class);
        }
        self.update();
    }

    fn mouse_moved(&mut self, position: Point) -> bool {
        *CURSOR_POSITION.get_mut() = position;
        Input::process_touch_event(Touch {
            id: 1,
            position,
            event: TouchEvent::Moved,
            button: MouseButton::Left,
            source: TouchSource::Mouse,
        })
    }

    fn mouse_event(&mut self, state: ElementState, button: MouseButton) -> bool {
        Input::process_touch_event(Touch {
            id: 1,
            position: **CURSOR_POSITION,
            event: state.into(),
            button,
            source: TouchSource::Mouse,
        })
    }

    fn mouse_scroll(&mut self, delta: Point) {
        Input::on_wheel(delta);
    }

    fn pinch(&mut self, growth: f32, phase: TouchPhase) {
        Input::on_trackpad_pinch(growth, phase);
    }

    fn mouse_motion(&mut self, delta: Point) {
        Cursor::add_motion(delta);
    }

    fn cursor_left(&mut self) {
        Hover::clear();
    }

    /// A window that lost focus cannot hold the mouse, another app has
    /// it now.
    fn focus_changed(&mut self, focused: bool) {
        if !focused {
            Cursor::release();
            // The release of a button held while focus left goes to
            // the other app, it would stay held here for good.
            crate::ui::Mouse::clear();
        }
    }

    fn touch_event(&mut self, touch: winit::event::Touch) -> bool {
        if Platform::TVOS {
            self.remote_surface(&touch);
            return true;
        }

        let event = match touch.phase {
            TouchPhase::Started => TouchEvent::Began,
            TouchPhase::Moved => TouchEvent::Moved,
            TouchPhase::Ended | TouchPhase::Cancelled => TouchEvent::Ended,
        };

        Input::process_touch_event(Touch {
            id: self.engine_touch_id(touch.id, event),
            position: (touch.location.x, touch.location.y).into(),
            event,
            button: MouseButton::Left,
            source: TouchSource::Finger,
        })
    }

    fn key_event(&mut self, event: KeyEvent) {
        let code = match event.physical_key {
            PhysicalKey::Code(code) => winit_keys::code(code),
            PhysicalKey::Unidentified(_) => None,
        };
        let named = match &event.logical_key {
            Key::Named(key) => winit_keys::named_key(*key).map(back_as_escape),
            _ => None,
        };

        if let Some(code) = code {
            crate::ui::Keys::set(code, event.state.is_pressed());
        }

        if !event.state.is_pressed() {
            if let Some(key) = named {
                Input::on_key_up(key);
            }
            return;
        }

        #[cfg(feature = "bug-report")]
        if let Some(code) = code {
            use crate::bug_report::InputRing;

            InputRing::record(code);

            // The browser keeps Cmd+Shift+R as its hard reload, the page
            // never sees it, see `install_reload_shortcut_listener`.
            #[cfg(not_wasm)]
            {
                let modifiers = InputRing::modifiers();

                if code == crate::ui::Code::KeyR
                    && modifiers.shift()
                    && (modifiers.ctrl() || modifiers.meta())
                {
                    crate::bug_report::BugReport::open();
                }
            }
        }

        // The play and pause button of the remote of an Apple TV comes as a
        // key. On a Mac the system takes that key and sends a media command,
        // so an app reads it the same way on both.
        #[cfg(tvos)]
        if named == Some(NamedKey::MediaPlayPause) {
            crate::system::deliver_media_command(crate::system::MediaCommand::Toggle);
            return;
        }

        if let Some(key) = named
            && Input::on_key(key)
        {
            return;
        }

        if let Some(text) = event.logical_key.to_text() {
            let typed = text.chars().last().unwrap();
            Input::on_char(typed, latin_candidate(typed, code, system_latin(&event)));
        } else if matches!(event.logical_key, Key::Dead(_))
            && Input::modifiers().alt()
            && let Some(latin) = key_latin(code, system_latin(&event))
        {
            Input::on_dead_key(latin);
        }
    }

    fn modifiers_changed(&mut self, modifiers: winit::event::Modifiers) {
        let modifiers = winit_keys::modifiers(modifiers.state());
        Input::set_modifiers(modifiers);
        #[cfg(feature = "bug-report")]
        crate::bug_report::InputRing::set_modifiers(modifiers);
    }

    fn hovered_file(&mut self, path: PathBuf) {
        UIManager::trigger_hover_file(path);
    }

    fn hovered_file_cancelled(&mut self) {
        UIManager::trigger_hover_file_end();
    }

    fn dropped_file(&mut self, path: PathBuf) {
        UIManager::trigger_drop_file(path);
    }

    fn theme_changed(&mut self, theme: OsTheme) {
        info!("The system theme is {theme:?} now");
        Theme::set_system(theme.into());
    }
}

/// The Latin letter the system gives the physical key, for a binding while
/// the layout types other letters. Only the desktop systems tell it.
fn system_latin(event: &KeyEvent) -> Option<char> {
    #[cfg(desktop)]
    return event.latin_key().and_then(|key| key.chars().next());
    #[cfg(not(desktop))]
    {
        _ = event;
        None
    }
}

/// The Back key of a remote or of a keyboard with media keys does what
/// Escape does on a desktop, it closes the modal or the screen on top.
fn back_as_escape(key: NamedKey) -> NamedKey {
    match key {
        NamedKey::GoBack | NamedKey::BrowserBack => NamedKey::Escape,
        key => key,
    }
}
