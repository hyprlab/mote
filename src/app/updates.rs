//! Updates of Mote itself, from the app's side, as in Hylki: when to look,
//! the rail's indicator and the main menu's entry that say what was found,
//! the dialog they open, and the update and restart that follow. What is
//! looked at, and how an install is updated, is `crate::updates`. The macOS
//! app has the same few names in `app::macos::updates`, over Sparkle.
//!
//! Nothing opens by itself: a newer version shows as an icon above Settings
//! at the foot of the rail, and the dialog opens from there.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;
use relm4::prelude::*;

use super::{AppModel, AppMsg};
use crate::i18n::{i18n, i18n_f};
use crate::updates::{self, Found, Install, Version, flatpak};

mod dialog;

/// The first look comes a minute after the start, out of its way.
const FIRST_CHECK: Duration = Duration::from_secs(60);
/// Then once a day, for an app left open for days.
const EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// Where an update stands.
#[derive(Debug, Clone, Default, PartialEq)]
enum State {
    #[default]
    Idle,
    /// A check the user asked for is on its way.
    Checking,
    /// A newer version can be installed.
    Available(Found),
    /// It is being installed, this far (0 to 100).
    Installing(Found, u32),
    /// It is installed; a restart runs it.
    Ready(Option<Version>),
}

/// The update state the app model keeps.
#[derive(Default)]
pub(super) struct Updates {
    install: Option<Install>,
    state: State,
    monitor: Option<flatpak::Monitor>,
    cancel: Arc<AtomicBool>,
    dialog: Option<adw::AlertDialog>,
    progress: Option<gtk::ProgressBar>,
}

#[derive(Debug)]
pub(crate) enum UpdateMsg {
    /// The rail's indicator, or the main menu's entry.
    Show,
    /// Look for a newer version; `asked` when the user chose Check for
    /// Updates, which also reports finding nothing.
    Check {
        asked: bool,
    },
    Checked {
        asked: bool,
        result: Result<Option<Found>, String>,
    },
    Flatpak(flatpak::Event),
    /// The version of what the Flatpak's portal found, looked up after.
    Version(Version),
    /// Skip This Version, in the dialog: the indicator goes.
    Skip(String),
    /// Update, in the dialog.
    Install,
    /// The AppImage's download, so far.
    Progress(u32),
    Installed,
    Failed(String),
    Restart,
}

fn send(input: &relm4::Sender<AppMsg>, msg: UpdateMsg) {
    input.emit(AppMsg::Update(msg));
}

impl AppModel {
    /// Called once the window is built: start looking, if this install is
    /// one the app can look for.
    pub(super) fn start_updates(&mut self, sender: &ComponentSender<Self>) {
        self.updates.install = Install::detect();
        let Some(install) = &self.updates.install else {
            return;
        };
        updates::clear_unfinished(install);
        let first = updates::debug("FIRST")
            .and_then(|s| s.parse().ok())
            .map_or(FIRST_CHECK, Duration::from_secs);
        // The Flatpak's monitor reports by itself once the first look has
        // started it; the daily look only starts it again if Settings
        // turned the checks back on.
        let input = sender.input_sender().clone();
        glib::timeout_add_local_once(first, move || {
            send(&input, UpdateMsg::Check { asked: false });
            glib::timeout_add_local(EVERY, move || {
                send(&input, UpdateMsg::Check { asked: false });
                glib::ControlFlow::Continue
            });
        });
        self.show_update_state();
    }

    /// Bring the rail's indicator and the main menu in line with the state.
    pub(super) fn show_update_state(&self) {
        self.help_menu.show_update(self.update_menu_label());
        self.rail.show_update(self.update_indicator().as_deref());
    }

    /// The main menu's entry for updates, when this install has them.
    fn update_menu_label(&self) -> Option<String> {
        self.updates.install.as_ref()?;
        Some(match &self.updates.state {
            State::Available(_) => i18n("Update Available…"),
            State::Installing(..) => i18n("Updating…"),
            State::Ready(_) => i18n("Restart to Update…"),
            State::Idle | State::Checking => i18n("Check for Updates…"),
        })
    }

    /// The rail's indicator for where the update stands: its name, or None
    /// while there is nothing to say. Settings turns it off for news, as
    /// Skip This Version does for that version; an update the user started
    /// keeps it.
    fn update_indicator(&self) -> Option<String> {
        match &self.updates.state {
            State::Available(_) if !self.settings.check_updates => None,
            State::Available(Found {
                version: Some(v), ..
            }) if self.settings.skipped_update == v.display() => None,
            State::Available(_) => Some(i18n("Update Available")),
            State::Installing(..) => Some(i18n("Updating Mote")),
            State::Ready(_) => Some(i18n("Restart to Update")),
            State::Idle | State::Checking => None,
        }
    }

    /// The Settings switch: it stops the checks, and the portal's too.
    pub(super) fn set_update_checks(&mut self, on: bool, sender: &ComponentSender<Self>) {
        self.settings.check_updates = on;
        if on {
            send(sender.input_sender(), UpdateMsg::Check { asked: false });
        } else if matches!(self.updates.state, State::Idle | State::Checking) {
            self.updates.monitor = None;
        }
        self.show_update_state();
    }

    pub(super) fn on_update(
        &mut self,
        msg: UpdateMsg,
        sender: &ComponentSender<Self>,
        root: &adw::ApplicationWindow,
    ) {
        let Some(install) = self.updates.install.clone() else {
            return;
        };
        match msg {
            UpdateMsg::Show => {
                // The command the dialog gave has been run since.
                if install.replaced() && !matches!(self.updates.state, State::Ready(_)) {
                    self.updates.state = State::Ready(None);
                }
                match self.updates.state {
                    State::Idle => self.check_for_updates(&install, true, sender),
                    State::Checking => {}
                    _ => self.show_update_dialog(sender, root),
                }
            }
            UpdateMsg::Check { asked } => self.check_for_updates(&install, asked, sender),
            UpdateMsg::Checked { asked, result } => self.checked(asked, result, sender, root),
            UpdateMsg::Flatpak(event) => self.on_flatpak_event(event, sender, root),
            UpdateMsg::Version(version) => self.fill_in_version(version, sender, root),
            UpdateMsg::Skip(version) => {
                self.settings.skipped_update = version;
                self.store_settings();
            }
            UpdateMsg::Install => self.install_update(&install, sender, root),
            UpdateMsg::Progress(share) => {
                if let State::Installing(_, done) = &mut self.updates.state {
                    *done = share;
                }
                if let Some(bar) = &self.updates.progress {
                    bar.set_fraction(f64::from(share) / 100.0);
                }
                // Called for each hundredth: the rest stays as it is.
                return;
            }
            UpdateMsg::Installed => {
                let version = match &self.updates.state {
                    State::Installing(found, _) => found.version.clone(),
                    _ => None,
                };
                self.update_installed(version, sender, root);
            }
            UpdateMsg::Failed(e) => self.update_failed(&install, e, root),
            UpdateMsg::Restart => {
                // An open dialog keeps the window from closing.
                self.close_update_dialog();
                let toasts = self.toasts.downgrade();
                updates::restart::launch(move |result| match result {
                    Ok(()) => relm4::main_application().activate_action("quit", None),
                    Err(e) => {
                        tracing::warn!("updates: the restart helper failed: {e}");
                        if let Some(toasts) = toasts.upgrade() {
                            toasts.add_toast(adw::Toast::new(&i18n(
                                "Could not restart. Quit and open Mote again to use the new version.",
                            )));
                        }
                    }
                });
            }
        }
        self.show_update_state();
    }

    fn check_for_updates(
        &mut self,
        install: &Install,
        asked: bool,
        sender: &ComponentSender<Self>,
    ) {
        if !asked && !self.settings.check_updates {
            return;
        }
        if *install == Install::Flatpak {
            self.start_flatpak_monitor(sender);
            // The portal looks when it likes, every 30 minutes, so Check
            // for Updates looks at the repository itself.
            if !asked {
                return;
            }
        }
        if install.replaced() {
            self.updates.state = State::Ready(None);
            return;
        }
        if !matches!(self.updates.state, State::Idle | State::Available(_)) {
            return;
        }
        if asked {
            self.updates.state = State::Checking;
        }
        let (install, input) = (install.clone(), sender.input_sender().clone());
        std::thread::spawn(move || {
            let result = updates::check(&install);
            send(&input, UpdateMsg::Checked { asked, result });
        });
    }

    fn checked(
        &mut self,
        asked: bool,
        result: Result<Option<Found>, String>,
        sender: &ComponentSender<Self>,
        root: &adw::ApplicationWindow,
    ) {
        if self.updates.state == State::Checking {
            self.updates.state = State::Idle;
        }
        match result {
            Ok(Some(found)) => {
                // A check that ends after an update has started, or after
                // the portal's own, says nothing new.
                if matches!(self.updates.state, State::Idle | State::Available(_)) {
                    let version = found.version.as_ref().map(Version::display);
                    tracing::info!(
                        "updates: {} is available",
                        version.as_deref().unwrap_or("a newer version")
                    );
                    self.updates.state = State::Available(found);
                }
                if asked {
                    self.show_update_dialog(sender, root);
                }
            }
            Ok(None) if asked => self.say(
                &i18n("Mote Is Up to Date"),
                &i18n_f(
                    "Version {version} is the newest.",
                    &[("version", &updates::running().display())],
                ),
                root,
            ),
            Ok(None) => {}
            Err(e) => {
                tracing::warn!("updates: the check failed: {e}");
                if asked {
                    self.say(&i18n("Could Not Check for Updates"), &e, root);
                }
            }
        }
    }

    /// The portal's monitor, which reports by itself from then on and is
    /// what installs the update.
    fn start_flatpak_monitor(&mut self, sender: &ComponentSender<Self>) {
        if self.updates.monitor.is_some() {
            return;
        }
        let input = sender.input_sender().clone();
        match flatpak::Monitor::start(move |event| send(&input, UpdateMsg::Flatpak(event))) {
            Ok(monitor) => self.updates.monitor = Some(monitor),
            Err(e) => tracing::warn!("updates: no Flatpak update monitor: {e}"),
        }
    }

    fn on_flatpak_event(
        &mut self,
        event: flatpak::Event,
        sender: &ComponentSender<Self>,
        root: &adw::ApplicationWindow,
    ) {
        match event {
            flatpak::Event::Available => {
                if matches!(self.updates.state, State::Idle | State::Checking) {
                    self.updates.state = State::Available(Found {
                        version: None,
                        bundle: None,
                    });
                    look_up_version(sender);
                }
            }
            flatpak::Event::Installed { newest } => {
                if matches!(self.updates.state, State::Ready(_)) {
                    return;
                }
                let version = match &self.updates.state {
                    State::Available(found) | State::Installing(found, _) if newest => {
                        found.version.clone()
                    }
                    _ => None,
                };
                // An older build than the remote's has a version the
                // channel no longer says.
                if version.is_none() && newest {
                    look_up_version(sender);
                }
                // After Update, the restart is the next step; after
                // Software updated it in the background, only news.
                if matches!(self.updates.state, State::Installing(..)) {
                    self.update_installed(version, sender, root);
                } else {
                    self.updates.state = State::Ready(version);
                }
            }
            flatpak::Event::Progress(share) => {
                self.on_update(UpdateMsg::Progress(share), sender, root);
            }
            flatpak::Event::Failed(e) => {
                if matches!(self.updates.state, State::Installing(..)) {
                    self.update_failed(&Install::Flatpak, e, root);
                }
            }
        }
    }

    /// The looked-up version, where the update has none yet; an open dialog
    /// is shown again to say it.
    fn fill_in_version(
        &mut self,
        version: Version,
        sender: &ComponentSender<Self>,
        root: &adw::ApplicationWindow,
    ) {
        let slot = match &mut self.updates.state {
            State::Available(found) => &mut found.version,
            State::Ready(version) => version,
            _ => return,
        };
        if slot.is_none() {
            *slot = Some(version);
            if self.watching(root) {
                self.show_update_dialog(sender, root);
            }
        }
    }

    /// Update, in the dialog: the AppImage downloads its successor, the
    /// Flatpak asks the portal.
    fn install_update(
        &mut self,
        install: &Install,
        sender: &ComponentSender<Self>,
        root: &adw::ApplicationWindow,
    ) {
        let State::Available(found) = self.updates.state.clone() else {
            return;
        };
        let input = sender.input_sender().clone();
        match install {
            Install::Flatpak => {
                let Some(monitor) = &self.updates.monitor else {
                    return;
                };
                monitor.update(move |e| send(&input, UpdateMsg::Failed(e)));
            }
            Install::AppImage(path) => {
                let Some(bundle) = found.bundle.clone() else {
                    return;
                };
                // Its own flag, so that one cancelled earlier stays so.
                self.updates.cancel = Arc::default();
                let (cancel, path) = (self.updates.cancel.clone(), path.clone());
                std::thread::spawn(move || {
                    let result = updates::install_appimage(&path, &bundle, &cancel, |share| {
                        send(&input, UpdateMsg::Progress(share));
                    });
                    let done = match result {
                        Ok(()) => UpdateMsg::Installed,
                        Err(e) => UpdateMsg::Failed(e),
                    };
                    send(&input, done);
                });
            }
            Install::Rpm | Install::Deb => return,
        }
        self.updates.state = State::Installing(found, 0);
        self.show_update_dialog(sender, root);
    }

    /// The new build is in place. Whoever watches it being installed waits
    /// for the restart; whoever hid that may be in a session by now, and is
    /// only told.
    fn update_installed(
        &mut self,
        version: Option<Version>,
        sender: &ComponentSender<Self>,
        root: &adw::ApplicationWindow,
    ) {
        let text = match &version {
            Some(v) => i18n_f("Updated to {version}", &[("version", &v.display())]),
            None => i18n("Mote is updated"),
        };
        self.updates.state = State::Ready(version);
        if self.watching(root) {
            self.show_update_dialog(sender, root);
        } else {
            let toast = adw::Toast::new(&text);
            toast.set_button_label(Some(&i18n("Restart…")));
            toast.set_action_name(Some("win.updates"));
            self.toasts.add_toast(toast);
        }
    }

    fn update_failed(&mut self, install: &Install, e: String, root: &adw::ApplicationWindow) {
        let cancelled = self.updates.cancel.load(Ordering::Relaxed);
        self.close_update_dialog();
        // The update is still there to install.
        if let State::Installing(found, _) = &self.updates.state {
            self.updates.state = State::Available(found.clone());
        }
        if cancelled {
            return;
        }
        tracing::warn!("updates: the update failed: {e}");
        let mut text = e;
        if *install == Install::Flatpak {
            text.push_str("\n\n");
            text.push_str(&i18n(
                "Software, or flatpak update in a terminal, can install it instead.",
            ));
        }
        self.say(&i18n("Could Not Update"), &text, root);
    }
}

/// The portal knows commits, not versions: the channel says which version it
/// found.
fn look_up_version(sender: &ComponentSender<AppModel>) {
    let input = sender.input_sender().clone();
    std::thread::spawn(move || {
        if let Some(version) = updates::newer_on_channel() {
            send(&input, UpdateMsg::Version(version));
        }
    });
}
