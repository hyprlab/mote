//! What holds the desktop's page, so that a header showing in fullscreen
//! can move the desktop down without changing its size. The header takes
//! its height from the page below it; a desktop made that much smaller
//! would be scaled, or the server asked for a new size, each time the
//! pointer touches the top edge. Instead the page keeps the height it has
//! without the header, and its bottom edge goes out of sight meanwhile.

use gtk::glib;
use gtk::glib::subclass::prelude::*;
use gtk::prelude::*;
use gtk::subclass::widget::{WidgetClassExt, WidgetImpl};

mod imp {
    use super::*;

    #[derive(Default)]
    pub(crate) struct Pushed {
        pub(super) child: std::cell::RefCell<Option<gtk::Widget>>,
        pub(super) keep: std::cell::Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Pushed {
        const NAME: &'static str = "MotePushed";
        type Type = super::Pushed;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("mote-pushed");
        }
    }

    impl ObjectImpl for Pushed {
        fn dispose(&self) {
            if let Some(child) = self.child.take() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Pushed {
        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            match self.child.borrow().as_ref() {
                Some(child) => {
                    let (minimum, natural, _, _) = child.measure(orientation, for_size);
                    (minimum, natural, -1, -1)
                }
                None => (0, 0, -1, -1),
            }
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            if let Some(child) = self.child.borrow().as_ref() {
                let height = self.obj().full_height().unwrap_or(height).max(height);
                child.allocate(width, height, -1, None);
            }
        }
    }
}

glib::wrapper! {
    pub(crate) struct Pushed(ObjectSubclass<imp::Pushed>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Pushed {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl Pushed {
    pub(super) fn set_child(&self, child: &impl IsA<gtk::Widget>) {
        child.set_parent(self);
        if let Some(old) = self.imp().child.replace(Some(child.clone().upcast())) {
            old.unparent();
        }
    }

    /// Keep the page at its whole height, whatever the header takes.
    pub(super) fn set_keep(&self, keep: bool) {
        if self.imp().keep.replace(keep) != keep {
            self.queue_allocate();
        }
    }

    /// The height the page has with no header, while it keeps to it.
    pub(super) fn full_height(&self) -> Option<i32> {
        let view = self.ancestor(adw::ToolbarView::static_type())?;
        (self.imp().keep.get() && view.height() > 0).then(|| view.height())
    }
}
