//! The app's own updates on the Mac, by Sparkle. Its feed and public key are in Info.plist. The framework is loaded
//! when the app starts instead of linked, so a development build, which has none, runs without an updater.
use crate::App;
use block2::{Block, RcBlock};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, NSObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_foundation::NSBundle;
use slint::{ComponentHandle, Weak};
use std::cell::RefCell;

struct Held {
    app: Weak<App>,
    install: RefCell<Option<RcBlock<dyn Fn()>>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FreshbosUtilitiesUpdaterDelegate"]
    #[ivars = Held]
    struct Delegate;

    impl Delegate {
        /// Restarting now would stop a job halfway, or lose the keys the person hasn't saved yet.
        #[unsafe(method(updater:shouldPostponeRelaunchForUpdate:untilInvokingBlock:))]
        fn postpone(&self, _updater: &AnyObject, _item: &AnyObject, install: &Block<dyn Fn()>) -> bool {
            let busy = self.ivars().app.upgrade().is_some_and(|app| app.get_busy());
            if busy {
                *self.ivars().install.borrow_mut() = Some(install.copy());
            }
            busy
        }
    }
);

pub struct Updater {
    controller: Retained<AnyObject>,
    /// Sparkle keeps no hold on it.
    delegate: Retained<Delegate>,
}

impl Updater {
    /// Starts Sparkle, which asks on the second launch whether it may check by itself.
    pub fn start(app: &App) -> Option<Updater> {
        let thread = MainThreadMarker::new()?;
        let framework = NSBundle::mainBundle().privateFrameworksURL()?.URLByAppendingPathComponent(
            &objc2_foundation::NSString::from_str("Sparkle.framework"),
        )?;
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
            Some(Updater { controller, delegate })
        }
    }

    pub fn check(&self) {
        // SAFETY: Sparkle's action for a menu item, on the main thread.
        unsafe { msg_send![&*self.controller, checkForUpdates: None::<&AnyObject>] }
    }

    /// Installs an update that waited for the app to finish.
    pub fn busy(&self, busy: bool) {
        if busy {
            return;
        }
        let install = self.delegate.ivars().install.take();
        if let Some(install) = install {
            install.call(());
        }
    }
}
