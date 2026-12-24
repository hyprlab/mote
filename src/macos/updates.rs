//! Updates, through Sparkle (https://sparkle-project.org), which Mote.app
//! carries in Contents/Frameworks. Sparkle reads the appcast named by
//! SUFeedURL in Info.plist, which Mote's site serves, checks each update's
//! signature against SUPublicEDKey, installs it and starts the new version.
//! It asks once, at the second launch, whether to check on its own, and
//! "Check for Updates…" in the app menu checks at once.
//!
//! An update it finds on its own opens no window: as in the GNOME app, the
//! rail's indicator says one is waiting, and opens Sparkle's window. Sparkle
//! calls these its gentle reminders, and its two delegates here are what it
//! asks of an app for them.
//!
//! The framework is loaded when the app starts rather than linked, so a
//! bare binary run from target/, which has no Sparkle beside it, runs too.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject};
use objc2::{class, define_class, msg_send, sel};
use objc2_foundation::{NSBundle, NSString};

use crate::i18n::i18n;

/// SPUUserUpdateChoiceSkip: Skip This Version, in Sparkle's window.
const SKIPPED: isize = 0;

struct Updater {
    controller: Retained<AnyObject>,
    /// Sparkle holds it weakly.
    _delegate: Retained<Delegate>,
}

type OnWaiting = Box<dyn Fn(bool)>;

thread_local! {
    /// For as long as the app runs.
    static UPDATER: RefCell<Option<Updater>> = const { RefCell::new(None) };
    static ON_WAITING: RefCell<Option<OnWaiting>> = const { RefCell::new(None) };
}

fn tell(waiting: bool) {
    ON_WAITING.with_borrow(|on_waiting| {
        if let Some(on_waiting) = on_waiting {
            on_waiting(waiting);
        }
    });
}

define_class!(
    // SAFETY: NSObject asks nothing of its subclasses, and this one has no
    // state to drop. The methods are those of Sparkle's
    // SPUStandardUserDriverDelegate and SPUUpdaterDelegate, all optional,
    // with the types its headers give them.
    #[unsafe(super(NSObject))]
    #[name = "MoteUpdatesDelegate"]
    struct Delegate;

    impl Delegate {
        #[unsafe(method(supportsGentleScheduledUpdateReminders))]
        fn gentle(&self) -> Bool {
            Bool::YES
        }

        /// Whether Sparkle opens its window for an update it found on its
        /// own.
        #[unsafe(method(standardUserDriverShouldHandleShowingScheduledUpdate:andInImmediateFocus:))]
        fn shows_by_itself(&self, _update: &AnyObject, _focus: Bool) -> Bool {
            Bool::NO
        }

        /// An update was found, on its own or not. Remind Me Later leaves
        /// it waiting too.
        #[unsafe(method(standardUserDriverWillHandleShowingUpdate:forUpdate:state:))]
        fn found(&self, _by_sparkle: Bool, _update: &AnyObject, _state: &AnyObject) {
            tell(true);
        }

        #[unsafe(method(updater:userDidMakeChoice:forUpdate:state:))]
        fn chose(
            &self,
            _updater: &AnyObject,
            choice: isize,
            _update: &AnyObject,
            _state: &AnyObject,
        ) {
            if choice == SKIPPED {
                tell(false);
            }
        }

        #[unsafe(method(updaterDidNotFindUpdate:))]
        fn found_none(&self, _updater: &AnyObject) {
            tell(false);
        }
    }
);

/// Start Sparkle and add its menu item. Once, on the main thread, after
/// GTK has made the app menu. `on_waiting` is told when an update is found
/// and when it is no longer one to show.
pub(crate) fn start(on_waiting: impl Fn(bool) + 'static) {
    // SAFETY: NSObject's own `new`, on a class that adds no state.
    let delegate: Retained<Delegate> =
        unsafe { msg_send![<Delegate as objc2::ClassType>::class(), new] };
    ON_WAITING.set(Some(Box::new(on_waiting)));
    let Some(controller) = controller(&delegate) else {
        return;
    };
    add_menu_item(&controller);
    UPDATER.set(Some(Updater {
        controller,
        _delegate: delegate,
    }));
}

/// Check at once, or bring forward the update Sparkle has found.
pub(crate) fn check() {
    let controller = UPDATER.with_borrow(|u| u.as_ref().map(|u| u.controller.clone()));
    if let Some(controller) = controller {
        let none: Option<&AnyObject> = None;
        // SAFETY: the controller's own action, on the main thread.
        let _: () = unsafe { msg_send![&controller, checkForUpdates: none] };
    }
}

/// Sparkle's SPUUpdater.
fn updater() -> Option<Retained<AnyObject>> {
    UPDATER.with_borrow(|u| {
        let controller = &u.as_ref()?.controller;
        // SAFETY: the controller's own getter.
        unsafe { msg_send![controller, updater] }
    })
}

/// Whether Sparkle checks on its own; None without Sparkle.
pub(crate) fn automatic() -> Option<bool> {
    let updater = updater()?;
    // SAFETY: the updater's own getter.
    let on: Bool = unsafe { msg_send![&updater, automaticallyChecksForUpdates] };
    Some(on.as_bool())
}

/// Have Sparkle check on its own, or not. It keeps the answer itself.
pub(crate) fn set_automatic(on: bool) {
    if let Some(updater) = updater() {
        // SAFETY: the updater's own setter, on the main thread.
        let _: () = unsafe { msg_send![&updater, setAutomaticallyChecksForUpdates: Bool::new(on)] };
    }
}

fn controller(delegate: &Delegate) -> Option<Retained<AnyObject>> {
    let frameworks = NSBundle::mainBundle().privateFrameworksPath()?;
    let path = NSString::from_str(&format!("{frameworks}/Sparkle.framework"));
    let sparkle = NSBundle::bundleWithPath(&path)?;
    // SAFETY: loading Sparkle runs its initializers, which only set
    // themselves up.
    if !unsafe { sparkle.load() } {
        tracing::warn!("Sparkle is in the app but would not load");
        return None;
    }
    let class = AnyClass::get(c"SPUStandardUpdaterController")?;
    // SAFETY: SPUStandardUpdaterController's designated initializer, with
    // one object as both of its delegates.
    let controller: Option<Retained<AnyObject>> = unsafe {
        msg_send![
            msg_send![class, alloc],
            initWithStartingUpdater: Bool::YES,
            updaterDelegate: delegate,
            userDriverDelegate: delegate
        ]
    };
    if controller.is_none() {
        tracing::warn!("Sparkle would not start");
    }
    controller
}

/// "Check for Updates…" in the app menu, after About, as Mac apps have it.
fn add_menu_item(controller: &AnyObject) {
    // SAFETY: AppKit's menus, on the main thread, as GTK made them.
    unsafe {
        let app: Option<&AnyObject> = msg_send![class!(NSApplication), sharedApplication];
        let Some(app) = app else { return };
        let menu: Option<&AnyObject> = msg_send![app, mainMenu];
        let Some(menu) = menu else {
            tracing::warn!("no menu bar to add Check for Updates to");
            return;
        };
        let first: Option<&AnyObject> = msg_send![menu, itemAtIndex: 0isize];
        let app_menu: Option<&AnyObject> = match first {
            Some(item) => msg_send![item, submenu],
            None => None,
        };
        let Some(app_menu) = app_menu else { return };
        // About is first, then a separator before Settings.
        let count: isize = msg_send![app_menu, numberOfItems];
        let mut at = count.min(1);
        for index in 0..count {
            let item: &AnyObject = msg_send![app_menu, itemAtIndex: index];
            let separator: bool = msg_send![item, isSeparatorItem];
            if separator {
                at = index;
                break;
            }
        }
        let title = NSString::from_str(&i18n("Check for Updates…"));
        let none = NSString::from_str("");
        let item: Retained<AnyObject> = msg_send![
            msg_send![class!(NSMenuItem), alloc],
            initWithTitle: &*title,
            action: sel!(checkForUpdates:),
            keyEquivalent: &*none
        ];
        let _: () = msg_send![&item, setTarget: controller];
        let _: () = msg_send![app_menu, insertItem: &*item, atIndex: at];
        tracing::debug!("Check for Updates is item {at} of the app menu's {count}");
    }
}
