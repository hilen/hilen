use winit::event_loop::{ControlFlow, EventLoop};

use crate::{
    App, AppRunner,
    app::hilen_create_app,
    window::{AppHandler, UserEvent},
};

/// Names a symbol in the `ctor` crate so a linker keeps that crate's object.
///
/// `#[view]` registers a test through a `ctor`, which only writes an entry
/// into a linker section. A single initializer inside the `ctor` crate walks
/// that section and calls the entries, and it returns without a word when its
/// guard is missing. iOS links an app against `libdemo.a`, and a linker
/// loads an archive member only to resolve an undefined symbol. Nothing named
/// the guard, which is reachable only through section boundary symbols, so the
/// member stayed out of the link. The initializer never made it into the app
/// and every test registration was dropped in silence. This reference is that
/// undefined symbol.
fn keep_ctor_linked() {
    // Only apple targets collect constructors into a guarded section. ELF
    // targets run them natively through `.init_array`, and the guard symbol
    // does not exist there.
    #[cfg(target_vendor = "apple")]
    std::hint::black_box(&crate::__internal_macro_deps::ctor::collect::GUARD_ATOMIC);
}

#[cfg(target_arch = "wasm32")]
fn run_app(event_loop: EventLoop<UserEvent>, app: &'static mut AppHandler) {
    // Runs the app async via the browsers event loop
    use winit::platform::web::EventLoopExtWebSys;
    crate::deps::hreads::spawn(async move {
        event_loop.spawn_app(app);
    });
}

#[cfg(all(not(target_arch = "wasm32"), not(hot)))]
fn run_app(event_loop: EventLoop<UserEvent>, app: &mut AppHandler) {
    event_loop.run_app(app).expect("Event loop failed");
}

/// A hot build is started by a loader that owns `UIApplicationMain`, so the
/// event loop hooks into the running app and this returns.
#[cfg(hot)]
fn run_app(event_loop: EventLoop<UserEvent>, app: &'static mut AppHandler) {
    use winit::platform::ios::EventLoopExtIOSAttach;

    event_loop.run_app_attached(app);
}

#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub extern "C" fn hilen_start_app() -> std::ffi::c_int {
    #[allow(unused_unsafe)]
    hilen_start_with_app(unsafe { hilen_create_app() })
}

/// Handed over from `android_main`. The event loop takes a clone; system
/// services retain access to the activity for requests such as window flags.
#[cfg(target_os = "android")]
pub(crate) static ANDROID_APP: crate::__internal_macro_deps::Mutex<Option<crate::AndroidApp>> =
    crate::__internal_macro_deps::Mutex::new(None);

#[cfg(target_os = "android")]
pub fn hilen_start_app(android_app: crate::AndroidApp) -> std::ffi::c_int {
    crate::filesystem::set_android_app(android_app.clone());
    ANDROID_APP.lock().replace(android_app);
    #[allow(unused_unsafe)]
    hilen_start_with_app(unsafe { hilen_create_app() })
}

pub(crate) fn hilen_start_with_app(app: Box<dyn App>) -> std::ffi::c_int {
    start_with_app(app, false)
}

/// Run without a window or a display. Frames render to an offscreen texture.
#[cfg(not_wasm)]
pub(crate) fn hilen_start_with_app_headless(app: Box<dyn App>) -> std::ffi::c_int {
    start_with_app(app, true)
}

/// The data folder exists and is the `OnDisk` root before the app runs any
/// code of its own, so an app with no setup stores in the right place.
#[cfg(not_wasm)]
fn prepare_storage() {
    use std::fs::create_dir_all;

    use crate::{filesystem::Paths, store::OnDisk};

    let dir = Paths::storage();
    if let Err(err) = create_dir_all(&dir) {
        log::error!("Failed to create the data folder {}: {err}", dir.display());
    }
    log::info!("Data folder: {}", dir.display());
    // Secrets are filed under the name of the data folder, the project name
    // on desktop. A test runner has no project name and gets the name of its
    // temp folder.
    #[cfg(feature = "secrets")]
    if let Some(name) = dir.file_name() {
        crate::store::SecretStore::set_service(name.to_string_lossy().trim_start_matches('.'));
    }

    OnDisk::<()>::set_root_path(dir);
}

/// A start with a link that another copy of the app took ends here, before
/// the app runs any code of its own.
#[cfg(desktop)]
fn start_desktop_links(headless: bool) {
    if !headless && !crate::filesystem::Paths::test_storage() && !crate::window::placement_store::test_env() {
        crate::system::links::start_desktop();
    }
}

/// What a page listens to in the browser, around the canvas.
#[cfg(wasm)]
fn install_page_listeners() {
    crate::system::install_popstate_listener();
    crate::system::links::receive_start_url();
    crate::web::install_reload_shortcut_listener();
    crate::web::install_pointer_lock_listener();
    crate::web::install_file_drop_listener();
    crate::web::install_tv_back_listener();
    crate::web::install_wheel_listener();
}

/// The future is 'static, so it resolves on the browser loop while the app
/// starts, and reporting turns on when it lands.
#[cfg(all(wasm, feature = "bug-report"))]
fn start_web_reports(app: &dyn App) {
    let sentry_url = app.sentry_url();
    crate::deps::hreads::spawn(async move {
        match sentry_url.await {
            Ok(Some(url)) => crate::bug_report::set_dsn(&url),
            Ok(None) => {}
            Err(err) => log::warn!("Failed to get sentry URL: {err}"),
        }
    });
}

/// The event loop of a desktop or a page. An app in the tray hides its main
/// window, and a Mac starts it as an accessory, with no Dock icon and no menu
/// of its own.
#[cfg(not(target_os = "android"))]
fn desktop_event_loop(app: &dyn App) -> EventLoop<UserEvent> {
    let tray_only = app.tray_only();
    if tray_only {
        log::info!("The app lives in the tray, its main window stays hidden");
        #[cfg(all(feature = "tray", desktop))]
        crate::window::set_tray_only();
    }

    #[cfg(all(feature = "tray", macos))]
    {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};

        let mut builder = EventLoop::<UserEvent>::with_user_event();
        if tray_only {
            builder.with_activation_policy(ActivationPolicy::Accessory);
        }
        builder.build().unwrap()
    }
    #[cfg(not(all(feature = "tray", macos)))]
    EventLoop::<UserEvent>::with_user_event().build().unwrap()
}

fn start_with_app(app: Box<dyn App>, headless: bool) -> std::ffi::c_int {
    fn start(app: Box<dyn App>, headless: bool) {
        keep_ctor_linked();
        crate::deps::hreads::set_current_thread_as_main();

        #[cfg(not_wasm)]
        prepare_storage();

        #[cfg(desktop)]
        crate::window::placement_store::open(headless);

        #[cfg(desktop)]
        start_desktop_links(headless);

        app.before_launch();

        // After `before_launch`, so an app that turns the system fallback
        // off never walks the font folders.
        crate::ui::Font::prepare_system_fallback();

        #[cfg(not_wasm)]
        if headless {
            use crate::gm::LossyConvert;

            let size = app.initial_size().lossy_convert();
            AppHandler::run_headless(AppRunner::new(app), size);
            return;
        }

        #[cfg(wasm)]
        let _ = headless;

        #[cfg(not(target_os = "android"))]
        let event_loop = desktop_event_loop(&*app);

        #[cfg(target_os = "android")]
        let event_loop = {
            use winit::platform::android::EventLoopBuilderExtAndroid;
            EventLoop::<UserEvent>::with_user_event()
                .with_android_app(ANDROID_APP.lock().as_ref().expect("AndroidApp is not set").clone())
                .build()
                .unwrap()
        };

        // The loop sleeps until an event or a requested frame, so an idle
        // screen costs no CPU. Background work wakes the loop through the
        // dispatch waker. A page asks the browser for its frame the same way.
        #[cfg(not_wasm)]
        {
            event_loop.set_control_flow(ControlFlow::Wait);
            crate::window::set_wake_proxy(event_loop.create_proxy());
        }
        #[cfg(wasm)]
        {
            event_loop.set_control_flow(ControlFlow::Poll);
            install_page_listeners();
        }
        crate::deps::hreads::set_dispatch_waker(crate::window::request_frame);

        crate::system::install_platform_handlers();

        let app = AppHandler::new(AppRunner::new(app), &event_loop);
        run_app(event_loop, app);

        #[cfg(linux)]
        crate::window::wsl::theme::stop();
    }

    #[cfg(feature = "inspect")]
    crate::inspect::InspectService::record_app_start();

    let headless = headless || std::env::var("HILEN_HEADLESS").is_ok();

    #[cfg(not_wasm)]
    AppRunner::setup_log(app.log_targets(), app.log_files_kept());

    #[cfg(linux)]
    crate::window::wsl::prepare();

    #[cfg(any(desktop, target_os = "android"))]
    crate::panic_log::install();

    #[cfg(target_os = "ios")]
    {
        crate::ios_log::set_panic_hook();
        crate::ios_log::set_exception_logger();
    }

    #[cfg(wasm)]
    {
        // Panics go to console.error and, under a test driver, to its
        // `/te-panic` endpoint, since the driver has no console access.
        crate::web::install_panic_hook();
        crate::web_log::init(app.log_targets());

        log::info!("Hello from wasm");

        if let Some(path) = app.visit_report_path() {
            crate::web_visit::start(path);
        }

        #[cfg(feature = "bug-report")]
        start_web_reports(std::ops::Deref::deref(&app));
    }

    #[cfg(wasm)]
    {
        start(app, headless);
    }

    #[cfg(hot)]
    {
        #[cfg(feature = "net")]
        crate::deps::netrun::tls::install_provider();
        #[cfg(feature = "bug-report")]
        crate::hot::enter_runtime(std::ops::Deref::deref(&app));
        #[cfg(not(feature = "bug-report"))]
        crate::hot::enter_runtime();

        start(app, headless);
    }

    #[cfg(all(not_wasm, not(hot)))]
    {
        let rt = tokio::runtime::Runtime::new().unwrap();

        // Sentry builds a reqwest client and apps build their own in
        // `before_launch`, so the process default has to be in place before
        // both, not only before the engine's first request.
        #[cfg(feature = "net")]
        crate::deps::netrun::tls::install_provider();

        rt.block_on(async {
            #[cfg(feature = "bug-report")]
            let sentry_guard = AppRunner::setup_sentry(std::ops::Deref::deref(&app)).await;

            start(app, headless);

            #[cfg(feature = "bug-report")]
            drop(sentry_guard);
        });
    }

    0
}

#[cfg(all(test, desktop))]
mod test {
    use std::fs::remove_dir_all;

    use anyhow::Result;
    use serial_test::serial;

    use crate::{app_starter::prepare_storage, filesystem::Paths, store::OnDisk};

    /// The step the starter runs before `before_launch`. An app that sets
    /// no root of its own must find its settings in the data folder, never
    /// in the working directory.
    #[test]
    #[serial(on_disk_root)]
    fn the_data_folder_exists_and_is_the_on_disk_root_before_the_app_runs() -> Result<()> {
        Paths::use_test_storage();
        let dir = Paths::storage();
        if dir.exists() {
            remove_dir_all(&dir)?;
        }

        prepare_storage();

        assert!(dir.is_dir(), "{} was not created", dir.display());
        let stored: OnDisk<u32> = OnDisk::new("prepare_storage_test.json");
        stored.set(7_u32);
        assert!(dir.join("prepare_storage_test.json").is_file());
        assert_eq!(stored.get(), Some(7));
        stored.reset();
        Ok(())
    }
}
