//! The Settings window's changes, applied and saved.

use relm4::prelude::*;

use super::{AppModel, AppMsg};
use crate::config::{self, ColorScheme};
use crate::ui::preferences::{PrefChange, Preferences};
use crate::ui::session::SessionInput;

impl AppModel {
    pub(super) fn open_settings(
        &mut self,
        sender: &ComponentSender<Self>,
        root: &adw::ApplicationWindow,
    ) {
        let prefs = self.prefs.get_or_insert_with(|| {
            let prefs = Preferences::builder()
                .transient_for(root)
                .launch(self.settings.clone())
                .forward(sender.input_sender(), AppMsg::Pref);
            crate::platform::keep_windowed(prefs.widget());
            prefs
        });
        crate::platform::present(prefs.widget());
    }

    pub(super) fn apply_pref(&mut self, change: PrefChange, sender: &ComponentSender<Self>) {
        let mut redetail = false;
        let s = &mut self.settings;
        let relist = match change {
            PrefChange::ColorScheme(scheme) => {
                s.color_scheme = scheme;
                apply_color_scheme(scheme);
                false
            }
            PrefChange::Sort(order) => {
                s.sort = order;
                true
            }
            PrefChange::ShowHosts(on) => {
                s.show_hosts = on;
                true
            }
            PrefChange::ShowAvatars(on) => {
                s.show_avatars = on;
                true
            }
            PrefChange::ShowLargeAvatars(on) => {
                s.show_large_avatars = on;
                redetail = true;
                false
            }
            PrefChange::DefaultPort(port) => {
                s.default_port = port;
                false
            }
            PrefChange::DefaultUsername(name) => {
                s.default_username = name;
                false
            }
            PrefChange::DefaultDomain(domain) => {
                s.default_domain = domain;
                false
            }
            PrefChange::DefaultSize(resolution, scaling) => {
                s.default_resolution = resolution;
                s.default_scaling = scaling;
                false
            }
            PrefChange::DefaultQuality(quality) => {
                s.default_quality = quality;
                false
            }
            PrefChange::DefaultClipboard(on) => {
                s.default_clipboard = on;
                false
            }
            PrefChange::DefaultSound(on) => {
                s.default_sound = on;
                false
            }
            PrefChange::DefaultMicrophone(on) => {
                s.default_microphone = on;
                false
            }
            PrefChange::DefaultFullscreen(on) => {
                s.default_fullscreen = on;
                false
            }
            PrefChange::DefaultNewWindow(on) => {
                s.default_new_window = on;
                false
            }
            // Sessions take these when they start.
            PrefChange::KeyboardLayout(id) => {
                s.keyboard_layout = id;
                false
            }
            PrefChange::GrabKeyboard(on) => {
                s.grab_keyboard = on;
                false
            }
            // The open sessions take this one at once: it is judged there.
            PrefChange::HeaderPushes(on) => {
                s.header_pushes = on;
                for session in self.sessions.values() {
                    session.emit(SessionInput::SetHeaderPushes(on));
                }
                false
            }
            PrefChange::Reconnect(on) => {
                s.reconnect = on;
                false
            }
            PrefChange::GrabNotice(on) => {
                s.grab_notice = on;
                false
            }
            PrefChange::H264Warning(on) => {
                s.h264_warning = on;
                false
            }
            PrefChange::SizeNotice(on) => {
                s.size_notice = on;
                false
            }
            PrefChange::ClipboardNotice(on) => {
                s.clipboard_notice = on;
                false
            }
            PrefChange::Decoder(source) => {
                s.decoder = source;
                crate::rdp::h264::choose(source);
                false
            }
            PrefChange::CheckUpdates(on) => {
                self.set_update_checks(on, sender);
                false
            }
        };
        self.store_settings();
        if relist {
            self.rebuild_list();
        }
        if redetail {
            self.refresh_details();
        }
    }

    pub(super) fn store_settings(&mut self) {
        // The windows' sizes are saved by the windows as they close; keep
        // what is on disk rather than the sizes they opened at.
        let disk = config::load_settings();
        self.settings.window = disk.window;
        self.settings.about_height = disk.about_height;
        config::save_settings(&self.settings);
    }
}

pub(super) fn apply_color_scheme(scheme: ColorScheme) {
    adw::StyleManager::default().set_color_scheme(match scheme {
        ColorScheme::System => adw::ColorScheme::Default,
        ColorScheme::Light => adw::ColorScheme::ForceLight,
        ColorScheme::Dark => adw::ColorScheme::ForceDark,
    });
}
