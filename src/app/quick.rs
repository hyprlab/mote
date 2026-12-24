//! Quick Connect's sessions: a connection that is listed while its session
//! is open and is never saved, unless it is kept from its menu.

use relm4::prelude::*;

use super::{AppModel, AppMsg};
use crate::connection::Connection;
use crate::secrets::Password;
use crate::ui::quick_connect;

impl AppModel {
    pub(super) fn ask_quick_connect(
        &self,
        root: &adw::ApplicationWindow,
        sender: &ComponentSender<Self>,
    ) {
        let input = sender.input_sender().clone();
        quick_connect::present(root, self.new_connection(), move |connection, password| {
            input.emit(AppMsg::QuickStart(Box::new(connection), password));
        });
    }

    /// Open a session to a connection that isn't saved.
    pub(super) fn quick_start(
        &mut self,
        connection: Connection,
        password: Password,
        sender: &ComponentSender<Self>,
    ) {
        let id = connection.id.clone();
        self.connections.push(connection);
        self.quick.insert(id.clone(), password);
        self.connect(&id, sender);
    }

    /// Its session closed: a connection never saved goes with it.
    pub(super) fn drop_quick(&mut self, id: &str) {
        self.quick.remove(id);
        self.connections.retain(|c| !(c.transient && c.id == id));
    }

    /// The editor on a connection: to change it, or to keep one that Quick
    /// Connect opened, with the password that signed in.
    pub(super) fn edit(
        &mut self,
        id: &str,
        sender: &ComponentSender<Self>,
        root: &adw::ApplicationWindow,
    ) {
        let Some(mut conn) = self.connections.iter().find(|c| c.id == id).cloned() else {
            return;
        };
        let is_new = std::mem::take(&mut conn.transient);
        let password = self.quick.get(id).cloned();
        self.open_editor(conn, is_new, password, sender, root);
    }
}
