//! Restarting into an update: a helper process waits for the running
//! instance to let go of its D-Bus name, then becomes the new one. Inside
//! Flatpak it cannot simply be spawned, since the sandbox goes with the
//! process that started it: the bus starts it instead, from the service
//! file the manifest installs (data/co.hyprlab.Mote.Restart.service), in a
//! sandbox of the newest build.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gtk::gio;
use gtk::glib;
use gtk::glib::prelude::ToVariant;

/// The helper's command-line flag.
pub(crate) const FLAG: &str = "--restart-helper";

/// How long the helper waits for the app to quit.
const PATIENCE: Duration = Duration::from_secs(20);

/// The helper's D-Bus name inside Flatpak, under the app ID as Flatpak
/// requires of an exported service.
fn service_name() -> String {
    format!("{}.Restart", crate::APP_ID)
}

/// Call the session bus itself.
fn call_bus(
    conn: &gio::DBusConnection,
    method: &str,
    arguments: &glib::Variant,
) -> Result<glib::Variant, glib::Error> {
    conn.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        method,
        Some(arguments),
        None,
        gio::DBusCallFlags::NONE,
        3000,
        gio::Cancellable::NONE,
    )
}

/// Start the helper that brings the app back, then call `done` with whether
/// it is in place. The caller quits only on `Ok`, so a failed attempt
/// leaves the app running rather than gone.
pub(crate) fn launch(done: impl FnOnce(Result<(), String>) + 'static) {
    if !super::in_flatpak() {
        done(spawn_helper());
        return;
    }
    let conn = match gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) {
        Ok(conn) => conn,
        Err(e) => return done(Err(e.to_string())),
    };
    conn.call(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "StartServiceByName",
        Some(&(service_name(), 0_u32).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        15_000,
        gio::Cancellable::NONE,
        move |reply| {
            done(match reply.map(|r| r.get::<(u32,)>()) {
                // 1: started, 2: running already. Either way a helper is up.
                Ok(Some((1 | 2,))) => Ok(()),
                Ok(other) => Err(format!("unexpected StartServiceByName reply {other:?}")),
                Err(e) => Err(e.to_string()),
            });
        },
    );
}

/// What running Mote again means for this install. From an AppImage it is
/// the bundle, never `current_exe()`: that path is inside the runtime's
/// temporary mount, which goes as this process exits. A package's binary is
/// where the new package put it, when the one running is deleted.
fn relaunch_path() -> Result<PathBuf, String> {
    if let Some(bundle) = super::own_bundle() {
        return Ok(bundle);
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(if exe.exists() {
        exe
    } else {
        super::PACKAGED.into()
    })
}

/// Outside Flatpak: run this binary again as a detached helper.
fn spawn_helper() -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    Command::new(relaunch_path()?)
        .arg(FLAG)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// The helper's whole life: own the service name (so that starting it over
/// the bus completes), wait for the app to release its own name, then
/// become a new instance in this process. Inside Flatpak that keeps the
/// helper's sandbox alive as the app's.
pub(crate) fn run_helper() -> ! {
    use std::os::unix::process::CommandExt;
    let conn = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok();
    if let Some(conn) = &conn {
        // 4: don't queue for it.
        let _ = call_bus(conn, "RequestName", &(service_name(), 4_u32).to_variant());
    }
    let deadline = Instant::now() + PATIENCE;
    // A moment for the app to start quitting before the first look.
    std::thread::sleep(Duration::from_millis(300));
    while conn.as_ref().is_some_and(app_running) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    drop(conn);
    let exe = relaunch_path().unwrap_or_else(|_| super::PACKAGED.into());
    // A capture's switches must not carry over into the instance that
    // comes back.
    let mut command = std::process::Command::new(exe);
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("MOTE_SHOWCASE") {
            command.env_remove(key);
        }
    }
    let error = command.exec();
    eprintln!("mote: restart failed: {error}");
    std::process::exit(1);
}

/// Whether the running instance still holds the app's name on the bus.
fn app_running(conn: &gio::DBusConnection) -> bool {
    call_bus(conn, "NameHasOwner", &(crate::APP_ID,).to_variant())
        .ok()
        .and_then(|reply| reply.get::<(bool,)>())
        .is_some_and(|(owned,)| owned)
}
