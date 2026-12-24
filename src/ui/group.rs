//! Choosing a connection's group, and the dialogs that name one. Names are
//! picked from the groups there are, so a group is never split by a typing
//! slip, and a name typed for a new one that differs from an existing one
//! only in case is that one.

pub(crate) mod circle;
pub(crate) mod editor;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;

use crate::i18n::i18n;

/// Ask for a new group's name, then call `done` with it, or with `None` if
/// the dialog was cancelled.
fn ask_name(parent: &impl IsA<gtk::Widget>, done: impl Fn(Option<String>) + 'static) {
    let dialog = adw::AlertDialog::new(Some(&i18n("New Group")), None);
    let entry = gtk::Entry::new();
    // Enter answers with the default response, while it is enabled.
    entry.set_activates_default(true);
    entry.set_placeholder_text(Some(&i18n("Name")));
    entry.update_property(&[gtk::accessible::Property::Label(&i18n("Name"))]);
    dialog.set_extra_child(Some(&entry));
    dialog.add_responses(&[("cancel", &i18n("Cancel")), ("ok", &i18n("Add"))]);
    dialog.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("ok"));
    dialog.set_close_response("cancel");
    let filled = |entry: &gtk::Entry| !entry.text().trim().is_empty();
    dialog.set_response_enabled("ok", filled(&entry));
    entry.connect_changed({
        let dialog = dialog.clone();
        move |entry| dialog.set_response_enabled("ok", filled(entry))
    });
    dialog.connect_response(None, move |_, response| {
        done((response == "ok").then(|| entry.text().trim().to_owned()));
    });
    dialog.present(Some(parent));
}

/// The editor's Group row: the groups there are, in the rail's order, and
/// New Group…, which asks for a name. A new one is made when the connection
/// is saved in it.
#[derive(Clone)]
pub(crate) struct GroupRow {
    pub(crate) row: adw::ComboRow,
    /// Each group's key and what it is called.
    groups: Rc<RefCell<Vec<(String, String)>>>,
    /// The choice before New Group…, to go back to if it is cancelled.
    before: Rc<Cell<u32>>,
    /// Set while the row's choices are replaced, which changes its selection.
    quiet: Rc<Cell<bool>>,
}

impl GroupRow {
    pub(crate) fn new(current: &str, groups: Vec<(String, String)>) -> Self {
        let row = adw::ComboRow::new();
        row.set_title(&i18n("Group"));
        let this = Self {
            row,
            groups: Rc::new(RefCell::new(groups)),
            before: Rc::new(Cell::new(0)),
            quiet: Rc::new(Cell::new(false)),
        };
        this.fill(current);
        let this2 = this.clone();
        this.row.connect_selected_notify(move |_| this2.picked());
        this
    }

    /// The chosen group's key.
    pub(crate) fn group(&self) -> String {
        self.groups
            .borrow()
            .get(self.row.selected() as usize)
            .map(|(key, _)| key.clone())
            .unwrap_or_default()
    }

    /// Offer the groups, and choose the one at `chosen`.
    fn fill(&self, chosen: &str) {
        let groups = self.groups.borrow();
        let new = i18n("New Group…");
        let labels: Vec<&str> = groups
            .iter()
            .map(|(_, title)| title.as_str())
            .chain([new.as_str()])
            .collect();
        let at = groups.iter().position(|(key, _)| key == chosen);
        let at = at.unwrap_or(0) as u32;
        self.quiet.set(true);
        self.row.set_model(Some(&gtk::StringList::new(&labels)));
        self.row.set_selected(at);
        self.quiet.set(false);
        self.before.set(at);
    }

    /// The group called `name`, added if there is none.
    fn named(&self, name: &str) -> String {
        let mut groups = self.groups.borrow_mut();
        let typed = name.trim().to_lowercase();
        if let Some((key, _)) = groups.iter().find(|(_, t)| t.to_lowercase() == typed) {
            return key.clone();
        }
        let name = name.trim().to_owned();
        groups.push((name.clone(), name.clone()));
        name
    }

    fn picked(&self) {
        if self.quiet.get() {
            return;
        }
        let selected = self.row.selected();
        if (selected as usize) < self.groups.borrow().len() {
            self.before.set(selected);
            return;
        }
        let this = self.clone();
        ask_name(&self.row, move |name| match name {
            Some(name) => {
                let key = this.named(&name);
                this.fill(&key);
            }
            None => {
                this.quiet.set(true);
                this.row.set_selected(this.before.get());
                this.quiet.set(false);
            }
        });
    }
}
