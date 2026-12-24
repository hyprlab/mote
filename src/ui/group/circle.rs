//! A group's circle: its color, with its initials or an emoji. The letters
//! are centered by their ink: a label centers their line, in which a lone
//! "J" or "T" drifts to one side.

use std::cell::{Cell, RefCell};

use gtk::glib::subclass::prelude::*;
use gtk::prelude::*;
use gtk::subclass::widget::{WidgetClassExt, WidgetImpl};
use gtk::{gdk, glib, graphene, gsk, pango};

use crate::groups::PALETTE;
use crate::ui::avatar::load_picture;

/// How much of the circle the letters' size is.
const LETTERS: f32 = 0.40;
/// How much of it an emoji's image takes, which has some room of its own.
const EMOJI: f32 = 0.72;

mod imp {
    use super::*;

    #[derive(Default)]
    pub(crate) struct GroupCircle {
        pub(super) size: Cell<i32>,
        pub(super) color: Cell<Option<gdk::RGBA>>,
        pub(super) letters: RefCell<String>,
        pub(super) picture: RefCell<Option<gdk::Texture>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for GroupCircle {
        const NAME: &'static str = "MoteGroupCircle";
        type Type = super::GroupCircle;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("mote-group-circle");
            class.set_accessible_role(gtk::AccessibleRole::Presentation);
        }
    }

    impl ObjectImpl for GroupCircle {}

    impl WidgetImpl for GroupCircle {
        fn measure(&self, _: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let size = self.size.get();
            (size, size, -1, -1)
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let size = self.size.get() as f32;
            let color = self.color.get().unwrap_or(gdk::RGBA::BLACK);
            let x = ((widget.width() as f32 - size) / 2.0).max(0.0);
            let y = ((widget.height() as f32 - size) / 2.0).max(0.0);
            let area = graphene::Rect::new(x, y, size, size);
            snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(area, size / 2.0));
            snapshot.append_color(&color, &area);
            snapshot.pop();
            if let Some(picture) = self.picture.borrow().as_ref() {
                let side = size * EMOJI;
                let edge = (size - side) / 2.0;
                snapshot.append_scaled_texture(
                    picture,
                    gsk::ScalingFilter::Trilinear,
                    &graphene::Rect::new(x + edge, y + edge, side, side),
                );
                return;
            }
            let letters = self.letters.borrow();
            if letters.is_empty() {
                return;
            }
            let layout = widget.create_pango_layout(Some(&letters));
            let mut font = pango::FontDescription::from_string("Sans Bold");
            font.set_absolute_size(f64::from(size * LETTERS) * f64::from(pango::SCALE));
            layout.set_font_description(Some(&font));
            let (ink, _) = layout.pixel_extents();
            snapshot.translate(&graphene::Point::new(
                x + (size - ink.width() as f32) / 2.0 - ink.x() as f32,
                y + (size - ink.height() as f32) / 2.0 - ink.y() as f32,
            ));
            snapshot.append_layout(&layout, &gdk::RGBA::WHITE);
        }
    }
}

glib::wrapper! {
    pub(crate) struct GroupCircle(ObjectSubclass<imp::GroupCircle>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl GroupCircle {
    pub(crate) fn new(size: i32) -> Self {
        let circle: Self = glib::Object::new();
        circle.imp().size.set(size);
        circle.set_halign(gtk::Align::Center);
        circle.set_valign(gtk::Align::Center);
        circle
    }

    /// `letters` on `color`, or the emoji kept as `picture` when there is
    /// one.
    pub(crate) fn show(&self, letters: &str, color: &str, picture: &str) {
        let imp = self.imp();
        imp.letters.replace(letters.to_owned());
        // A color written by hand may not read as one.
        let color = gdk::RGBA::parse(color).or_else(|_| gdk::RGBA::parse(PALETTE[0]));
        imp.color.set(color.ok());
        imp.picture.replace(
            Some(picture)
                .filter(|p| !p.is_empty())
                .and_then(load_picture),
        );
        self.queue_draw();
    }
}
