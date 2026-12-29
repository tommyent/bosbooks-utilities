//! The app's own updates on the Mac, by Sparkle. Its feed and public key are in Info.plist. The framework is loaded
//! when the app starts instead of linked, so a development build, which has none, runs without an updater.
use crate::App;
use block2::{Block, RcBlock};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, NSObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, class, define_class, msg_send, sel};
use objc2_foundation::{NSBundle, NSString};
use slint::{ComponentHandle, Weak};
use std::cell::RefCell;
use std::time::Duration;

struct Held {
    app: Weak<App>,
    install: RefCell<Option<RcBlock<dyn Fn()>>>,
}

impl Held {
    /// A job that failed counts too: restarting by itself would take away the word on what went wrong.
    fn busy(&self) -> bool {
        self.app.upgrade().is_some_and(|app| app.get_busy() || app.get_failed())
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "BosBooksUtilitiesUpdaterDelegate"]
    #[ivars = Held]
    struct Delegate;

    impl Delegate {
        /// Restarting now would stop a job halfway, or lose the keys the person hasn't saved yet.
        #[unsafe(method(updater:shouldPostponeRelaunchForUpdate:untilInvokingBlock:))]
        fn postpone(&self, _updater: &AnyObject, _item: &AnyObject, install: &Block<dyn Fn()>) -> bool {
            let busy = self.ivars().busy();
            if busy {
                *self.ivars().install.borrow_mut() = Some(install.copy());
                let _ = slint::spawn_local(async {
                    let dialog = rfd::AsyncMessageDialog::new().set_title("The update waits");
                    dialog.set_description("It installs when you're done in the main window, or when you quit the app.").show().await;
                });
            }
            busy
        }
    }
);

/// Puts Sparkle's item under About in the app's own menu, where Mac apps have it. Slint has no way to.
///
/// # Safety
/// On the main thread.
unsafe fn add_menu_item(controller: Retained<AnyObject>) {
    let (title, key) = (NSString::from_str("Check for Updates…"), NSString::new());
    unsafe {
        let app: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
        let bar: Option<Retained<AnyObject>> = msg_send![&*app, mainMenu];
        // Slint's menu bar, with File and Help, comes when the window is first in front. On a slow start there is an
        // empty one until then, whose first item can't be asked for without a crash, or one that is dropped later.
        let Some(bar) = bar.filter(|bar| 1isize < msg_send![&**bar, numberOfItems]) else {
            slint::Timer::single_shot(Duration::from_secs(1), move || add_menu_item(controller));
            return;
        };
        let first: Option<Retained<AnyObject>> = msg_send![&*bar, itemAtIndex: 0isize];
        let menu: Option<Retained<AnyObject>> = first.and_then(|first| msg_send![&*first, submenu]);
        let Some(menu) = menu else { return };
        let item: Allocated<AnyObject> = msg_send![class!(NSMenuItem), alloc];
        let item: Retained<AnyObject> =
            msg_send![item, initWithTitle: &*title, action: sel!(checkForUpdates:), keyEquivalent: &*key];
        let _: () = msg_send![&*item, setTarget: &*controller];
        let _: () = msg_send![&*menu, insertItem: &*item, atIndex: 1isize];
    }
}

pub struct Updater {
    /// Neither the menu item nor Sparkle keeps a hold on these.
    _controller: Retained<AnyObject>,
    delegate: Retained<Delegate>,
}

impl Updater {
    /// Starts Sparkle, which asks on the second launch whether it may check by itself.
    pub fn start(app: &App) -> Option<Updater> {
        let thread = MainThreadMarker::new()?;
        let framework = NSBundle::mainBundle()
            .privateFrameworksURL()?
            .URLByAppendingPathComponent(&NSString::from_str("Sparkle.framework"))?;
        // SAFETY: the app's own copy of Sparkle, under the app's signature.
        if !unsafe { NSBundle::bundleWithURL(&framework)?.load() } {
            return None;
        }
        let class = AnyClass::get(c"SPUStandardUpdaterController")?;
        let held = Held { app: app.as_weak(), install: RefCell::new(None) };
        let delegate = Delegate::alloc(thread).set_ivars(held);
        // SAFETY: NSObject's init, and Sparkle's documented initializer, both on the main thread.
        unsafe {
            let delegate: Retained<Delegate> = msg_send![super(delegate), init];
            let controller: Allocated<AnyObject> = msg_send![class, alloc];
            let controller: Retained<AnyObject> = msg_send![
                controller,
                initWithStartingUpdater: true,
                updaterDelegate: &*delegate,
                userDriverDelegate: None::<&AnyObject>
            ];
            add_menu_item(controller.clone());
            Some(Updater { _controller: controller, delegate })
        }
    }

    /// Installs an update that waited for the app to finish. Quitting installs it too.
    pub fn busy(&self, busy: bool) {
        if busy || self.delegate.ivars().busy() {
            return;
        }
        let install = self.delegate.ivars().install.take();
        if let Some(install) = install {
            install.call(());
        }
    }
}
