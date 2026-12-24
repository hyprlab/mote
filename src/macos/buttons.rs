//! The window's own close, minimize and zoom buttons, over the header they
//! belong to. GTK leaves room for them at the start of a header, but macOS
//! keeps the buttons themselves at the window's corner, wherever that
//! header is: with the rail beside it, they would sit on the rail. This
//! moves the strip they are in to where the header starts, follows it as
//! the sidebar slides, and puts it back at the corner when the header isn't
//! shown.
//!
//! The strip moves, and the buttons keep their places in it, for GTK measures
//! the room it leaves by those. macOS places the buttons against the window
//! each time it lays them out, wherever the strip is, so they are put back in
//! the strip then.

use std::cell::{Cell, RefCell};

use objc2::encode::{Encode, Encoding};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, NSObject};
use objc2::{class, define_class, msg_send, sel};
use objc2_foundation::NSString;

use gtk::prelude::*;
use gtk::{glib, graphene};

use super::windows::with_native;

#[repr(C)]
#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

// SAFETY: laid out as CGRect, which NSRect is: a CGPoint, then a CGSize.
unsafe impl Encode for Rect {
    const ENCODING: Encoding = Encoding::Struct(
        "CGRect",
        &[
            Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]),
            Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]),
        ],
    );
}

/// One of the three buttons, as an NSWindowButton counts them.
#[derive(Clone, Copy, Default)]
struct Button {
    /// How far in macOS has it from the window's edge, and so from the
    /// strip's here. None before it is first seen.
    place: Option<f64>,
    /// Where it was last put. Anywhere else, macOS has laid it out since.
    /// None after fullscreen, whose own places aren't the window's.
    put: Option<f64>,
}

struct Followed {
    window: glib::WeakRef<gtk::Window>,
    header: glib::WeakRef<gtk::Widget>,
    watcher: Retained<Watcher>,
    /// The strip and buttons the watcher is told about. Only compared,
    /// never used.
    watched: Cell<[*const AnyObject; 4]>,
    buttons: Cell<[Button; 3]>,
}

thread_local! {
    static FOLLOWED: RefCell<Option<Followed>> = const { RefCell::new(None) };
    /// Moving them tells the watcher, which mustn't move them again.
    static MOVING: Cell<bool> = const { Cell::new(false) };
    /// Another look is due, once macOS is done laying them out.
    static AFTER: Cell<bool> = const { Cell::new(false) };
}

define_class!(
    // SAFETY: NSObject asks nothing of its subclasses, and this one has no
    // state to drop.
    #[unsafe(super(NSObject))]
    #[name = "MoteButtonsWatcher"]
    struct Watcher;

    impl Watcher {
        /// macOS laid the strip or a button out again, as it does when the
        /// window is resized: put back before it is drawn.
        #[unsafe(method(laidOut:))]
        fn laid_out(&self, _notification: &AnyObject) {
            settle();
            settle_after();
        }
    }
);

/// Keep the main window's buttons where `header` starts.
pub(crate) fn keep_over(window: &gtk::Window, header: &gtk::Widget) {
    // SAFETY: NSObject's own `new`, on a class that adds no state.
    let watcher: Retained<Watcher> = unsafe { msg_send![class_of_watcher(), new] };
    FOLLOWED.set(Some(Followed {
        window: window.downgrade(),
        header: header.downgrade(),
        watcher,
        watched: Cell::new([std::ptr::null(); 4]),
        buttons: Cell::default(),
    }));
    window.connect_realize(|window| {
        if let Some(clock) = window.frame_clock() {
            // Only as often as something is drawn: the header moves no
            // other way.
            clock.connect_layout(|_| settle());
        }
    });
}

fn class_of_watcher() -> &'static AnyClass {
    <Watcher as objc2::ClassType>::class()
}

/// Once more when macOS is done. It tells of each view while still placing
/// it, and that one stays where macOS puts it: the last to be told of would
/// be left there until the window next draws.
fn settle_after() {
    if !MOVING.get() && !AFTER.replace(true) {
        glib::idle_add_local_full(glib::Priority::HIGH, || {
            AFTER.set(false);
            settle();
            glib::ControlFlow::Break
        });
    }
}

/// Put the strip where the header starts, if it isn't there.
fn settle() {
    if MOVING.get() {
        return;
    }
    FOLLOWED.with_borrow(|followed| {
        let Some(followed) = followed else { return };
        let (Some(window), Some(header)) = (followed.window.upgrade(), followed.header.upgrade())
        else {
            return;
        };
        // Fullscreen, macOS has the strip in a window of its own, which
        // comes down from the menu bar.
        if window.is_fullscreen() {
            let buttons = followed.buttons.get();
            followed.buttons.set(buttons.map(|button| Button {
                put: None,
                ..button
            }));
            return;
        }
        let start = start_of(&header, &window);
        with_native(&window, |ns| {
            // SAFETY: AppKit's documented getters and setters on the
            // window's own views, on the main thread. The strip is private,
            // so it is only touched when it is the view it is known as.
            unsafe {
                let Some(strip) = strip(ns) else { return };
                watch(followed, ns, strip);
                let frame: Rect = msg_send![strip, frame];
                let around: *mut AnyObject = msg_send![strip, superview];
                let Some(around) = around.as_ref() else {
                    return;
                };
                let room: Rect = msg_send![around, bounds];
                let wanted = Rect {
                    x: start,
                    width: room.width - start.max(0.0),
                    ..frame
                };
                MOVING.set(true);
                followed
                    .buttons
                    .set(place_buttons(ns, frame.x, followed.buttons.get()));
                move_to(strip, wanted);
                MOVING.set(false);
            }
        });
    });
}

/// Well under the rail's width, and over what macOS moves the buttons by.
const A_FEW: f64 = 24.0;

/// Put the buttons where macOS would have them with the strip at the
/// window's corner. `strip` is how far in the strip was as macOS last placed
/// them, against the window.
///
/// SAFETY: `ns` is an NSWindow, on the main thread.
unsafe fn place_buttons(ns: &AnyObject, strip: f64, mut buttons: [Button; 3]) -> [Button; 3] {
    for (which, button) in buttons.iter_mut().enumerate() {
        unsafe {
            let Some(view) = button_of(ns, which) else {
                continue;
            };
            let frame: Rect = msg_send![view, frame];
            let place = match button.place {
                // Laid out: a few points over, when the strip's height has
                // changed. Farther is a layout from before the strip moved.
                Some(place) if button.put.is_some_and(|put| put != frame.x) => {
                    let laid = frame.x + strip;
                    if (laid - place).abs() < A_FEW {
                        laid
                    } else {
                        place
                    }
                }
                Some(place) => place,
                None => frame.x + strip,
            };
            move_to(view, Rect { x: place, ..frame });
            *button = Button {
                place: Some(place),
                put: Some(place),
            };
        }
    }
    buttons
}

/// SAFETY: `ns` is an NSWindow, on the main thread.
unsafe fn button_of(ns: &AnyObject, which: usize) -> Option<&AnyObject> {
    unsafe {
        let button: *mut AnyObject = msg_send![ns, standardWindowButton: which];
        button.as_ref()
    }
}

/// Move a view if it isn't there.
///
/// SAFETY: `view` is an NSView, on the main thread.
unsafe fn move_to(view: &AnyObject, wanted: Rect) {
    unsafe {
        let frame: Rect = msg_send![view, frame];
        if (wanted.x - frame.x).abs() > 0.1 || (wanted.width - frame.width).abs() > 0.1 {
            let _: () = msg_send![view, setFrame: wanted];
        }
    }
}

/// How far in from the window's edge the header starts; 0, the corner, when
/// it isn't shown and another has the buttons.
fn start_of(header: &gtk::Widget, window: &gtk::Window) -> f64 {
    if !header.is_mapped() || header.direction() == gtk::TextDirection::Rtl {
        return 0.0;
    }
    header
        .compute_point(window, &graphene::Point::zero())
        .map_or(0.0, |at| f64::from(at.x()).round())
}

/// The view across the window's top that holds the buttons.
///
/// SAFETY: `ns` is an NSWindow, on the main thread.
unsafe fn strip(ns: &AnyObject) -> Option<&AnyObject> {
    let known = AnyClass::get(c"NSTitlebarView")?;
    unsafe {
        let strip: *mut AnyObject = msg_send![button_of(ns, 0)?, superview];
        strip.as_ref().filter(|strip| {
            // By kind: fullscreen leaves it observed, as a subclass.
            let is: bool = msg_send![*strip, isKindOfClass: known];
            is
        })
    }
}

/// Have the watcher told each time the strip or a button in it changes size
/// or place, if it isn't told of these already.
///
/// SAFETY: `ns` is an NSWindow and `strip` a view of it, on the main thread.
unsafe fn watch(followed: &Followed, ns: &AnyObject, strip: &AnyObject) {
    unsafe {
        let views = [
            Some(strip),
            button_of(ns, 0),
            button_of(ns, 1),
            button_of(ns, 2),
        ];
        let now = views.map(|view| view.map_or(std::ptr::null(), std::ptr::from_ref));
        if followed.watched.replace(now) == now {
            return;
        }
        let watcher = &*followed.watcher;
        let name = NSString::from_str("NSViewFrameDidChangeNotification");
        let center: Retained<AnyObject> = msg_send![class!(NSNotificationCenter), defaultCenter];
        let _: () = msg_send![&center, removeObserver: watcher];
        for view in views.into_iter().flatten() {
            let _: () = msg_send![view, setPostsFrameChangedNotifications: true];
            let _: () = msg_send![
                &center,
                addObserver: watcher,
                selector: sel!(laidOut:),
                name: &*name,
                object: view,
            ];
        }
    }
}
