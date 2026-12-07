//! The icon in the tray of Windows, through the shell. Each icon has a hidden
//! window of its own that takes the messages of the tray.

use std::{
    collections::HashMap,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    sync::{
        OnceLock,
        atomic::{AtomicU32, Ordering},
    },
};

use anyhow::{Result, bail};
use log::{debug, warn};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        System::{
            LibraryLoader::GetModuleHandleW,
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        },
        UI::{
            Shell::{
                NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, NOTIFYICONIDENTIFIER,
                Shell_NotifyIconGetRect, Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                CreateIcon, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, GetCursorPos, HICON,
                RegisterClassW, RegisterWindowMessageW, SetForegroundWindow, WM_LBUTTONUP, WM_RBUTTONUP,
                WM_USER, WNDCLASSW, WS_OVERLAPPED,
            },
        },
    },
    w,
};

use super::{TrayClick, clicked, place::to_points, tinted_glyph};
use crate::{
    deps::refs::main_lock::MainLock,
    gm::{
        LossyConvert,
        flat::{Point, Rect},
    },
    window::Display,
};

/// The message the tray sends to the window of an icon.
const TRAY_MESSAGE: u32 = WM_USER + 1;
/// The 1 icon of each window.
const ICON_ID: u32 = 1;

/// The icon of each window by its handle, so the window can put it up again
/// when Explorer starts again.
static ICONS: MainLock<HashMap<isize, Entry>> = MainLock::new();
/// The message Explorer sends to every window when it starts again with an
/// empty tray.
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

struct Entry {
    id:   u64,
    data: NOTIFYICONDATAW,
}

pub(super) struct NotifyIcon {
    window: HWND,
    icon:   HICON,
}

impl NotifyIcon {
    pub(super) fn new(id: u64, png: &[u8], tooltip: &str) -> Result<Self> {
        let color = if light_taskbar() {
            [0, 0, 0]
        } else {
            [255, 255, 255]
        };
        let (width, height, pixels) = tinted_glyph(png, color)?;
        let icon = make_icon(width, height, pixels)?;
        let window = make_window()?;

        // SAFETY: a plain C struct, every field is valid as zeros.
        let mut data: NOTIFYICONDATAW = unsafe { zeroed() };
        data.cbSize = u32::try_from(size_of::<NOTIFYICONDATAW>())?;
        data.hWnd = window;
        data.uID = ICON_ID;
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.uCallbackMessage = TRAY_MESSAGE;
        data.hIcon = icon;
        // The last unit stays 0, the end of the text.
        for (unit, char) in data.szTip.iter_mut().zip(tooltip.encode_utf16().take(127)) {
            *unit = char;
        }

        // SAFETY: `data` is filled above and names a window of this thread.
        if unsafe { Shell_NotifyIconW(NIM_ADD, &raw const data) } == 0 {
            // SAFETY: both were made above and nothing else holds them.
            unsafe {
                DestroyWindow(window);
                DestroyIcon(icon);
            }
            bail!("The shell did not take the tray icon");
        }
        ICONS.get_mut().insert(window as isize, Entry { id, data });
        Ok(Self { window, icon })
    }

    pub(super) fn remove(&mut self) {
        if let Some(entry) = ICONS.get_mut().remove(&(self.window as isize)) {
            // SAFETY: the icon of this window, put up in `new`.
            if unsafe { Shell_NotifyIconW(NIM_DELETE, &raw const entry.data) } == 0 {
                warn!("The shell did not take tray icon {} away", entry.id);
            }
        }
        // SAFETY: both were made in `new` and nothing else holds them.
        unsafe {
            DestroyWindow(self.window);
            DestroyIcon(self.icon);
        }
    }
}

/// The taskbar is light, the Windows setting for the colors of the system.
fn light_taskbar() -> bool {
    let mut value: u32 = 0;
    let mut size = u32::try_from(size_of::<u32>()).unwrap_or(4);
    // SAFETY: the value is a DWORD and `size` holds the size of `value`.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut value).cast(),
            &raw mut size,
        )
    };
    status == 0 && value == 1
}

/// An icon from RGBA pixels. Windows wants them as BGRA, and a mask in
/// which a pixel with no alpha is 1.
fn make_icon(width: u32, height: u32, mut pixels: Vec<u8>) -> Result<HICON> {
    let mut mask = Vec::with_capacity(pixels.len() / 4);
    for pixel in pixels.as_chunks_mut::<4>().0 {
        mask.push(u8::MAX - pixel[3]);
        pixel.swap(0, 2);
    }
    // SAFETY: `pixels` holds 32 bits for each of the `width` by `height`
    // pixels, and `mask` more than the 1 bit each needs.
    let icon = unsafe {
        CreateIcon(
            null_mut(),
            i32::try_from(width)?,
            i32::try_from(height)?,
            1,
            32,
            mask.as_ptr(),
            pixels.as_ptr(),
        )
    };
    if icon.is_null() {
        bail!("Windows made no icon of the {width} by {height} picture");
    }
    Ok(icon)
}

/// A hidden window that takes the messages of 1 icon.
fn make_window() -> Result<HWND> {
    static CLASS: OnceLock<bool> = OnceLock::new();
    // SAFETY: the module of this process.
    let instance = unsafe { GetModuleHandleW(null()) };
    let registered = *CLASS.get_or_init(|| {
        // SAFETY: a plain C struct, every field is valid as zeros.
        let mut class: WNDCLASSW = unsafe { zeroed() };
        class.lpfnWndProc = Some(window_proc);
        class.hInstance = instance;
        class.lpszClassName = w!("HilenTrayIcon");
        // SAFETY: the class is filled above, its name is a static text.
        let atom = unsafe { RegisterClassW(&raw const class) };
        // SAFETY: a static text.
        let message = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        TASKBAR_CREATED.store(message, Ordering::Relaxed);
        atom != 0
    });
    if !registered {
        bail!("Windows did not register the window class of the tray");
    }
    // SAFETY: the class is registered above. No style makes it visible.
    let window = unsafe {
        CreateWindowExW(
            0,
            w!("HilenTrayIcon"),
            w!("Tray icon"),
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
        bail!("Windows made no window for the tray icon");
    }
    Ok(window)
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == TRAY_MESSAGE {
        let event = u32::try_from(lparam & 0xFFFF).unwrap_or_default();
        if event == WM_LBUTTONUP || event == WM_RBUTTONUP {
            click(window);
        }
        return 0;
    }
    if message != 0 && message == TASKBAR_CREATED.load(Ordering::Relaxed) {
        put_up_again(window);
    }
    // SAFETY: the arguments as the system gave them.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

fn click(window: HWND) {
    let Some(id) = ICONS.get_mut().get(&(window as isize)).map(|entry| entry.id) else {
        return;
    };
    // The app that has the last input may take the foreground. Without it
    // the panel opens behind the window in front and never gets the focus.
    // SAFETY: a window of this thread.
    unsafe { SetForegroundWindow(window) };

    let displays = Display::all();
    let identifier = NOTIFYICONIDENTIFIER {
        cbSize:   u32::try_from(size_of::<NOTIFYICONIDENTIFIER>()).unwrap_or_default(),
        hWnd:     window,
        uID:      ICON_ID,
        // SAFETY: a plain C struct, zeros mean no GUID.
        guidItem: unsafe { zeroed() },
    };
    let mut rect = RECT {
        left:   0,
        top:    0,
        right:  0,
        bottom: 0,
    };
    // SAFETY: the identifier names the icon of this window.
    let icon = (unsafe { Shell_NotifyIconGetRect(&raw const identifier, &raw mut rect) } == 0).then(|| {
        let origin = to_points(
            Point::new(rect.left.lossy_convert(), rect.top.lossy_convert()),
            &displays,
        );
        let end = to_points(
            Point::new(rect.right.lossy_convert(), rect.bottom.lossy_convert()),
            &displays,
        );
        Rect::new(origin.x, origin.y, end.x - origin.x, end.y - origin.y)
    });

    let mut cursor = POINT { x: 0, y: 0 };
    // SAFETY: a point to write into.
    let point = if unsafe { GetCursorPos(&raw mut cursor) } == 0 {
        icon.map_or_else(Point::default, |icon| icon.center())
    } else {
        to_points(
            Point::new(cursor.x.lossy_convert(), cursor.y.lossy_convert()),
            &displays,
        )
    };
    clicked(id, TrayClick { icon, point });
}

/// Explorer started again with an empty tray.
fn put_up_again(window: HWND) {
    let Some(entry) = ICONS.get_mut().get(&(window as isize)) else {
        return;
    };
    debug!("Explorer started again, tray icon {} goes up again", entry.id);
    // SAFETY: the icon data of this window, filled in `NotifyIcon::new`.
    if unsafe { Shell_NotifyIconW(NIM_ADD, &raw const entry.data) } == 0 {
        warn!("The shell did not take tray icon {} again", entry.id);
    }
}
