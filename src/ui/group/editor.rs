//! The dialog a group is made or changed in: its name, its color, and an
//! emoji or an image in place of its initials.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use super::circle::GroupCircle;
use crate::groups::{Group, Groups, PALETTE, letters};
use crate::i18n::i18n;
use crate::ui::avatar::{self, Choice};

/// Ask for a group's name and looks, then call `done` with it. `key` is the
/// group to change, or `None` for a new one.
pub(crate) fn present(
    parent: &impl IsA<gtk::Widget>,
    groups: &Groups,
    key: Option<&str>,
    done: impl Fn(Group) + 'static,
) {
    let existing = key.and_then(|key| groups.get(key)).cloned();
    let is_new = existing.is_none();
    let group = existing.unwrap_or_else(|| Group {
        color: groups.next_color(),
        ..Group::default()
    });
    let title = if is_new { String::new() } else { group.title() };
    let color = Rc::new(RefCell::new(group.color.clone()));
    let choice = Rc::new(RefCell::new(Choice {
        picture: group.picture.clone(),
        ..Choice::default()
    }));
    let fills = Rc::new(Cell::new(group.fills));

    let dialog = adw::Dialog::new();
    dialog.set_title(&if is_new {
        i18n("New Group")
    } else {
        i18n("Edit Group")
    });
    dialog.set_content_width(420);
    let cancel = gtk::Button::with_label(&i18n("Cancel"));
    let save = gtk::Button::with_label(&if is_new { i18n("Add") } else { i18n("Save") });
    save.add_css_class("suggested-action");
    let header = adw::HeaderBar::new();
    header.set_show_start_title_buttons(false);
    header.set_show_end_title_buttons(false);
    header.pack_start(&cancel);
    header.pack_end(&save);

    let circle = GroupCircle::new(72);
    let name = adw::EntryRow::new();
    name.set_title(&i18n("Name"));
    name.set_text(&title);
    name.set_activates_default(true);
    // Every group's name, this one's where it stands, for its letters.
    let mut names: Vec<String> = groups.iter().map(Group::title).collect();
    let place = key.and_then(|key| groups.position(key)).unwrap_or_else(|| {
        names.push(String::new());
        names.len() - 1
    });
    let no_emoji = remove_button(&i18n("Remove Emoji"));
    let no_image = remove_button(&i18n("Remove Image"));
    let show: Rc<dyn Fn()> = Rc::new(glib::clone!(
        #[weak]
        circle,
        #[weak]
        name,
        #[weak]
        no_emoji,
        #[weak]
        no_image,
        #[strong]
        fills,
        #[strong]
        color,
        #[strong]
        choice,
        move || {
            let typed = name.text();
            let letters = if typed.trim().is_empty() {
                String::new()
            } else {
                let mut names = names.clone();
                names[place] = typed.trim().to_owned();
                letters(&names).swap_remove(place)
            };
            let group = Group {
                color: color.borrow().clone(),
                picture: choice.borrow().picture.clone(),
                fills: fills.get(),
                ..Group::default()
            };
            let pictured = !group.picture.is_empty();
            no_emoji.set_visible(pictured && !group.fills);
            no_image.set_visible(pictured && group.fills);
            circle.show(&letters, &group);
        }
    ));
    show();

    let looks = gtk::Box::new(gtk::Orientation::Vertical, 18);
    looks.append(&circle);
    looks.append(&swatches(&color, show.clone()));
    let top = adw::PreferencesGroup::new();
    top.add(&looks);
    let fields = adw::PreferencesGroup::new();
    fields.add(&name);
    // An emoji or an image, whichever was picked last.
    let take: Rc<dyn Fn(Option<String>, bool)> = Rc::new(glib::clone!(
        #[strong]
        choice,
        #[strong]
        fills,
        #[strong]
        show,
        move |name, image| {
            match name {
                Some(name) => choice.borrow_mut().take_picture(name),
                None => choice.borrow_mut().picture.clear(),
            }
            fills.set(image);
            show();
        }
    ));
    for remove in [&no_emoji, &no_image] {
        let take = take.clone();
        remove.connect_clicked(move |_| take(None, false));
    }
    fields.add(&emoji_row(&no_emoji, take.clone()));
    fields.add(&image_row(&no_image, take));
    let page = adw::PreferencesPage::new();
    page.add(&top);
    page.add(&fields);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&page));
    dialog.set_child(Some(&view));
    dialog.set_default_widget(Some(&save));

    let taken: Vec<String> = groups
        .iter()
        .filter(|g| Some(g.key()) != key)
        .map(|g| g.title().to_lowercase())
        .collect();
    let check = glib::clone!(
        #[weak]
        name,
        #[weak]
        save,
        move || {
            let typed = name.text().trim().to_lowercase();
            let repeated = taken.contains(&typed);
            if repeated {
                name.add_css_class("error");
            } else {
                name.remove_css_class("error");
            }
            save.set_sensitive(!typed.is_empty() && !repeated);
        }
    );
    check();
    name.connect_changed(move |_| {
        check();
        show();
    });
    cancel.connect_clicked(glib::clone!(
        #[weak]
        dialog,
        move |_| {
            dialog.close();
        }
    ));
    let saved = Rc::new(Cell::new(false));
    save.connect_clicked(glib::clone!(
        #[weak]
        dialog,
        #[strong]
        saved,
        #[strong]
        choice,
        move |_| {
            let typed = name.text().trim().to_owned();
            choice.borrow().settle(&group.picture);
            saved.set(true);
            done(Group {
                // Not renamed, the default group keeps the name the
                // language gives it.
                name: if typed == title {
                    group.name.clone()
                } else {
                    typed
                },
                is_default: group.is_default,
                color: color.borrow().clone(),
                picture: choice.borrow().picture.clone(),
                fills: fills.get(),
            });
            dialog.close();
        }
    ));
    dialog.connect_closed(move |_| {
        if !saved.get() {
            choice.borrow().abandon();
        }
    });
    dialog.present(Some(parent));
}

/// The palette, a round button for each color, and one for any other.
fn swatches(color: &Rc<RefCell<String>>, show: Rc<dyn Fn()>) -> gtk::Widget {
    let names = [
        i18n("Blue"),
        i18n("Teal"),
        i18n("Green"),
        i18n("Yellow"),
        i18n("Orange"),
        i18n("Red"),
        i18n("Pink"),
        i18n("Purple"),
        i18n("Slate"),
        i18n("Brown"),
    ];
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    row.set_halign(gtk::Align::Center);
    let custom = swatch(&i18n("Custom Color"));
    let palette: Rc<Vec<gtk::ToggleButton>> = Rc::new(
        PALETTE
            .into_iter()
            .zip(names)
            .map(|(value, name)| {
                let button = swatch(&name);
                button.set_child(Some(&dot(value)));
                button.set_group(Some(&custom));
                button.set_active(*color.borrow() == value);
                let (color, show) = (color.clone(), show.clone());
                button.connect_toggled(move |button| {
                    if button.is_active() {
                        *color.borrow_mut() = value.to_owned();
                        show();
                    }
                });
                row.append(&button);
                button
            })
            .collect(),
    );
    // The colors of the rainbow until there is a color of the user's own.
    let any = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    any.add_css_class("swatch-any");
    any.set_halign(gtk::Align::Center);
    any.set_valign(gtk::Align::Center);
    custom.set_child(Some(&any));
    // The button of the color there is.
    let mark = move |custom: &gtk::ToggleButton, value: &str| match PALETTE
        .iter()
        .position(|offered| *offered == value)
    {
        Some(at) => palette[at].set_active(true),
        None => {
            custom.set_child(Some(&dot(value)));
            custom.set_active(true);
        }
    };
    mark(&custom, &color.borrow().clone());
    row.append(&custom);
    let color = color.clone();
    custom.connect_clicked(move |custom| {
        let picker = gtk::ColorDialog::builder()
            .title(i18n("Custom Color"))
            .with_alpha(false)
            .build();
        let window = custom.root().and_downcast::<gtk::Window>();
        let now = gdk::RGBA::parse(color.borrow().as_str()).ok();
        picker.choose_rgba(
            window.as_ref(),
            now.as_ref(),
            None::<&gio::Cancellable>,
            glib::clone!(
                #[weak]
                custom,
                #[strong]
                color,
                #[strong]
                show,
                #[strong]
                mark,
                move |picked| {
                    if let Ok(picked) = picked {
                        *color.borrow_mut() = hex(&picked);
                    }
                    // Closed without one, back to the color before.
                    let value = color.borrow().clone();
                    mark(&custom, &value);
                    show();
                }
            ),
        );
    });
    row.upcast()
}

fn swatch(name: &str) -> gtk::ToggleButton {
    let button = gtk::ToggleButton::builder()
        .tooltip_text(name)
        .css_classes(["flat", "circular", "swatch"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    button
}

fn dot(color: &str) -> GroupCircle {
    let circle = GroupCircle::new(24);
    circle.show(
        "",
        &Group {
            color: color.to_owned(),
            ..Group::default()
        },
    );
    circle
}

/// A color as `groups.toml` has it, `#rrggbb`.
fn hex(color: &gdk::RGBA) -> String {
    let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        byte(color.red()),
        byte(color.green()),
        byte(color.blue())
    )
}

fn remove_button(name: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name("edit-clear-symbolic")
        .tooltip_text(name)
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    button
}

/// The row that puts an emoji on the group. `take` gets the name it is kept
/// under, and that it isn't an image.
fn emoji_row(remove: &gtk::Button, take: Rc<dyn Fn(Option<String>, bool)>) -> adw::ActionRow {
    let pick = gtk::Button::builder()
        .label(i18n("Choose Emoji…"))
        .valign(gtk::Align::Center)
        .css_classes(["choose-emoji"])
        .build();
    pick.connect_clicked(move |button| {
        let take = take.clone();
        crate::ui::emoji::pick(button, move |dialog, emoji| {
            match avatar::keep_emoji(dialog, emoji, None) {
                Ok(name) => take(Some(name), false),
                Err(e) => tracing::warn!("keeping the chosen emoji: {e}"),
            }
        });
    });
    let row = adw::ActionRow::new();
    row.set_title(&i18n("Emoji"));
    row.add_suffix(remove);
    row.add_suffix(&pick);
    row
}

/// The row that puts an image of the user's own on the group.
fn image_row(remove: &gtk::Button, take: Rc<dyn Fn(Option<String>, bool)>) -> adw::ActionRow {
    let pick = gtk::Button::builder()
        .label(i18n("Choose Image…"))
        .valign(gtk::Align::Center)
        .build();
    pick.connect_clicked(move |button| {
        let take = take.clone();
        avatar::choose_image(button, move |name| take(Some(name), true));
    });
    let row = adw::ActionRow::new();
    row.set_title(&i18n("Image"));
    row.add_suffix(remove);
    row.add_suffix(&pick);
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_color_is_kept_as_it_reads() {
        for value in PALETTE.into_iter().chain(["#000000", "#ffffff", "#0a7f01"]) {
            assert_eq!(hex(&gdk::RGBA::parse(value).unwrap()), value);
        }
    }
}
