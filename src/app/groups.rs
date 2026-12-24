//! The groups: which one the sidebar lists, and making, changing, ordering
//! and deleting them from the rail and the sidebar's menus.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use relm4::prelude::*;

use super::{AppModel, AppMsg};
use crate::config;
use crate::groups::Group;
use crate::i18n::{i18n, i18n_f};
use crate::ui::{avatar, group};

/// What the sidebar's menus offer: the groups, by key and by what they are
/// called, and each connection's. Kept by `rebuild_list`.
#[derive(Default)]
pub(super) struct GroupIndex {
    pub(super) choices: Vec<(String, String)>,
    pub(super) of: HashMap<String, String>,
}

pub(super) type SharedGroups = Rc<RefCell<GroupIndex>>;

/// A group just deleted, with what brings it back.
#[derive(Debug)]
pub(crate) struct Deleted {
    group: Group,
    at: usize,
    /// The connections that were in it.
    connections: Vec<String>,
}

impl AppModel {
    /// Make the groups and the connections agree after either changed, for
    /// the rail and the menus.
    pub(super) fn sync_groups(&mut self) {
        if self.groups.reconcile(&mut self.connections) {
            config::save_groups(self.groups.as_slice());
        }
        if self.groups.get(&self.settings.group).is_none() {
            self.settings.group = String::new();
        }
        let mut index = self.group_index.borrow_mut();
        index.choices = self.groups.choices();
        index.of = self
            .connections
            .iter()
            .map(|c| (c.id.clone(), c.group.clone()))
            .collect();
        drop(index);
        self.rail
            .update(self.groups.as_slice(), &self.settings.group, |key| {
                self.connections
                    .iter()
                    .any(|c| c.group == key && self.live.contains(&c.id))
            });
    }

    /// List the group at `key`, here and the next time the app opens.
    pub(super) fn show_group(&mut self, key: &str) {
        if self.settings.group != key {
            self.settings.group = key.to_owned();
            self.store_settings();
        }
    }

    /// A circle was clicked. The search, which looks in every group, ends.
    /// A session on screen stays there; a page about a connection in
    /// another group makes way.
    pub(super) fn pick_group(&mut self, key: &str) {
        self.search_bar.set_search_mode(false);
        self.query.clear();
        self.show_group(key);
        let elsewhere = self.selected_connection().is_some_and(|c| c.group != key);
        if elsewhere
            && self
                .selected
                .as_deref()
                .is_some_and(|id| self.session_page(id).is_none())
        {
            self.select(None);
        }
        self.rebuild_list();
    }

    /// Put connection `id` in the group at `key`. The sidebar stays on the
    /// group it lists.
    pub(super) fn set_group(&mut self, id: &str, key: &str) {
        let key = self.groups.key_for(key);
        let Some(conn) = self.connections.iter_mut().find(|c| c.id == id) else {
            return;
        };
        if conn.group == key {
            return;
        }
        conn.group = key;
        config::save_connections(&self.connections);
        self.rebuild_list();
        if self.selected.as_deref() == Some(id) {
            self.refresh_details();
        }
    }

    /// The dialog for a new group, which `connection` goes into if there is
    /// one, or for the group at `key`.
    pub(super) fn edit_group(
        &self,
        key: Option<String>,
        connection: Option<String>,
        root: &adw::ApplicationWindow,
        sender: &ComponentSender<Self>,
    ) {
        let input = sender.input_sender().clone();
        group::editor::present(root, &self.groups, key.clone().as_deref(), move |group| {
            input.emit(AppMsg::GroupEdited {
                key: key.clone(),
                connection: connection.clone(),
                group: Box::new(group),
            });
        });
    }

    pub(super) fn group_edited(
        &mut self,
        key: Option<String>,
        connection: Option<String>,
        group: Group,
    ) {
        let new = group.key().to_owned();
        match key {
            Some(old) => {
                let Some(place) = self.groups.get_mut(&old) else {
                    return;
                };
                *place = group;
                if old != new {
                    // Its connections carry its name.
                    for conn in self.connections.iter_mut().filter(|c| c.group == old) {
                        conn.group = new.clone();
                    }
                    if self.settings.group == old {
                        self.show_group(&new);
                    }
                }
            }
            None => {
                self.groups.insert(self.groups.len(), group);
                match connection.and_then(|id| self.connections.iter_mut().find(|c| c.id == id)) {
                    Some(conn) => conn.group = new,
                    // Made from the rail, it is shown, ready to fill.
                    None => {
                        config::save_groups(self.groups.as_slice());
                        return self.pick_group(&new);
                    }
                }
            }
        }
        config::save_groups(self.groups.as_slice());
        config::save_connections(&self.connections);
        self.rebuild_list();
        self.refresh_details();
    }

    /// Delete a group. Its connections go to the default group, and it can
    /// be brought back from the notice that says so.
    pub(super) fn delete_group(&mut self, key: &str, sender: &ComponentSender<Self>) {
        let Some((at, group)) = self.groups.remove(key) else {
            return;
        };
        let mut connections = Vec::new();
        for conn in self.connections.iter_mut().filter(|c| c.group == key) {
            conn.group.clear();
            connections.push(conn.id.clone());
        }
        if self.settings.group == key {
            self.show_group("");
        }
        config::save_groups(self.groups.as_slice());
        config::save_connections(&self.connections);
        self.rebuild_list();
        self.refresh_details();

        let toast = adw::Toast::new(&i18n_f("{name} deleted", &[("name", &group.title())]));
        toast.set_button_label(Some(&i18n("Undo")));
        let picture = group.picture.clone();
        let deleted = Cell::new(Some(Box::new(Deleted {
            group,
            at,
            connections,
        })));
        let restored = Rc::new(Cell::new(false));
        let (input, undone) = (sender.input_sender().clone(), restored.clone());
        toast.connect_button_clicked(move |_| {
            if let Some(deleted) = deleted.take() {
                undone.set(true);
                input.emit(AppMsg::RestoreGroup(deleted));
            }
        });
        // Its emoji's image goes once nothing can bring it back.
        toast.connect_dismissed(move |_| {
            if !restored.get() {
                avatar::delete_picture(&picture);
            }
        });
        self.toasts.add_toast(toast);
    }

    pub(super) fn restore_group(&mut self, deleted: Deleted) {
        let key = deleted.group.key().to_owned();
        // Made again by hand meanwhile, it is there already.
        if !self.groups.taken(&key, None) {
            self.groups.insert(deleted.at, deleted.group);
        }
        let key = self.groups.key_for(&key);
        // Those put in another group meanwhile stay there.
        for conn in self
            .connections
            .iter_mut()
            .filter(|c| c.group.is_empty() && deleted.connections.contains(&c.id))
        {
            conn.group = key.clone();
        }
        config::save_groups(self.groups.as_slice());
        config::save_connections(&self.connections);
        self.pick_group(&key);
    }

    /// Move a group to the gap before the one at `gap`.
    pub(super) fn move_group(&mut self, key: &str, gap: usize) {
        if self.groups.move_to_gap(key, gap) {
            config::save_groups(self.groups.as_slice());
            self.rebuild_list();
        }
    }

    /// Move a group past its neighbor.
    pub(super) fn nudge_group(&mut self, key: &str, down: bool) {
        let gap = self.groups.position(key).and_then(|at| {
            if down {
                Some(at + 2)
            } else {
                at.checked_sub(1)
            }
        });
        if let Some(gap) = gap {
            self.move_group(key, gap);
        }
    }
}
