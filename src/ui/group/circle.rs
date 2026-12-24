//! A group's circle: its color, with its initials, an emoji or an image. The letters
//! are centered by their ink: a label centers their line, in which a lone
//! "J" or "T" drifts to one side.

use std::cell::{Cell, RefCell};

use gtk::glib::subclass::prelude::*;
use gtk::prelude::*;
use gtk::subclass::widget::{WidgetClassExt, WidgetImpl};
use gtk::{gdk, glib, graphene, gsk, pango};

use crate::groups::{Group, PALETTE};
use crate::ui::avatar::Picture;
use crate::ui::session::device_scale;

/// How much of the circle the letters' size is.
const LETTERS: f32 = 0.40;
/// How much of it an emoji's image takes, which has some room of its own.
const EMOJI: f32 = 0.72;
/// The luminance past which white letters are lost on a color. Those of the
/// palette are well under it.
const PALE: f32 = 0.5;

/// White, or on a color too pale for it, near black.
fn letters_on(color: gdk::RGBA) -> gdk::RGBA {
    let linear = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let luminance = 0.2126 * linear(color.red())
        + 0.7152 * linear(color.green())
        + 0.0722 * linear(color.blue());
    if luminance > PALE {
        gdk::RGBA::new(0.0, 0.0, 0.0, 0.8)
    } else {
        gdk::RGBA::WHITE
    }
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub(crate) struct GroupCircle {
        pub(super) size: Cell<i32>,
        pub(super) color: Cell<Option<gdk::RGBA>>,
        pub(super) letters: RefCell<String>,
        pub(super) picture: RefCell<Option<Picture>>,
        /// The picture fills the circle.
        pub(super) fills: Cell<bool>,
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
            let picture = self.picture.borrow();
            if let Some(image) = picture.as_ref().filter(|_| self.fills.get()) {
                // Kept as a square. Where it is clear, the color shows.
                image.draw(snapshot, &*widget, &area);
                snapshot.pop();
                return;
            }
            snapshot.pop();
            if let Some(picture) = picture.as_ref() {
                // In whole pixels, with as many on each side of it: half a
                // pixel off, it would blur.
                let scale = device_scale(&*widget) as f32;
                let edge = (size * (1.0 - EMOJI) / 2.0 * scale).round() / scale;
                let side = size - 2.0 * edge;
                let area = graphene::Rect::new(x + edge, y + edge, side, side);
                picture.draw(snapshot, &*widget, &area);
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
            snapshot.append_layout(&layout, &letters_on(color));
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

    /// `letters` on the group's color, or its emoji or image when there is
    /// one.
    pub(crate) fn show(&self, letters: &str, group: &Group) {
        let imp = self.imp();
        imp.letters.replace(letters.to_owned());
        // A color written by hand may not read as one.
        let color = gdk::RGBA::parse(&group.color).or_else(|_| gdk::RGBA::parse(PALETTE[0]));
        imp.color.set(color.ok());
        imp.picture.replace(Picture::load(&group.picture));
        imp.fills.set(group.fills);
        self.queue_draw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_are_white_but_on_pale_colors() {
        let on = |color: &str| letters_on(gdk::RGBA::parse(color).unwrap());
        for color in PALETTE {
            assert_eq!(on(color), gdk::RGBA::WHITE, "{color}");
        }
        assert_eq!(on("#000000"), gdk::RGBA::WHITE);
        for pale in ["#ffffff", "#f6d32d", "#99c1f1"] {
            assert_ne!(on(pale), gdk::RGBA::WHITE, "{pale}");
        }
    }
}
