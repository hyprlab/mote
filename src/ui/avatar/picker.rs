//! The editor's picture: the connection's avatar, with a button that offers
//! other robots, more of them on request, an emoji, and an image of the
//! user's own.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use super::{Avatar, Robot, import_picture, keep_emoji};
use crate::i18n::{i18n, i18n_f};

/// How many robots the popover offers at a time.
const OFFERED: usize = 12;

/// What the editor holds while it is open: the robot's seed (empty for the
/// one the connection's id picks) and the image's name (empty for none, and
/// an emoji is one too),
/// with the images copied in meanwhile, to forget those not kept.
#[derive(Default)]
pub(crate) struct Choice {
    pub(crate) robot: String,
    pub(crate) picture: String,
    pub(crate) imported: Vec<String>,
}

impl Choice {
    /// Show the image just kept as `name`.
    pub(crate) fn take_picture(&mut self, name: String) {
        self.imported.push(name.clone());
        self.picture = name;
    }

    /// Keep only the image chosen: the others tried meanwhile go, and so
    /// does `before`, the one it replaced.
    pub(crate) fn settle(&self, before: &str) {
        for name in self.imported.iter().filter(|n| **n != self.picture) {
            super::delete_picture(name);
        }
        if before != self.picture {
            super::delete_picture(before);
        }
    }

    /// Closed without saving: the images tried meanwhile go.
    pub(crate) fn abandon(&self) {
        for name in &self.imported {
            super::delete_picture(name);
        }
    }
}

/// The avatar, large, with a button at its corner to change it. `id` is
/// the connection's, whose robot is the first offered.
pub(crate) fn picker(id: &str, choice: &Rc<RefCell<Choice>>) -> gtk::Widget {
    let avatar = Avatar::new(96);
    let show = {
        let (avatar, choice, id) = (avatar.clone(), choice.clone(), id.to_owned());
        Rc::new(move || {
            let choice = choice.borrow();
            let seed = if choice.robot.is_empty() {
                &id
            } else {
                &choice.robot
            };
            avatar.show(seed, &choice.picture);
        })
    };
    show();

    let robots = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .min_children_per_line(6)
        .max_children_per_line(6)
        .column_spacing(6)
        .row_spacing(6)
        .build();
    let button = gtk::MenuButton::builder()
        .icon_name("document-edit-symbolic")
        .tooltip_text(i18n("Change Account Avatar"))
        .halign(gtk::Align::End)
        .valign(gtk::Align::End)
        .css_classes(["circular", "avatar-edit"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(&i18n(
        "Change Account Avatar",
    ))]);

    let offer = {
        let (robots, choice, show, button, id) = (
            robots.clone(),
            choice.clone(),
            show.clone(),
            button.clone(),
            id.to_owned(),
        );
        Rc::new(move || {
            robots.remove_all();
            // The connection's own robot first, then others at random.
            let seeds = std::iter::once(String::new())
                .chain((1..OFFERED).map(|_| glib::uuid_string_random().to_string()));
            for (number, seed) in seeds.enumerate() {
                let face = Avatar::new(40);
                face.show(if seed.is_empty() { &id } else { &seed }, "");
                let pick = gtk::Button::builder()
                    .child(&face)
                    .css_classes(["flat", "robot-choice"])
                    .build();
                let name = i18n_f("Robot {number}", &[("number", &(number + 1))]);
                pick.set_tooltip_text(Some(&name));
                pick.update_property(&[gtk::accessible::Property::Label(&name)]);
                let (choice, show, button) = (choice.clone(), show.clone(), button.clone());
                pick.connect_clicked(move |_| {
                    {
                        let mut choice = choice.borrow_mut();
                        choice.robot = seed.clone();
                        choice.picture.clear();
                    }
                    show();
                    button.popdown();
                });
                robots.insert(&pick, -1);
            }
        })
    };
    offer();

    let more = gtk::Button::builder()
        .icon_name("view-refresh-symbolic")
        .tooltip_text(i18n("More Robots"))
        .build();
    more.update_property(&[gtk::accessible::Property::Label(&i18n("More Robots"))]);
    more.connect_clicked({
        let offer = offer.clone();
        move |_| offer()
    });
    let image = gtk::Button::with_label(&i18n("Choose Image…"));
    image.set_hexpand(true);
    image.connect_clicked({
        let (choice, show, button) = (choice.clone(), show.clone(), button.clone());
        move |widget| {
            button.popdown();
            let (choice, show) = (choice.clone(), show.clone());
            choose_image(widget, move |name| {
                choice.borrow_mut().take_picture(name);
                show();
            });
        }
    });
    let emoji = gtk::Button::with_label(&i18n("Choose Emoji…"));
    emoji.add_css_class("choose-emoji");
    emoji.set_hexpand(true);
    emoji.connect_clicked({
        let (choice, show, button, id) =
            (choice.clone(), show.clone(), button.clone(), id.to_owned());
        move |_| {
            button.popdown();
            let (choice, show, id) = (choice.clone(), show.clone(), id.clone());
            // On the button in the dialog, not the one in the popover,
            // which has just closed.
            crate::ui::emoji::pick(&button, move |dialog, emoji| {
                // On the color of the robot it stands in for.
                let robot = {
                    let choice = choice.borrow();
                    Robot::from_seed(if choice.robot.is_empty() {
                        &id
                    } else {
                        &choice.robot
                    })
                };
                match keep_emoji(dialog, emoji, Some(robot.background())) {
                    Ok(name) => {
                        choice.borrow_mut().take_picture(name);
                        show();
                    }
                    Err(e) => tracing::warn!("keeping the chosen emoji: {e}"),
                }
            });
        }
    });
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    actions.append(&image);
    actions.append(&emoji);
    actions.append(&more);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(6);
    content.set_margin_bottom(6);
    content.set_margin_start(6);
    content.set_margin_end(6);
    content.append(&robots);
    content.append(&actions);
    let popover = gtk::Popover::new();
    popover.set_child(Some(&content));
    button.set_popover(Some(&popover));

    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&avatar));
    overlay.add_overlay(&button);
    overlay.set_halign(gtk::Align::Center);
    overlay.upcast()
}

/// Ask for an image, and keep a copy of it, whose name `kept` gets.
pub(crate) fn choose_image(widget: &gtk::Button, kept: impl Fn(String) + 'static) {
    let images = gtk::FileFilter::new();
    images.set_name(Some(&i18n("Images")));
    images.add_mime_type("image/*");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&images);
    let dialog = gtk::FileDialog::builder()
        .title(i18n("Choose Image"))
        .modal(true)
        .filters(&filters)
        .default_filter(&images)
        .build();
    let window = widget.root().and_downcast::<gtk::Window>();
    dialog.open(window.as_ref(), None::<&gio::Cancellable>, move |chosen| {
        let Some(path) = chosen.ok().and_then(|file| file.path()) else {
            return;
        };
        glib::spawn_future_local(async move {
            match import_picture(path).await {
                Ok(name) => kept(name),
                Err(e) => tracing::warn!("keeping the chosen picture: {e}"),
            }
        });
    });
}
