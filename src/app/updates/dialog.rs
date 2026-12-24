//! The update dialog, after Sparkle's on macOS: what was found, with Update,
//! Later or Skip This Version; then the progress; then Restart Now. The
//! packages' dialog gives the command instead, since installing them needs
//! the administrator. It opens when asked for (the rail's indicator, the
//! main menu), never by itself.

use std::sync::atomic::Ordering;

use adw::prelude::*;
use gtk::glib;
use relm4::prelude::*;

use super::{State, UpdateMsg, send};
use crate::app::AppModel;
use crate::i18n::{i18n, i18n_f};
use crate::updates::{self, Found, Install};

/// The release page for a version, where its notes are.
fn release_notes_url(version: &str) -> String {
    format!("{}/releases/tag/v{version}", env!("CARGO_PKG_REPOSITORY"))
}

impl AppModel {
    /// Whether the update dialog is the one on screen.
    pub(super) fn watching(&self, root: &adw::ApplicationWindow) -> bool {
        self.updates.dialog.is_some()
            && self.updates.dialog.as_ref().map(|d| d.upcast_ref())
                == root.visible_dialog().as_ref()
    }

    /// Show the dialog for where the update stands, unless another dialog
    /// is open: whatever is being edited in it comes first, and the
    /// indicator stays.
    pub(super) fn show_update_dialog(
        &mut self,
        sender: &ComponentSender<Self>,
        root: &adw::ApplicationWindow,
    ) {
        if root.visible_dialog().is_some() && !self.watching(root) {
            return;
        }
        self.close_update_dialog();
        let dialog = match self.updates.state.clone() {
            State::Available(found) => self.available_dialog(&found, sender),
            State::Installing(found, done) => self.installing_dialog(&found, done),
            State::Ready(version) => self.ready_dialog(version.map(|v| v.display()), sender),
            State::Idle | State::Checking => return,
        };
        dialog.present(Some(root));
        self.updates.dialog = Some(dialog);
    }

    pub(super) fn close_update_dialog(&mut self) {
        self.updates.progress = None;
        if let Some(dialog) = self.updates.dialog.take() {
            dialog.force_close();
        }
    }

    /// The answer to a check that found nothing, or what went wrong. Not
    /// over another dialog, where a toast says it.
    pub(super) fn say(&self, heading: &str, body: &str, root: &adw::ApplicationWindow) {
        if root.visible_dialog().is_some() {
            self.toast(heading);
            return;
        }
        let dialog = adw::AlertDialog::new(Some(heading), Some(body));
        dialog.add_response("ok", &i18n("OK"));
        dialog.present(Some(root));
    }

    fn available_dialog(&self, found: &Found, sender: &ComponentSender<Self>) -> adw::AlertDialog {
        let version = found.version.as_ref().map(|v| v.display());
        // The version leads, in the heading: it is what the dialog is about.
        let heading = match &version {
            Some(v) => i18n_f("Mote {version} is available", &[("version", v)]),
            None => i18n("Update Available"),
        };
        let old = updates::running().display();
        let mut body =
            glib::markup_escape_text(&i18n_f("You have {old}.", &[("old", &old)])).to_string();
        // The release notes are a link under that line rather than a button
        // of their own, a row shorter.
        if let Some(v) = &version {
            body.push_str(&format!(
                "\n<a href=\"{}\">{}</a>",
                glib::markup_escape_text(&release_notes_url(v)),
                glib::markup_escape_text(&i18n("Release Notes"))
            ));
        }
        let command = self.updates.install.as_ref().and_then(Install::command);
        if command.is_some() {
            body.push_str("\n\n");
            body.push_str(&glib::markup_escape_text(&i18n(
                "Install it with Software, or in a terminal:",
            )));
        }
        let dialog = adw::AlertDialog::new(Some(&heading), Some(&body));
        dialog.set_body_use_markup(true);
        if let Some(command) = command {
            dialog.set_extra_child(Some(&command_label(command)));
        }
        if version.is_some() {
            dialog.add_response("skip", &i18n("Skip This Version"));
        }
        dialog.add_response("later", &i18n("Later"));
        let main = if command.is_some() {
            dialog.add_response("copy", &i18n("Copy Command"));
            "copy"
        } else {
            dialog.add_response("update", &i18n("Update"));
            "update"
        };
        dialog.set_response_appearance(main, adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some(main));
        dialog.set_close_response("later");
        let input = sender.input_sender().clone();
        dialog.connect_response(None, move |dialog, response| match response {
            "skip" => {
                if let Some(v) = &version {
                    send(&input, UpdateMsg::Skip(v.clone()));
                }
            }
            "update" => send(&input, UpdateMsg::Install),
            "copy" => {
                if let Some(command) = command {
                    dialog.clipboard().set_text(command);
                }
            }
            _ => {}
        });
        dialog
    }

    fn installing_dialog(&mut self, found: &Found, done: u32) -> adw::AlertDialog {
        let heading = match &found.version {
            Some(v) => i18n_f("Updating to {version}", &[("version", &v.display())]),
            None => i18n("Updating Mote"),
        };
        let dialog = adw::AlertDialog::new(Some(&heading), None);
        let bar = gtk::ProgressBar::new();
        bar.set_fraction(f64::from(done) / 100.0);
        bar.set_margin_top(6);
        bar.update_property(&[gtk::accessible::Property::Label(&heading)]);
        dialog.set_extra_child(Some(&bar));
        self.updates.progress = Some(bar);
        // The AppImage's download can stop; the portal's update cannot.
        // Either goes out of the way, and the rail's indicator brings it
        // back.
        if matches!(self.updates.install, Some(Install::AppImage(_))) {
            dialog.add_response("cancel", &i18n("Cancel"));
            let cancel = self.updates.cancel.clone();
            dialog.connect_response(Some("cancel"), move |_, _| {
                cancel.store(true, Ordering::Relaxed);
            });
        }
        dialog.add_response("hide", &i18n("Hide"));
        dialog.set_default_response(Some("hide"));
        dialog.set_close_response("hide");
        dialog
    }

    fn ready_dialog(
        &self,
        version: Option<String>,
        sender: &ComponentSender<Self>,
    ) -> adw::AlertDialog {
        let (heading, mut body) = match &version {
            Some(v) => (
                i18n_f("Updated to {version}", &[("version", v)]),
                i18n("Restart to use it."),
            ),
            None => (
                i18n("Restart to Update"),
                i18n("A newer version of Mote is installed. Restart to use it."),
            ),
        };
        if !self.sessions.is_empty() {
            body.push_str("\n\n");
            body.push_str(&i18n("Open sessions are disconnected."));
        }
        let dialog = adw::AlertDialog::new(Some(&heading), Some(&body));
        dialog.add_responses(&[("later", &i18n("Later")), ("restart", &i18n("Restart Now"))]);
        dialog.set_response_appearance("restart", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("restart"));
        dialog.set_close_response("later");
        let input = sender.input_sender().clone();
        dialog.connect_response(Some("restart"), move |_, _| {
            send(&input, UpdateMsg::Restart);
        });
        dialog
    }
}

/// The command that installs the update, to select or copy.
fn command_label(command: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(command));
    label.set_selectable(true);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label.set_justify(gtk::Justification::Center);
    label.add_css_class("monospace");
    // The dialog gives it the focus, which selects it all; the command reads
    // better unmarked, and Copy Command copies it.
    label.connect_map(|label| {
        let label = label.clone();
        glib::idle_add_local_once(move || label.select_region(0, 0));
    });
    label
}
