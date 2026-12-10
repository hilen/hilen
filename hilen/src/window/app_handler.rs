use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(not_wasm)]
use std::{process::exit, thread::sleep, time::Duration};

use log::{debug, error};
use plat::Platform;
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, MouseScrollDelta, TouchPhase, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{KeyCode, PhysicalKey},
    window::WindowId,
};

use crate::{
    deps::{hreads::invoke_dispatched, refs::main_lock::MainLock},
    frame_time,
    gm::LossyConvert,
    system::app_activity::{self, ActivityChange},
    ui::{Cursor, Input, UIManager, privacy_cover},
    window::{Window, WindowEvents, frame_control, state::State, sync_fullscreen, winit_keys},
};

/// Runs the queued callbacks in a turn of the loop that draws no frame, in
/// a paused app or behind another window. A frame frees the removed views
/// before its callbacks, so this does too. Without it a removed view lived
/// until the next frame, and a timer of a removed page still found its page.
fn run_queued() {
    UIManager::free_deleted_views();
    invoke_dispatched();
}

static APP_HANDLER: MainLock<Option<AppHandler>> = MainLock::new();

/// The winit window once the app has one, `None` before that and in a
/// headless run. On the main thread.
#[cfg(any(desktop, wasm))]
pub(crate) fn ready_winit_window() -> Option<&'static winit::window::Window> {
    let AppHandlerState::Ready(window) = &APP_HANDLER.get_mut().as_ref()?.state else {
        return None;
    };
    window.screen.winit_window()
}

/// What the event loop delivers through its user event channel.
pub(crate) enum UserEvent {
    /// The GPU window finished async setup on a worker and is ready to install.
    /// Boxed because it dwarfs the other variant.
    WindowReady(Box<Window>),
    /// An extra window of this slot waits to be made, see `AppWindow::open`.
    #[cfg(not_wasm)]
    OpenWindow(usize),
    /// A nudge that only exists to wake the loop from `ControlFlow::Wait` when
    /// background work queued a main thread callback. Handled by drawing a
    /// frame in `about_to_wait`, so the handler itself does nothing. Wasm
    /// polls every iteration and never waits, so it has no wake.
    #[cfg(not_wasm)]
    Wake,
}

#[allow(clippy::large_enum_variant)]
enum AppHandlerState {
    Ready(Window),
    Init(Option<EventLoopProxy<UserEvent>>),
}

impl AppHandlerState {
    fn ready(&self) -> bool {
        !self.not_ready()
    }

    fn not_ready(&self) -> bool {
        matches!(self, Self::Init(_))
    }
}

pub struct AppHandler {
    state:                       AppHandlerState,
    pub(crate) te_window_events: Box<dyn WindowEvents>,
    pub(crate) close:            AtomicBool,
}

impl AppHandler {
    fn mouse_wheel(&mut self, delta: MouseScrollDelta, phase: TouchPhase) {
        if let Some(points) = Input::wheel_points(delta, phase) {
            self.te_window_events.mouse_scroll(points);
        }
    }

    pub(crate) fn new(
        app: impl WindowEvents + 'static,
        event_loop: &EventLoop<UserEvent>,
    ) -> &'static mut Self {
        let handler = APP_HANDLER.get_mut();

        *handler = Some(Self {
            state:            AppHandlerState::Init(Some(event_loop.create_proxy())),
            te_window_events: Box::new(app),
            close:            AtomicBool::new(false),
        });

        handler.as_mut().expect("Failed to get handler")
    }
}

impl AppHandler {
    /// Run without a window, an event loop or a display. Frames render to an
    /// offscreen texture in a plain loop until [`Window::close`] is called.
    #[cfg(not_wasm)]
    pub(crate) fn run_headless(app: impl WindowEvents + 'static, size: crate::gm::flat::Size<u32>) {
        let handler = APP_HANDLER.get_mut();

        *handler = Some(Self {
            state:            AppHandlerState::Init(None),
            te_window_events: Box::new(app),
            close:            AtomicBool::new(false),
        });

        let handler = handler.as_mut().expect("Failed to get handler");

        let window = match crate::deps::hreads::unasync(Window::create_headless(size)) {
            Ok(window) => window,
            Err(err) => {
                error!("Fatal: could not create headless window: {err:?}");
                eprintln!("Fatal: could not create headless window: {err:?}");
                exit(1);
            }
        };

        handler.state = AppHandlerState::Ready(window);
        handler.te_window_events.window_ready();

        while !handler.close.load(Ordering::Relaxed) {
            // A held loop has no frame to pace it.
            if frame_control::holding() {
                sleep(Duration::from_millis(1));
            }
            Self::frame();
            crate::window::extra::headless_frames();
        }

        crate::app::quit();
    }

    /// One turn of the frame loop. A paused app, see
    /// `frame_control::holding`, runs only the queued callbacks and draws
    /// again for a pending screenshot.
    fn frame() {
        let window = Self::window();

        if frame_control::holding() {
            run_queued();
            if window.state.screenshot_pending() {
                window.state.render();
            }
            return;
        }

        #[cfg(not_wasm)]
        frame_control::pace();
        #[cfg(wasm)]
        if frame_control::page_waits() {
            crate::window::request_frame();
            return;
        }
        frame_control::begin_frame();
        frame_time::begin_frame();
        window.state.update();
        window.state.render();
        frame_time::end_frame();
        frame_control::end_frame();
        // Out of the frame time, it waits for the headset.
        #[cfg(all(windows, feature = "xr"))]
        crate::xr::frame();
    }

    /// Work that needs every frame lives, and the app is not paused.
    fn continuous() -> bool {
        crate::window::continuous_render_active() && !frame_control::holding()
    }

    /// A page asks the browser for the next frame only for a change or for
    /// work that moves, so a still page draws nothing. A worker of the
    /// atomics build cannot ask the browser, so that build asks on every
    /// refresh, and the frame skips itself when nobody wanted it.
    #[cfg(wasm)]
    fn page_wants_frame() -> bool {
        cfg!(target_feature = "atomics") || crate::window::needs_render() || Self::continuous()
    }

    #[cfg(desktop)]
    fn placement_changed() {
        let Some(placement) = Window::placement() else {
            return;
        };
        let minimized = Window::winit_window()
            .and_then(winit::window::Window::is_minimized)
            .unwrap_or(false);
        if crate::window::placement::savable(&placement, minimized) {
            crate::app::app().window_placement_changed(&placement);
        }
    }

    #[cfg(not(desktop))]
    fn placement_changed() {}

    pub(crate) fn close() {
        Self::current().close.store(true, Ordering::Relaxed);
        // An idle or covered window draws no frame, and the flag is read
        // where the loop is about to wait, so wake it once more.
        crate::window::request_frame();
    }

    /// Lets go of the window, with its surface, and of the event loop, for a
    /// hot build that is stopped. The window goes first, winit asks for that.
    /// The handler itself goes last, winit calls it once more on its way out.
    #[cfg(hot)]
    pub(crate) fn stop() {
        let handler = APP_HANDLER.get_mut();

        if let Some(handler) = handler.as_mut() {
            handler.state = AppHandlerState::Init(None);
        }
        crate::window::redraw::clear_wake_proxy();
        winit::platform::ios::detach();

        *handler = None;
    }

    pub fn current() -> &'static mut Self {
        APP_HANDLER
            .get_mut()
            .as_mut()
            .expect("AppHandler has not been initialized yet.")
    }

    /// The window of the current slot, see `window::slots`.
    pub(crate) fn window() -> &'static mut Window {
        #[cfg(not_wasm)]
        {
            let slot = crate::window::slots::current();
            if slot != 0 {
                return crate::window::extra::window_of(slot)
                    .unwrap_or_else(|| panic!("Window {slot} is not up"));
            }
        }
        Self::main_window()
    }

    /// The main window is up, a call that needs it can run. Before it, like
    /// in `App::before_launch`, there is no window to ask.
    pub(crate) fn main_window_up() -> bool {
        APP_HANDLER
            .get_mut()
            .as_ref()
            .is_some_and(|handler| matches!(handler.state, AppHandlerState::Ready(_)))
    }

    pub(crate) fn main_window() -> &'static mut Window {
        let AppHandlerState::Ready(ref mut window) = Self::current().state else {
            panic!("Window is not initialized yet")
        };
        window
    }

    /// The part of a frame that runs once for every window: the removed
    /// views, the queued callbacks and the animations. An extra window runs
    /// it while the main window is covered and draws no frame.
    #[cfg(not_wasm)]
    pub(crate) fn run_shared() {
        run_queued();
        UIManager::commit_animations();
    }
}

impl AppHandler {
    /// A privacy cover that comes on is drawn right here when `draw_cover`
    /// is set, inside the event of the system. The system takes its
    /// picture for the app switcher soon after and draws no frame of the
    /// app on its own for it, see `privacy_cover`.
    fn activity_changed(&self, change: ActivityChange, draw_cover: bool) {
        let covered = privacy_cover::shown();
        app_activity::update(change);
        if !draw_cover || covered || !privacy_cover::shown() {
            return;
        }
        if self.state.not_ready() || frame_control::holding() {
            return;
        }
        let window = Self::window();
        window.state.update();
        window.state.render();
    }

    fn focus_changed(&mut self, focused: bool) {
        // Android takes the focus first, while the surface is still there.
        self.activity_changed(ActivityChange::Focused(focused), true);
        // A link while the app runs comes as a new intent, and the app comes
        // to the front for it.
        #[cfg(target_os = "android")]
        if focused {
            crate::system::links::check_intent();
        }
        self.te_window_events.focus_changed(focused);
    }
}

impl AppHandler {
    /// The GPU window finished its setup and the app gets its first frame.
    fn window_ready(&mut self, window: Window) {
        self.state = AppHandlerState::Ready(window);
        // A `Resized` that arrived while the window was still being set up
        // was dropped, so the recorded size catches up once.
        if let Some(winit_window) = Window::winit_window() {
            Self::window().record_inner_size(winit_window.inner_size());
        }
        self.te_window_events.window_ready();
    }

    /// An event of an extra window, run with its slot current. The app
    /// stays active and keeps its place on the screen, those follow the
    /// main window.
    #[cfg(not_wasm)]
    fn extra_window_event(&mut self, slot: usize, event: WindowEvent) {
        let request_frame = !matches!(event, WindowEvent::RedrawRequested);
        match event {
            WindowEvent::CloseRequested => {
                if let Some(window) = crate::window::AppWindow::of_slot(slot) {
                    window.close();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.te_window_events.mouse_moved((position.x, position.y).into());
            }
            WindowEvent::MouseInput { state, button, .. } => {
                self.te_window_events
                    .mouse_event(winit_keys::element_state(state), winit_keys::mouse_button(button));
            }
            WindowEvent::CursorLeft { .. } => self.te_window_events.cursor_left(),
            WindowEvent::Focused(focused) => {
                self.te_window_events.focus_changed(focused);
                // A Mac closes a popup on a click in another app instead,
                // see `extra_mac::OutsideClicks`.
                #[cfg(not(macos))]
                if focused {
                    crate::window::extra::focus_gained(slot);
                } else {
                    crate::window::extra::focus_lost(slot);
                }
            }
            WindowEvent::Touch(touch) => {
                self.te_window_events.touch_event(touch);
            }
            WindowEvent::MouseWheel { delta, phase, .. } => self.mouse_wheel(delta, phase),
            WindowEvent::PinchGesture { delta, phase, .. } => {
                self.te_window_events.pinch(delta.lossy_convert(), phase);
            }
            WindowEvent::KeyboardInput { event, .. } => self.te_window_events.key_event(event),
            WindowEvent::ModifiersChanged(modifiers) => self.te_window_events.modifiers_changed(modifiers),
            WindowEvent::DroppedFile(path) => self.te_window_events.dropped_file(path),
            WindowEvent::Resized(size) => {
                Self::window().record_inner_size(size);
                State::resize();
                Self::window().state.render();
            }
            WindowEvent::RedrawRequested => crate::window::extra::frame(slot),
            // The main window gets it too and changes the theme of the app.
            WindowEvent::ThemeChanged(theme) => debug!("Window {slot} got the system theme {theme:?}"),
            _ => {}
        }
        if request_frame {
            crate::window::request_frame();
        }
    }
}

impl AppHandler {
    /// A press on an edge of a window with no frame resizes it, no view gets
    /// it, see `title_bar.rs`.
    fn main_mouse_input(&mut self, state: winit::event::ElementState, button: winit::event::MouseButton) {
        if state.is_pressed()
            && button == winit::event::MouseButton::Left
            && crate::window::title_bar::edge_pressed()
        {
            return;
        }
        self.te_window_events
            .mouse_event(winit_keys::element_state(state), winit_keys::mouse_button(button));
    }

    /// An event of the main window.
    fn main_window_event(&mut self, event_loop: &ActiveEventLoop, event: WindowEvent) {
        // Any event other than a redraw can change what is on screen: input,
        // resize, theme, a dropped file. Ask for a frame so the change shows.
        // A redraw already draws, so it must not ask for another or the loop
        // never sleeps.
        let request_frame = self.state.ready() && !matches!(event, WindowEvent::RedrawRequested);

        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::CursorMoved { position, .. } => {
                crate::window::title_bar::pointer_moved(position);
                self.te_window_events.mouse_moved((position.x, position.y).into());
            }
            WindowEvent::MouseInput { state, button, .. } => self.main_mouse_input(state, button),
            WindowEvent::CursorLeft { .. } => {
                self.te_window_events.cursor_left();
            }
            WindowEvent::Focused(focused) => self.focus_changed(focused),
            // Minimized, fully covered or on another desktop. The frame
            // pacing in `about_to_wait` holds every frame while this is on,
            // and the frame this event requests below draws the catch up
            // when the window shows again.
            WindowEvent::Occluded(occluded) => {
                app_activity::update(ActivityChange::Visible(!occluded));
                debug!("Window occluded: {occluded}");
                #[cfg(not_wasm)]
                crate::window::set_occluded(occluded);
            }
            WindowEvent::Touch(touch) => {
                self.te_window_events.touch_event(touch);
            }
            WindowEvent::MouseWheel { delta, phase, .. } => self.mouse_wheel(delta, phase),
            WindowEvent::PinchGesture { delta, phase, .. } => {
                self.te_window_events.pinch(delta.lossy_convert(), phase);
            }
            WindowEvent::KeyboardInput { event, .. } => {
                // A captured mouse takes Escape for itself, see `Cursor`.
                // The press only, the release of that same key arrives
                // after the mouse is free and must not quit.
                if Window::quit_on_escape()
                    && event.state.is_pressed()
                    && !Cursor::captured()
                    && event.physical_key == PhysicalKey::Code(KeyCode::Escape)
                {
                    event_loop.exit();
                }
                self.te_window_events.key_event(event);
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.te_window_events.modifiers_changed(modifiers);
            }
            WindowEvent::HoveredFile(path) => {
                self.te_window_events.hovered_file(path);
            }
            WindowEvent::HoveredFileCancelled => {
                self.te_window_events.hovered_file_cancelled();
            }
            WindowEvent::DroppedFile(path) => {
                self.te_window_events.dropped_file(path);
            }
            WindowEvent::ThemeChanged(theme) => {
                self.te_window_events.theme_changed(theme);
            }
            WindowEvent::Resized(physical_size) => {
                if self.state.not_ready() {
                    return;
                }

                Self::window().record_inner_size(physical_size);
                sync_fullscreen();
                crate::window::title_bar::sync_maximized();
                State::resize();
                Self::placement_changed();

                // Configuring the surface resizes the backing buffer, which
                // clears it. Leaving that for the next frame presents an empty
                // buffer, and a window drag fires resizes far faster than
                // frames, so the app reads as blank the whole time it is
                // dragged. Drawing here means nothing empty is ever shown.
                Self::window().state.render();
            }
            WindowEvent::Moved(_position) => {
                if self.state.not_ready() {
                    return;
                }
                Self::placement_changed();
            }
            WindowEvent::ScaleFactorChanged {
                scale_factor,
                inner_size_writer: _,
            } => {
                debug!("Scale factor: {scale_factor}");
            }
            WindowEvent::RedrawRequested => {
                if self.state.not_ready() {
                    return;
                }

                if self.close.load(Ordering::Relaxed) {
                    event_loop.exit();
                }

                #[cfg(wasm)]
                if crate::web::context_lost() {
                    return;
                }

                // The browser also sends a redraw of its own, and the
                // atomics build ticks on every refresh.
                #[cfg(wasm)]
                if !(crate::window::take_needs_render() || Self::continuous()) {
                    return;
                }

                Self::frame();

                #[cfg(not_wasm)]
                crate::window::frame_drawn(Self::continuous());
            }
            _ => {}
        }

        if request_frame {
            crate::window::request_frame();
        }
    }
}

impl ApplicationHandler<UserEvent> for AppHandler {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        app_activity::update(ActivityChange::Resumed(true));
        #[cfg(target_os = "android")]
        crate::system::links::check_intent();
        if let AppHandlerState::Init(proxy) = &mut self.state
            && let Some(proxy) = proxy.take()
        {
            let mut win_attr = winit::window::Window::default_attributes();

            #[cfg(not_wasm)]
            {
                win_attr = win_attr.with_title("hilen");
                // The app lives in the tray, its main window never shows.
                if crate::window::tray_only() {
                    win_attr = win_attr.with_visible(false);
                }
                win_attr = crate::window::title_bar::attributes(win_attr);
                #[cfg(linux)]
                {
                    win_attr = crate::window::dock_entry::attributes(win_attr);
                }
            }

            #[cfg(wasm)]
            {
                use winit::platform::web::WindowAttributesExtWebSys;
                win_attr = win_attr.with_append(true);
            }

            let window = event_loop.create_window(win_attr).expect("create window err.");
            #[cfg(not_wasm)]
            crate::window::title_bar::created(&window);

            #[cfg(wasm)]
            {
                use winit::platform::web::WindowExtWebSys;
                crate::web::keep_canvas(window.canvas());
            }

            let render_size = if Platform::IOS {
                window.outer_size()
            } else {
                window.inner_size()
            };

            crate::deps::hreads::block_on(async move {
                if let Err(err) = Window::start_internal(render_size, window, proxy).await {
                    error!("Fatal: could not start engine window: {err:?}");

                    // The page stays alive with its fallback content, there
                    // is nothing to exit in a browser.
                    #[cfg(wasm)]
                    crate::web::drop_canvas();

                    // fern logging can be swallowed on iOS, so also print to
                    // stderr. Exit instead of panicking. A panic here unwinds
                    // across the Objective-C run loop and turns into an
                    // opaque EXC_BAD_ACCESS.
                    #[cfg(not_wasm)]
                    {
                        eprintln!("Fatal: could not start engine window: {err:?}");
                        exit(1);
                    }
                }
            });
        }
    }

    #[cfg(wasm)]
    fn user_event(&mut self, _: &ActiveEventLoop, event: UserEvent) {
        let UserEvent::WindowReady(window) = event;
        self.window_ready(*window);
    }

    #[cfg(not_wasm)]
    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::WindowReady(window) => self.window_ready(*window),
            UserEvent::OpenWindow(slot) => crate::window::extra::create(slot, event_loop),
            // Waking the loop was the whole point. `about_to_wait` runs right
            // after this and draws a frame because a redraw was requested.
            // A covered window draws no frame, and a frame is where queued
            // callbacks run, so they run here instead. Else a background
            // thread blocked in `from_main` waits until the window shows.
            UserEvent::Wake => {
                if crate::window::occluded() {
                    run_queued();
                }
            }
        }
    }

    /// `applicationWillResignActive` on iOS, the first event of a lock or
    /// an app switch. On Android the surface goes away here, so nothing
    /// can be drawn any more.
    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        self.activity_changed(ActivityChange::Resumed(false), Platform::IOS);
    }

    /// The last call of the event loop, on every way out: the close
    /// button, `AppRunner::stop`, and Cmd+Q on macOS, where winit sends it
    /// from `applicationWillTerminate` and the process then ends without
    /// a return from `run_app`. iOS sends it from its own
    /// `applicationWillTerminate`, and a hot build at the stop of a
    /// generation.
    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        crate::app::quit();
        #[cfg(desktop)]
        crate::window::placement_store::flush();
    }

    fn device_event(&mut self, _event_loop: &ActiveEventLoop, _device_id: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event {
            self.te_window_events.mouse_motion((delta.0, delta.1).into());
        }
    }

    #[cfg(not_wasm)]
    fn window_event(&mut self, event_loop: &ActiveEventLoop, window_id: WindowId, event: WindowEvent) {
        if let Some(slot) = crate::window::extra::slot_of_id(window_id) {
            crate::window::slots::within(slot, || self.extra_window_event(slot, event));
            return;
        }
        // An extra window that just closed can still get an event, like a
        // close request, which would quit the app in the main window.
        let main_id = match &self.state {
            AppHandlerState::Ready(window) => window.screen.winit_window().map(winit::window::Window::id),
            AppHandlerState::Init(_) => None,
        };
        if main_id.is_some_and(|main_id| main_id != window_id) {
            debug!("An event of the closed window {window_id:?} is dropped: {event:?}");
            return;
        }
        self.main_window_event(event_loop, event);
    }

    #[cfg(wasm)]
    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        self.main_window_event(event_loop, event);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.not_ready() {
            return;
        }

        if self.close.load(Ordering::Relaxed) {
            event_loop.exit();
            return;
        }

        let Some(window) = Window::winit_window() else {
            return;
        };

        #[cfg(not_wasm)]
        {
            // A covered window draws no frame, the frame is where queued
            // callbacks run. Work queued on the main thread outside an event
            // of winit, like a global key, wakes nothing, so it runs here.
            if crate::window::occluded() {
                run_queued();
            }
            let continuous = Self::continuous();
            let needs_render = crate::window::take_needs_render();
            // An extra window covers the main one or stands next to it, it
            // draws for the same changes whether the main one shows or not.
            let extras = crate::window::extra::any_open();
            if extras && (needs_render || continuous) {
                crate::window::extra::request_redraws();
            }
            let flow = crate::window::frame_pacing(
                crate::window::visibility(
                    Self::window().state.screenshot_pending() || frame_control::offscreen_wanted(),
                ),
                continuous,
                needs_render,
                crate::window::Pacer::of_platform(),
            );
            let Some(flow) = flow else {
                event_loop.set_control_flow(if extras && continuous {
                    ControlFlow::Poll
                } else {
                    ControlFlow::Wait
                });
                return;
            };
            event_loop.set_control_flow(flow);
        }

        // Wait, not Poll. A redraw asked below arms 1 rAF, so the loop is
        // paced by the display while something moves. Poll spins the
        // runner through scheduler.postTask between frames, and Firefox
        // starves rAF under that flood, freezing the app.
        #[cfg(wasm)]
        {
            event_loop.set_control_flow(ControlFlow::Wait);
            if !Self::page_wants_frame() {
                return;
            }
        }

        window.request_redraw();
    }
}
