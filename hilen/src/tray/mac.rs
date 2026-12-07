//! The icon in the menu bar of a Mac, an `NSStatusItem`.

use anyhow::{Context, Result};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained, sel,
};
use objc2_app_kit::{
    NSEvent, NSEventMask, NSImage, NSScreen, NSStatusBar, NSStatusItem, NSVariableStatusItemLength, NSView,
};
use objc2_foundation::{NSData, NSObject, NSSize, NSString};

use super::{TrayClick, clicked};
use crate::gm::{
    LossyConvert,
    flat::{Point, Rect},
};

/// The height of the glyph in the menu bar, in points. The bar is 24 points
/// high on a Mac with no notch.
const GLYPH_HEIGHT: f64 = 18.0;

struct Ivars {
    id: u64,
}

define_class!(
    /// The object the button of the status item calls on a click.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "HilenTrayTarget"]
    #[ivars = Ivars]
    struct Target;

    impl Target {
        #[unsafe(method(clicked:))]
        fn clicked(&self, button: &NSView) {
            clicked(self.ivars().id, click_on(button));
        }
    }
);

impl Target {
    fn new(mtm: MainThreadMarker, id: u64) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars { id });
        // SAFETY: `init` of `NSObject`, on an object of this class.
        unsafe { msg_send![super(this), init] }
    }
}

pub(super) struct StatusItem {
    item:   Retained<NSStatusItem>,
    /// A control holds its target weakly, so the item keeps it.
    target: Option<Retained<Target>>,
}

impl StatusItem {
    pub(super) fn new(id: u64, icon: &[u8], tooltip: &str) -> Result<Self> {
        let mtm = MainThreadMarker::new().context("A status item is made on the main thread")?;
        let image = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(icon))
            .context("The tray icon is no picture macOS can read")?;
        let size = image.size();
        if size.height > 0.0 {
            image.setSize(NSSize::new(size.width / size.height * GLYPH_HEIGHT, GLYPH_HEIGHT));
        }
        // A template is drawn in the color of the menu bar, light or dark.
        image.setTemplate(true);

        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        let button = item.button(mtm).context("The status item has no button")?;
        let target = Target::new(mtm, id);
        button.setImage(Some(&image));
        button.setToolTip(Some(&NSString::from_str(tooltip)));
        // SAFETY: the item keeps the target for as long as the button lives.
        unsafe {
            button.setTarget(Some(&target));
            button.setAction(Some(sel!(clicked:)));
        }
        // On the press, the way a menu of the bar opens.
        button.sendActionOn(NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown);

        Ok(Self {
            item,
            target: Some(target),
        })
    }

    pub(super) fn remove(&mut self) {
        NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
        drop(self.target.take());
    }
}

/// The place of `button` and of the pointer, from the screen space of
/// `AppKit`, which starts at the bottom of the main screen, to points from its
/// top, the space of `Display`.
fn click_on(button: &NSView) -> TrayClick {
    let top = MainThreadMarker::new()
        .and_then(|mtm| NSScreen::screens(mtm).firstObject())
        .map_or(0.0, |main| main.frame().size.height);

    let icon = button.window().map(|window| {
        let frame = window.convertRectToScreen(button.convertRect_toView(button.bounds(), None));
        Rect::new(
            frame.origin.x.lossy_convert(),
            (top - frame.origin.y - frame.size.height).lossy_convert(),
            frame.size.width.lossy_convert(),
            frame.size.height.lossy_convert(),
        )
    });
    let mouse = NSEvent::mouseLocation();
    TrayClick {
        icon,
        point: Point::new(mouse.x.lossy_convert(), (top - mouse.y).lossy_convert()),
    }
}
