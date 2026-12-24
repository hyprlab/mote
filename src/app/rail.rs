//! The rail beside the connection list, as in Cargo: Quick Connect at its
//! head, under a rule a circle for each group, then New Group, and Settings
//! at its foot, with a waiting update's icon above it (`app::updates`). A
//! click on a circle lists that group's connections. The
//! group on screen is marked by a bar at the window's edge, the item under
//! the pointer is named beside it at once, a right click or a hold opens a
//! group's menu, a dragged circle moves its group, and a connection dropped
//! on one goes into it.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use super::AppMsg;
use super::updates::UpdateMsg;
use crate::groups::{Group, letters};
use crate::i18n::{i18n, i18n_f};
use crate::ui::group::circle::GroupCircle;

mod dnd;
mod label;

pub(super) use dnd::is_group;

/// The strip's width.
const WIDTH: i32 = 64;
/// The circles' size.
const CIRCLE: i32 = 34;
/// The update indicator's icon, Hylki's: from the GNOME Icon Library, its
/// strokes drawn as fills so that GTK recolors it.
const UPDATE_ICON: &str = "arrows-circle-rotated-symbolic";
/// The widget name of the indicator's row, which tells it from Settings.
const UPDATE_ROW: &str = "rail-update";

pub(super) struct Rail {
    pub(super) root: gtk::Box,
    scroller: gtk::ScrolledWindow,
    input: relm4::Sender<AppMsg>,
    /// What the circles were made for, to make them again only when it
    /// changes: a row made again loses the focus and the pointer.
    shown: RefCell<Vec<Group>>,
    circles: RefCell<Vec<Circle>>,
    foot: gtk::ListBox,
    /// The update indicator while there is one, and its name.
    update: RefCell<Option<(String, gtk::ListBoxRow)>>,
}

/// A group's circle in the strip.
struct Circle {
    key: String,
    title: String,
    row: gtk::ListBoxRow,
    /// Shown while a session to one of its connections is connected.
    dot: gtk::Box,
}

impl Rail {
    pub(super) fn new(input: &relm4::Sender<AppMsg>) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.add_css_class("rail");
        root.set_size_request(WIDTH, -1);
        root.set_hexpand(false);
        let scroller = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        root.append(&scroller);
        let rule = rule();
        rule.add_css_class("rail-settings-rule");
        root.append(&rule);
        let foot = strip();
        foot.append(&item(
            &gtk::Image::from_icon_name("emblem-system-symbolic"),
            &i18n("Settings"),
        ));
        let picked = input.clone();
        foot.connect_row_activated(move |_, row| {
            picked.emit(if row.widget_name() == UPDATE_ROW {
                AppMsg::Update(UpdateMsg::Show)
            } else {
                AppMsg::OpenSettings
            });
        });
        root.append(&foot);
        Self {
            root,
            scroller,
            input: input.clone(),
            shown: RefCell::default(),
            circles: RefCell::default(),
            foot,
            update: RefCell::default(),
        }
    }

    /// The update indicator above Settings, by its name, or None for none.
    pub(super) fn show_update(&self, name: Option<&str>) {
        let mut update = self.update.borrow_mut();
        if update.as_ref().map(|(name, _)| name.as_str()) == name {
            return;
        }
        if let Some((_, row)) = update.take() {
            self.foot.remove(&row);
        }
        *update = name.map(|name| {
            let icon = gtk::Image::from_icon_name(UPDATE_ICON);
            icon.add_css_class("rail-update");
            let row = item(&icon, name);
            row.set_widget_name(UPDATE_ROW);
            self.foot.prepend(&row);
            (name.to_owned(), row)
        });
    }

    /// Show `groups`, the one at `picked` marked, and a dot on each that
    /// `live` says has a session.
    pub(super) fn update(&self, groups: &[Group], picked: &str, live: impl Fn(&str) -> bool) {
        if *self.shown.borrow() != groups {
            self.rebuild(groups);
            self.shown.replace(groups.to_vec());
        }
        for circle in self.circles.borrow().iter() {
            let on = circle.key == picked;
            if on {
                circle.row.add_css_class("rail-picked");
            } else {
                circle.row.remove_css_class("rail-picked");
            }
            let connected = live(&circle.key);
            circle.dot.set_visible(connected);
            let name = if connected {
                i18n_f("{name}, connected", &[("name", &circle.title)])
            } else {
                circle.title.clone()
            };
            circle
                .row
                .update_property(&[gtk::accessible::Property::Label(&name)]);
            circle
                .row
                .update_state(&[gtk::accessible::State::Selected(Some(on))]);
        }
    }

    fn rebuild(&self, groups: &[Group]) {
        let list = strip();
        let quick = item(
            &disc("mote-quick-connect-symbolic", "rail-quick"),
            &i18n("Quick Connect"),
        );
        list.append(&quick);
        let titles: Vec<String> = groups.iter().map(Group::title).collect();
        let circles: Vec<Circle> = groups
            .iter()
            .zip(letters(&titles))
            .map(|(group, letters)| circle(group, &letters))
            .collect();
        for circle in &circles {
            list.append(&circle.row);
        }
        let add = item(&disc("list-add-symbolic", "rail-add"), &i18n("New Group"));
        list.append(&add);
        // By place, not by row: the handler lives on the list, which holds
        // the rows.
        list.set_header_func(|row, _| {
            if row.index() == 1 {
                let rule = rule();
                rule.add_css_class("rail-divider");
                row.set_header(Some(&rule));
            } else {
                row.set_header(None::<&gtk::Widget>);
            }
        });
        let keys: Rc<Vec<String>> = Rc::new(circles.iter().map(|c| c.key.clone()).collect());
        let (input, picks) = (self.input.clone(), keys.clone());
        list.connect_row_activated(move |_, row| {
            input.emit(match row.index() {
                0 => AppMsg::QuickConnect,
                at => match picks.get(at as usize - 1) {
                    Some(key) => AppMsg::PickGroup(key.clone()),
                    None => AppMsg::NewGroup(None),
                },
            });
        });
        dnd::drop_target(&list, &self.scroller, keys, &self.input);
        self.scroller.set_child(Some(&list));
        self.circles.replace(circles);
    }
}

fn strip() -> gtk::ListBox {
    let list = gtk::ListBox::new();
    // Picks come by activation alone: GTK's own selection follows the
    // focus, and a menu closing hands the focus back to its row, which
    // would move the mark with no pick.
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("navigation-sidebar");
    list.add_css_class("rail-list");
    list
}

fn rule() -> gtk::Separator {
    let rule = gtk::Separator::new(gtk::Orientation::Horizontal);
    rule.add_css_class("rail-rule");
    rule
}

fn circle(group: &Group, letters: &str) -> Circle {
    let face = GroupCircle::new(CIRCLE);
    face.show(letters, group);
    let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    dot.add_css_class("rail-dot");
    dot.set_halign(gtk::Align::End);
    dot.set_valign(gtk::Align::End);
    dot.set_can_target(false);
    dot.set_visible(false);
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&face));
    overlay.add_overlay(&dot);
    let title = group.title();
    let row = item(&overlay, &title);
    attach_menu(&row, group);
    dnd::drag_source(&row, group.key());
    Circle {
        key: group.key().to_owned(),
        title,
        row,
        dot,
    }
}

/// An icon on a disc the circles' size.
fn disc(icon: &str, class: &str) -> gtk::Widget {
    let image = gtk::Image::from_icon_name(icon);
    image.add_css_class("rail-disc");
    image.add_css_class(class);
    image.set_size_request(CIRCLE, CIRCLE);
    if class != "rail-add" {
        return image.upcast();
    }
    let ring = gtk::DrawingArea::new();
    ring.set_can_target(false);
    ring.set_draw_func(draw_ring);
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&image));
    overlay.add_overlay(&ring);
    overlay.upcast()
}

/// New Group's ring, drawn as one cairo arc. CSS borders, outlines and
/// inset shadows on a rounded box are all drawn in slices by GSK, and at
/// some fractional scales (125%) the seams show as bright ticks at the four
/// compass points.
fn draw_ring(area: &gtk::DrawingArea, cr: &gtk::cairo::Context, w: i32, h: i32) {
    let color = area.color();
    let (w, h) = (f64::from(w), f64::from(h));
    let line = 2.0;
    cr.set_source_rgba(
        color.red().into(),
        color.green().into(),
        color.blue().into(),
        f64::from(color.alpha()) * 0.18,
    );
    cr.set_line_width(line);
    cr.arc(
        w / 2.0,
        h / 2.0,
        w.min(h) / 2.0 - line / 2.0,
        0.0,
        std::f64::consts::TAU,
    );
    let _ = cr.stroke();
}

/// One item of the strip: its icon or circle in the middle, with the mark
/// at the window's edge and the label beside it under the pointer.
fn item(child: &impl IsA<gtk::Widget>, name: &str) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.add_css_class("rail-row");
    child.set_halign(gtk::Align::Center);
    child.set_valign(gtk::Align::Center);
    let marker = gtk::Box::new(gtk::Orientation::Vertical, 0);
    marker.add_css_class("rail-marker");
    marker.set_halign(gtk::Align::Start);
    marker.set_valign(gtk::Align::Center);
    marker.set_can_target(false);
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(child));
    overlay.add_overlay(&marker);
    row.set_child(Some(&overlay));
    row.update_property(&[gtk::accessible::Property::Label(name)]);
    label::attach(&row, name);
    row
}

/// The icon or circle of an item, inside its row.
fn face(row: &gtk::ListBoxRow) -> Option<gtk::Widget> {
    row.child().and_downcast::<gtk::Overlay>()?.child()
}

/// Where an item's icon or circle lies in its row, with `gap` to either
/// side, for what points at it.
fn face_area(row: &gtk::ListBoxRow, gap: f32) -> Option<gdk::Rectangle> {
    let bounds = face(row)?.compute_bounds(row)?;
    Some(gdk::Rectangle::new(
        (bounds.x() - gap) as i32,
        bounds.y() as i32,
        (bounds.width() + 2.0 * gap).ceil() as i32,
        bounds.height().ceil() as i32,
    ))
}

/// A group's menu: on its circle, and on its heading among search results.
/// `up` and `down` say whether it can move that way.
pub(super) fn group_menu(key: &str, is_default: bool, up: bool, down: bool) -> gio::Menu {
    let item = |label: String, action: &str| {
        let item = gio::MenuItem::new(Some(&label), None);
        item.set_action_and_target_value(Some(action), Some(&key.to_variant()));
        item
    };
    let menu = gio::Menu::new();
    let change = gio::Menu::new();
    change.append_item(&item(i18n("Edit Group…"), "win.edit-group"));
    if up {
        change.append_item(&item(i18n("Move Up"), "win.group-up"));
    }
    if down {
        change.append_item(&item(i18n("Move Down"), "win.group-down"));
    }
    menu.append_section(None, &change);
    if !is_default {
        let delete = gio::Menu::new();
        delete.append_item(&item(i18n("Delete Group"), "win.delete-group"));
        menu.append_section(None, &delete);
    }
    menu
}

/// The menu a circle opens on a right click, a hold, the Menu key or
/// Shift+F10. Made when it opens and gone once it closes, so no menu waits
/// on every circle.
fn attach_menu(row: &gtk::ListBoxRow, group: &Group) {
    let (key, is_default) = (group.key().to_owned(), group.is_default);
    let open = Rc::new(glib::clone!(
        #[weak]
        row,
        move || {
            // The rows are Quick Connect, the groups, then New Group.
            let up = row.index() > 1;
            let down = row
                .parent()
                .and_downcast::<gtk::ListBox>()
                .is_some_and(|list| list.row_at_index(row.index() + 2).is_some());
            let menu = group_menu(&key, is_default, up, down);
            let menu = gtk::PopoverMenu::from_model(Some(&menu));
            menu.set_position(gtk::PositionType::Right);
            menu.set_parent(&row);
            menu.set_pointing_to(face_area(&row, 6.0).as_ref());
            menu.connect_closed(|menu| {
                // Its action runs after it closes, and needs it in place.
                let menu = menu.clone();
                glib::idle_add_local_once(move || menu.unparent());
            });
            menu.popup();
        }
    ));
    let click = gtk::GestureClick::new();
    click.set_button(gdk::BUTTON_SECONDARY);
    let show = open.clone();
    click.connect_pressed(move |gesture, _, _, _| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        show();
    });
    row.add_controller(click);
    let hold = gtk::GestureLongPress::new();
    hold.set_touch_only(true);
    let show = open.clone();
    hold.connect_pressed(move |gesture, _, _| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        show();
    });
    row.add_controller(hold);
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, mods| {
        if (key == gdk::Key::Menu && mods.is_empty())
            || (key == gdk::Key::F10 && mods == gdk::ModifierType::SHIFT_MASK)
        {
            open();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    row.add_controller(keys);
}
