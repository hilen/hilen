//! macOS posts `NSApplicationDidChangeScreenParametersNotification` when a
//! screen comes or goes or changes its size, place or scale.

use std::mem::forget;

use anyhow::{Context, Result};
use objc2::{
    AnyThread, class, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject},
    sel,
};
use objc2_foundation::NSString;

/// The name of the notification, the same text as the name of its constant.
const SCREENS_CHANGED: &str = "NSApplicationDidChangeScreenParametersNotification";

define_class!(
    // SAFETY: NSObject has no subclassing requirements and the class has no
    // Drop.
    #[unsafe(super(NSObject))]
    #[name = "HilenScreenObserver"]
    struct Observer;

    impl Observer {
        #[unsafe(method(screensChanged:))]
        fn screens_changed(&self, _notification: &AnyObject) {
            super::changed("macOS changed the screen parameters");
        }
    }
);

pub(super) fn start() -> Result<()> {
    // SAFETY: `init` of NSObject, and the observer method takes 1 object,
    // the notification.
    unsafe {
        let observer: Option<Retained<Observer>> = msg_send![Observer::alloc(), init];
        let observer = observer.context("The observer of the screens was not made")?;
        let center: Option<Retained<AnyObject>> = msg_send![class!(NSNotificationCenter), defaultCenter];
        let center = center.context("macOS gave no notification center")?;
        let name = NSString::from_str(SCREENS_CHANGED);
        let _: () = msg_send![
            &center,
            addObserver: &*observer,
            selector: sel!(screensChanged:),
            name: &*name,
            object: None::<&AnyObject>
        ];
        // The center does not keep the observer, and it has to answer for
        // the whole life of the app.
        forget(observer);
    }
    Ok(())
}

#[cfg(test)]
mod test {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use objc2::{class, msg_send, rc::Retained, runtime::AnyObject};
    use objc2_foundation::NSString;
    use serial_test::serial;

    use super::SCREENS_CHANGED;
    use crate::{
        deps::{
            hreads::{invoke_dispatched, set_current_thread_as_main},
            refs::Own,
        },
        window::Display,
    };

    fn post_screens_changed() {
        // SAFETY: the default center and a notification with no object.
        unsafe {
            let center: Retained<AnyObject> = msg_send![class!(NSNotificationCenter), defaultCenter];
            let name = NSString::from_str(SCREENS_CHANGED);
            let _: () = msg_send![&center, postNotificationName: &*name, object: None::<&AnyObject>];
        }
    }

    #[test]
    #[serial]
    fn the_notification_of_appkit_reaches_the_subscriber_on_the_main_thread() {
        set_current_thread_as_main();
        let listener = Own::new(1_u8);
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = calls.clone();
        Display::on_change(listener.weak(), move || {
            counter.fetch_add(1, Ordering::Relaxed);
        });

        post_screens_changed();
        assert_eq!(
            calls.load(Ordering::Relaxed),
            0,
            "the call waits for a turn of the loop"
        );
        invoke_dispatched();
        assert_eq!(calls.load(Ordering::Relaxed), 1);

        drop(listener);
        post_screens_changed();
        invoke_dispatched();
        assert_eq!(
            calls.load(Ordering::Relaxed),
            1,
            "a gone subscriber is not called"
        );
    }
}
