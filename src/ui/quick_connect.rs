//! Quick Connect: a session to a server without saving a connection first.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::connection::{Connection, Kind, split_address};
use crate::i18n::i18n;
use crate::secrets::Password;
use crate::ui::editor::selected_kind;

/// Ask where to connect, then call `done` with the connection, filled in
/// from `base`, and the password typed, which may be empty.
pub(crate) fn present(
    parent: &impl IsA<gtk::Widget>,
    base: Connection,
    done: impl Fn(Connection, Password) + 'static,
) {
    let dialog = adw::Dialog::new();
    dialog.add_css_class("quick-connect");
    dialog.set_title(&i18n("Quick Connect"));
    dialog.set_content_width(420);

    let host = adw::EntryRow::new();
    host.set_title(&i18n("Address"));
    let protocol = adw::ComboRow::new();
    protocol.set_title(&i18n("Protocol"));
    let labels: Vec<&str> = Kind::ALL.iter().map(|k| k.name()).collect();
    protocol.set_model(Some(&gtk::StringList::new(&labels)));
    protocol.set_selected(kind_index(base.kind()));
    let port = adw::SpinRow::with_range(1.0, 65535.0, 1.0);
    port.set_title(&i18n("Port"));
    port.set_value(base.port.into());
    let username = adw::EntryRow::new();
    username.set_title(&i18n("User Name"));
    username.set_text(&base.username);
    let password = adw::PasswordEntryRow::new();
    password.set_title(&i18n("Password"));
    for row in [&host, &username, password.upcast_ref()] {
        row.set_activates_default(true);
    }
    let fields = adw::PreferencesGroup::new();
    for row in [
        host.upcast_ref::<gtk::Widget>(),
        protocol.upcast_ref(),
        port.upcast_ref(),
        username.upcast_ref(),
        password.upcast_ref(),
    ] {
        fields.add(row);
    }
    let connect = gtk::Button::with_label(&i18n("Connect"));
    connect.add_css_class("pill");
    connect.add_css_class("suggested-action");
    connect.set_halign(gtk::Align::Center);
    connect.set_sensitive(false);
    let button = adw::PreferencesGroup::new();
    button.add(&connect);
    let page = adw::PreferencesPage::new();
    page.add(&fields);
    page.add(&button);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&page));
    dialog.set_child(Some(&view));
    dialog.set_default_widget(Some(&connect));

    // The port follows the protocol while it is that protocol's own.
    let last = Rc::new(Cell::new(base.kind()));
    protocol.connect_selected_notify(glib::clone!(
        #[weak]
        port,
        move |row| {
            let kind = selected_kind(row);
            if port.value() as u16 == last.replace(kind).protocol().port() {
                port.set_value(kind.protocol().port().into());
            }
        }
    ));
    host.connect_changed(glib::clone!(
        #[weak]
        protocol,
        #[weak]
        connect,
        move |row| {
            let text = row.text();
            // An address that names its protocol chooses it; a Mac's is
            // vnc:// too.
            let named = if text.trim().starts_with("vnc://") {
                Some(Kind::Vnc)
            } else if text.trim().starts_with("rdp://") {
                Some(Kind::Rdp)
            } else {
                None
            };
            if let Some(kind) = named
                && selected_kind(&protocol).protocol() != kind.protocol()
            {
                protocol.set_selected(kind_index(kind));
            }
            let valid = split_address(&text).is_some();
            if valid || text.trim().is_empty() {
                row.remove_css_class("error");
            } else {
                row.add_css_class("error");
            }
            connect.set_sensitive(valid);
        }
    ));
    host.connect_map(|row| {
        row.grab_focus();
    });

    connect.connect_clicked(glib::clone!(
        #[weak]
        dialog,
        move |_| {
            // A port typed but not yet committed by leaving the field.
            port.update();
            let kind = selected_kind(&protocol);
            let connection = Connection {
                protocol: kind.protocol(),
                macos: kind == Kind::Macos,
                host: host.text().into(),
                port: port.value() as u16,
                username: username.text().into(),
                transient: true,
                ..base.clone()
            }
            .normalized();
            let password = Password::new(password.text().into());
            dialog.close();
            done(connection, password);
        }
    ));
    dialog.present(Some(parent));
}

fn kind_index(kind: Kind) -> u32 {
    Kind::ALL.iter().position(|k| *k == kind).unwrap_or(0) as u32
}
