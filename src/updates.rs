//! Looking for a newer Mote, and installing it where the app can, as in
//! Hylki. How depends on how it was installed: the Flatpak asks the Flatpak
//! portal and, when asked to check now, its repository's summary
//! (`flatpak`), the AppImage replaces itself (`appimage`), and the RPM and
//! DEB read the repositories dnf and apt update them from (`packages`),
//! leaving the install to those. A build from source, or a distribution's
//! own package, has none of these, and the app never looks. The macOS app
//! has Sparkle instead (`macos::updates`).
//!
//! When to look and what is shown for it is `app::updates`.

mod appimage;
pub(crate) mod flatpak;
mod packages;
pub(crate) mod restart;
mod version;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

pub(crate) use appimage::Bundle;
pub(crate) use version::Version;

/// Where every format comes from.
const SITE: &str = "https://mote.hyprlab.co";

/// Where the packages put the app.
const PACKAGED: &str = "/usr/bin/mote";

/// A larger answer than this is not one of the site's indexes.
const INDEX_LIMIT: u64 = 32 << 20;

/// How this copy of Mote was installed, as far as updating it goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Install {
    Flatpak,
    AppImage(PathBuf),
    Rpm,
    Deb,
}

impl Install {
    /// This copy's install, or None when it updates some other way.
    pub(crate) fn detect() -> Option<Self> {
        static DETECTED: OnceLock<Option<Install>> = OnceLock::new();
        DETECTED.get_or_init(Self::read).clone()
    }

    fn read() -> Option<Self> {
        if let Some(kind) = debug("AS") {
            return match kind.as_str() {
                "flatpak" => Some(Self::Flatpak),
                "rpm" => Some(Self::Rpm),
                "deb" => Some(Self::Deb),
                "appimage" => debug("BUNDLE").map(|p| Self::AppImage(p.into())),
                _ => None,
            };
        }
        if in_flatpak() {
            return Some(Self::Flatpak);
        }
        if let Some(bundle) = own_bundle() {
            return Some(Self::AppImage(bundle));
        }
        // The packages put the binary here and their repository beside it; a
        // distribution's package or a build from source does not do both.
        let packaged = std::env::current_exe().is_ok_and(|exe| exe == Path::new(PACKAGED));
        if packaged && packages::is_rpm() {
            Some(Self::Rpm)
        } else if packaged && packages::is_deb() {
            Some(Self::Deb)
        } else {
            None
        }
    }

    /// The command that installs the update, for the packages.
    pub(crate) fn command(&self) -> Option<&'static str> {
        match self {
            Self::Rpm => Some("sudo dnf upgrade --refresh mote"),
            Self::Deb => Some("sudo apt update && sudo apt install --only-upgrade mote"),
            Self::Flatpak | Self::AppImage(_) => None,
        }
    }

    /// Whether dnf or apt has put a newer build in place of the one
    /// running, which a restart then runs.
    pub(crate) fn replaced(&self) -> bool {
        matches!(self, Self::Rpm | Self::Deb)
            && std::env::current_exe()
                .is_ok_and(|exe| exe.as_os_str() == format!("{PACKAGED} (deleted)").as_str())
            && Path::new(PACKAGED).is_file()
    }
}

/// `MOTE_UPDATES_<name>` in a debug build, which can stand in for any
/// install and any version, to try each by hand.
pub(crate) fn debug(name: &str) -> Option<String> {
    cfg!(debug_assertions)
        .then(|| std::env::var(format!("MOTE_UPDATES_{name}")).ok())
        .flatten()
}

fn in_flatpak() -> bool {
    Path::new("/.flatpak-info").exists()
}

/// The AppImage this runs from. The runtime names the bundle and its mount,
/// and a program started from an AppImage inherits both names, so the
/// binary also has to be inside that mount.
fn own_bundle() -> Option<PathBuf> {
    let bundle = PathBuf::from(std::env::var_os("APPIMAGE")?);
    let mount = PathBuf::from(std::env::var_os("APPDIR")?);
    let exe = std::env::current_exe().ok()?;
    (bundle.is_file() && exe.starts_with(&mount)).then_some(bundle)
}

/// A newer Mote that a check found (the Flatpak's portal reports its own as
/// `flatpak::Event`s).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    /// Its version, where the source says.
    pub(crate) version: Option<Version>,
    /// For an AppImage, the bundle to download.
    pub(crate) bundle: Option<Bundle>,
}

/// The version running now.
pub(crate) fn running() -> Version {
    debug("RUNNING")
        .and_then(|v| Version::parse(&v))
        .unwrap_or_else(|| Version::parse(crate::VERSION).expect("the crate version is SemVer"))
}

/// Look for a newer Mote than this one. Blocks on the network: run it off
/// the main thread. Ok(None) when this is the newest.
pub(crate) fn check(install: &Install) -> Result<Option<Found>, String> {
    let bundle = match install {
        Install::Rpm | Install::Deb => {
            let newest = match install {
                Install::Rpm => packages::newest_rpm()?,
                _ => packages::newest_deb()?,
            };
            return Ok(newest.filter(|v| *v > running()).map(|v| Found {
                version: Some(v),
                bundle: None,
            }));
        }
        Install::Flatpak if !flatpak::remote_differs()? => return Ok(None),
        Install::Flatpak => None,
        Install::AppImage(path) => match appimage::newer_bundle(path)? {
            Some(bundle) => Some(bundle),
            None => return Ok(None),
        },
    };
    // A commit or a checksum says there is another build, and the apt suites
    // of the same channel, published with it, what version it is. That is
    // for the dialog's text: another build is the update either way, unless
    // they say this version is the newest already.
    let version = channel_version();
    if version.as_ref().is_some_and(|v| *v <= running()) {
        return Ok(None);
    }
    Ok(Some(Found { version, bundle }))
}

/// The channel's newest version when it is newer than this one: the version
/// of what the Flatpak's portal found, which it only knows by commit. Blocks
/// on the network: run it off the main thread.
pub(crate) fn newer_on_channel() -> Option<Version> {
    channel_version().filter(|v| *v > running())
}

/// The newest version on this build's channel, from its apt suite, which
/// every release is published to with the AppImage and the Flatpak. The
/// beta's app is an app of its own, so a stable version is no update to it.
fn channel_version() -> Option<Version> {
    let suite = if cfg!(feature = "beta") {
        "beta"
    } else {
        "stable"
    };
    packages::deb_versions(&format!("{SITE}/deb"), suite, packages::deb_arch())
        .ok()?
        .into_iter()
        .max()
}

/// Remove what an unfinished update left. Once, as the app starts.
pub(crate) fn clear_unfinished(install: &Install) {
    if let Install::AppImage(bundle) = install {
        appimage::clear_unfinished(bundle);
    }
}

/// Download `bundle` and put it in place of the running AppImage. Blocks:
/// run it off the main thread.
pub(crate) fn install_appimage(
    running: &Path,
    bundle: &Bundle,
    cancel: &AtomicBool,
    progress: impl FnMut(u32),
) -> Result<(), String> {
    appimage::install(running, bundle, cancel, progress)
}

/// Up to `limit` bytes of what is at `url`. Short timeouts, for a slow
/// server must not keep a check alive.
fn fetch(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    use std::io::Read as _;
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    let agent = AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_global(Some(Duration::from_secs(60)))
            .user_agent("Mote")
            .build()
            .into()
    });
    let mut response = agent.get(url).call().map_err(|e| format!("{url}: {e}"))?;
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(limit)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{url}: {e}"))?;
    Ok(bytes)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
