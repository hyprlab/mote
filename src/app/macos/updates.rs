//! Updates on macOS, where Sparkle looks for them, shows them and installs
//! them (`crate::macos::updates`): the rail's indicator says that one is
//! waiting, and opens Sparkle's window. The same few names as the GNOME
//! app's `app::updates`, but for the state, which Sparkle keeps.

use relm4::prelude::*;

use crate::app::{AppModel, AppMsg};
use crate::i18n::i18n;
use crate::macos::updates;

#[derive(Debug)]
pub(crate) enum UpdateMsg {
    /// The rail's indicator.
    Show,
    /// Sparkle has found an update, or the one it found is gone.
    Waiting(bool),
}

impl AppModel {
    /// Called once the window is built, and GTK's app menu with it.
    pub(in crate::app) fn start_updates(&mut self, sender: &ComponentSender<Self>) {
        let input = sender.input_sender().clone();
        updates::start(move |waiting| input.emit(AppMsg::Update(UpdateMsg::Waiting(waiting))));
    }

    pub(in crate::app) fn on_update(
        &mut self,
        msg: UpdateMsg,
        _: &ComponentSender<Self>,
        _: &adw::ApplicationWindow,
    ) {
        match msg {
            UpdateMsg::Show => updates::check(),
            UpdateMsg::Waiting(waiting) => {
                self.rail
                    .show_update(waiting.then(|| i18n("Update Available")).as_deref());
            }
        }
    }

    /// The Settings switch, which is Sparkle's own setting.
    pub(in crate::app) fn set_update_checks(&mut self, on: bool, _: &ComponentSender<Self>) {
        updates::set_automatic(on);
    }
}
