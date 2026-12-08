//! Windows sends `WM_DISPLAYCHANGE` to every top level window when the
//! screens change. A hidden window of the main thread takes it, its
//! messages come through the loop of winit.

use std::{
    mem::zeroed,
    ptr::{null, null_mut},
    sync::OnceLock,
};

use anyhow::{Result, bail};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, RegisterClassW, WM_DISPLAYCHANGE, WNDCLASSW, WS_OVERLAPPED,
        },
    },
    w,
};

pub(super) fn start() -> Result<()> {
    make_window()?;
    Ok(())
}

/// A hidden top level window, a window with no parent, since a message
/// only window gets no message sent to every window.
fn make_window() -> Result<HWND> {
    static CLASS: OnceLock<bool> = OnceLock::new();
    // SAFETY: the module of this process.
    let instance = unsafe { GetModuleHandleW(null()) };
    let registered = *CLASS.get_or_init(|| {
        // SAFETY: a plain C struct, every field is valid as zeros.
        let mut class: WNDCLASSW = unsafe { zeroed() };
        class.lpfnWndProc = Some(window_proc);
        class.hInstance = instance;
        class.lpszClassName = w!("HilenScreenWatch");
        // SAFETY: the class is filled above, its name is a static text.
        unsafe { RegisterClassW(&raw const class) != 0 }
    });
    if !registered {
        bail!("Windows did not register the window class of the screen watch");
    }
    // SAFETY: the class is registered above. No style makes it visible.
    let window = unsafe {
        CreateWindowExW(
            0,
            w!("HilenScreenWatch"),
            w!("Screen watch"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        bail!("Windows made no window for the screen watch");
    }
    Ok(window)
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == WM_DISPLAYCHANGE {
        super::changed("Windows sent WM_DISPLAYCHANGE");
        return 0;
    }
    // SAFETY: the arguments of this call, as Windows gave them.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

#[cfg(test)]
mod test {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use serial_test::serial;
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyWindow, SendMessageW, WM_DISPLAYCHANGE};

    use super::make_window;
    use crate::{
        deps::{
            hreads::{invoke_dispatched, set_current_thread_as_main},
            refs::Own,
        },
        window::Display,
    };

    #[test]
    #[serial]
    fn wm_displaychange_reaches_the_subscriber_on_the_main_thread() {
        set_current_thread_as_main();
        let listener = Own::new(1_u8);
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = calls.clone();
        Display::on_change(listener.weak(), move || {
            counter.fetch_add(1, Ordering::Relaxed);
        });

        let window = make_window().expect("a window for the test");
        // SAFETY: a window of this thread, the call runs its window proc.
        unsafe { SendMessageW(window, WM_DISPLAYCHANGE, 32, 0) };
        assert_eq!(
            calls.load(Ordering::Relaxed),
            0,
            "the call waits for a turn of the loop"
        );
        invoke_dispatched();
        assert_eq!(calls.load(Ordering::Relaxed), 1);

        // SAFETY: the window made above, nothing else holds it.
        assert_ne!(unsafe { DestroyWindow(window) }, 0);
    }
}
