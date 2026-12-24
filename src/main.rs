//! Mote: a GNOME-native remote desktop client for Linux machines running RDP.

// A binary crate exports nothing, so a bare `pub` only hides how far an item
// really reaches; `pub(crate)` or narrower says it.
#![warn(unreachable_pub)]

mod app;
mod config;
mod connection;
mod groups;
mod i18n;
mod import;
#[cfg(target_os = "macos")]
mod macos;
mod paths;
mod platform;
mod rdp;
mod remote;
mod resolution;
mod scan;
mod secrets;
mod stats;
mod ui;
#[cfg(not(target_os = "macos"))]
mod updates;
mod vnc;

use tracing_subscriber::EnvFilter;

const APP_ID: &str = if cfg!(feature = "beta") {
    "co.hyprlab.Mote.Beta"
} else {
    "co.hyprlab.Mote"
};

/// The user-visible application name. A name, so never translated.
const APP_NAME: &str = if cfg!(feature = "beta") {
    "Mote (beta)"
} else {
    "Mote"
};

/// The user-visible version: the crate version verbatim.
const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() {
    // Started only to bring Mote back once this version has quit.
    #[cfg(not(target_os = "macos"))]
    if std::env::args().nth(1).as_deref() == Some(updates::restart::FLAG) {
        updates::restart::run_helper();
    }
    // SAFETY: nothing else runs yet.
    #[cfg(target_os = "macos")]
    unsafe {
        macos::prepare();
    }
    i18n::init();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_env("MOTE_LOG").unwrap_or_else(|_| EnvFilter::new("mote=info")),
        )
        .init();
    tracing::info!("{APP_NAME} {VERSION}");
    // The wire log holds every byte after TLS, the password among them; it
    // never runs without saying so.
    if tracing::enabled!(target: "mote::wire", tracing::Level::TRACE) {
        tracing::warn!(target: "mote::wire", "MOTE_LOG logs the session's bytes, passwords included");
    }
    register_resources();
    paths::move_from_sandbox();
    // GTK's macOS app menu says "About", "Hide" and "Quit" followed by this,
    // which is otherwise the program's file name.
    #[cfg(target_os = "macos")]
    gtk::glib::set_application_name(APP_NAME);

    let app = relm4::RelmApp::new(APP_ID);
    // relm4 sets the ID on an application it has already built, too late
    // for GLib to derive the resource base path GTK finds the icon under.
    {
        use gtk::gio::prelude::ApplicationExt;
        relm4::main_adw_application().set_resource_base_path(Some("/co/hyprlab/Mote"));
    }
    app.run::<app::AppModel>(());
}

/// Register the app icon built into the binary. GTK looks under the
/// application's resource base path, in its `icons` directory, as part of
/// hicolor: About and the window find the icon even
/// when Mote runs from `target/` and nothing is installed.
fn register_resources() {
    use gtk::{gio, glib};
    let bytes =
        glib::Bytes::from_static(include_bytes!(concat!(env!("OUT_DIR"), "/mote.gresource")));
    match gio::Resource::from_data(&bytes) {
        Ok(resource) => gio::resources_register(&resource),
        Err(e) => tracing::error!("failed to register the app icon: {e}"),
    }
}
