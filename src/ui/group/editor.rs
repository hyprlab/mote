//! The dialog a group is made or changed in: its name, its color, and an
//! emoji in place of its initials.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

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

    let dialog = adw::Dialog::new();
    dialog.set_title(&if is_new {
        i18n("New Group")
    } else {
        i18n("Edit Group")
    });
    dialog.set_content_width(400);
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
    let show = Rc::new(glib::clone!(
        #[weak]
        circle,
        #[weak]
        name,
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
            circle.show(&letters, &color.borrow(), &choice.borrow().picture);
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
    fields.add(&emoji_row(&choice, show.clone()));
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

/// The palette, a round button for each color.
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
    let mut first: Option<gtk::ToggleButton> = None;
    for (value, name) in PALETTE.into_iter().zip(names) {
        let circle = GroupCircle::new(24);
        circle.show("", value, "");
        let button = gtk::ToggleButton::builder()
            .child(&circle)
            .tooltip_text(&name)
            .css_classes(["flat", "circular", "swatch"])
            .build();
        button.update_property(&[gtk::accessible::Property::Label(&name)]);
        button.set_group(first.as_ref());
        first.get_or_insert_with(|| button.clone());
        button.set_active(*color.borrow() == value);
        let (color, show) = (color.clone(), show.clone());
        button.connect_toggled(move |button| {
            if button.is_active() {
                *color.borrow_mut() = value.to_owned();
                show();
            }
        });
        row.append(&button);
    }
    row.upcast()
}

/// The row that puts an emoji on the group, or takes it off again.
fn emoji_row(choice: &Rc<RefCell<Choice>>, show: Rc<dyn Fn()>) -> adw::ActionRow {
    let row = adw::ActionRow::new();
    row.set_title(&i18n("Emoji"));
    let clear = gtk::Button::builder()
        .icon_name("edit-clear-symbolic")
        .tooltip_text(i18n("Remove Emoji"))
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .visible(!choice.borrow().picture.is_empty())
        .build();
    clear.update_property(&[gtk::accessible::Property::Label(&i18n("Remove Emoji"))]);
    let pick = gtk::Button::builder()
        .label(i18n("Choose Emoji…"))
        .valign(gtk::Align::Center)
        .css_classes(["choose-emoji"])
        .build();
    clear.connect_clicked({
        let (choice, show) = (choice.clone(), show.clone());
        move |clear| {
            choice.borrow_mut().picture.clear();
            clear.set_visible(false);
            show();
        }
    });
    pick.connect_clicked({
        let (choice, clear) = (choice.clone(), clear.clone());
        move |button| {
            let (choice, show, clear) = (choice.clone(), show.clone(), clear.clone());
            crate::ui::emoji::pick(button, move |dialog, emoji| {
                match avatar::keep_emoji(dialog, emoji, None) {
                    Ok(name) => {
                        choice.borrow_mut().take_picture(name);
                        clear.set_visible(true);
                        show();
                    }
                    Err(e) => tracing::warn!("keeping the chosen emoji: {e}"),
                }
            });
        }
    });
    row.add_suffix(&clear);
    row.add_suffix(&pick);
    row
}
