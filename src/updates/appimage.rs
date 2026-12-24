//! AppImage: the bundle replaces itself. Beside its channel's newest bundle
//! the site serves that bundle's zsync file, whose header names the bundle,
//! its length and its SHA-1, so a bundle whose own SHA-1 differs is out of
//! date. The new one is downloaded beside the old, checked against the
//! header and renamed over it, and the restart helper starts whatever is at
//! the bundle's path.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::time::{Duration, Instant};

use sha1::{Digest as _, Sha1};

/// A download that brings nothing for this long has stalled.
const STALLED: Duration = Duration::from_secs(60);
/// However slow, no download takes longer than this.
const LONGEST: Duration = Duration::from_secs(2 * 60 * 60);

/// What a zsync header says about the newest bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Bundle {
    url: String,
    sha1: String,
    length: u64,
}

/// The channel's zsync file, named as tools/build-appimage.sh names it.
fn zsync_url() -> String {
    let arch = std::env::consts::ARCH;
    let name = if cfg!(feature = "beta") {
        "beta/Mote-Beta"
    } else {
        "Mote"
    };
    format!("{}/download/{name}-{arch}.AppImage.zsync", super::SITE)
}

/// The newest bundle on the channel, when it is not the one running.
pub(super) fn newer_bundle(running: &Path) -> Result<Option<Bundle>, String> {
    let url = zsync_url();
    // The header is a few hundred bytes; the block checksums after it are
    // not needed for a whole download.
    let head = super::fetch(&url, 8192)?;
    let bundle = parse_header(&String::from_utf8_lossy(&head))
        .ok_or_else(|| format!("{url}: not a zsync file"))?;
    Ok((file_sha1(running)? != bundle.sha1).then_some(bundle))
}

/// The fields of a zsync header that a whole download needs. The header
/// ends at the first empty line.
fn parse_header(text: &str) -> Option<Bundle> {
    let (mut url, mut sha1, mut length) = (None, None, None);
    for line in text.lines().take_while(|line| !line.is_empty()) {
        match line.split_once(": ") {
            Some(("URL", value)) => url = Some(value.trim().to_owned()),
            Some(("SHA-1", value)) => sha1 = Some(value.trim().to_ascii_lowercase()),
            Some(("Length", value)) => length = value.trim().parse().ok(),
            _ => {}
        }
    }
    Some(Bundle {
        url: url.filter(|u| u.starts_with("https://"))?,
        sha1: sha1?,
        length: length?,
    })
}

/// The bundle's SHA-1. 40 MB, once a day.
fn file_sha1(path: &Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha1::new();
    std::io::copy(&mut file, &mut hasher).map_err(|e| e.to_string())?;
    Ok(super::hex(&hasher.finalize()))
}

/// The new bundle's temporary name: beside the old one, so the rename over
/// it stays on one file system, and hidden from a file manager.
fn part_path(bundle: &Path) -> Option<PathBuf> {
    let name = bundle.file_name()?.to_string_lossy();
    Some(bundle.with_file_name(format!(".{name}.update")))
}

/// Remove what a download left that Mote was quit in the middle of.
pub(super) fn clear_unfinished(running: &Path) {
    if let Some(part) = part_path(running) {
        let _ = std::fs::remove_file(part);
    }
}

/// Download `new` and put it in place of `running`. `progress` gets the
/// share done, 0 to 100, each time it moves; `cancel` stops the download
/// and leaves the old bundle as it was.
pub(super) fn install(
    running: &Path,
    new: &Bundle,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u32),
) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let part = part_path(running).ok_or("The AppImage has no file name.")?;
    let result = download(&part, new, cancel, &mut progress).and_then(|()| {
        // The old bundle's mode, so an AppImage someone made executable for
        // their user alone stays that way.
        let mode = std::fs::metadata(running).map_or(0o755, |m| m.permissions().mode() | 0o100);
        std::fs::set_permissions(&part, std::fs::Permissions::from_mode(mode))
            .and_then(|()| std::fs::rename(&part, running))
            .map_err(|e| e.to_string())
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

fn download(
    part: &Path,
    new: &Bundle,
    cancel: &AtomicBool,
    progress: &mut impl FnMut(u32),
) -> Result<(), String> {
    let mut out = std::fs::File::create(part).map_err(|e| {
        let dir = part.parent().unwrap_or(Path::new("/"));
        format!("{}: {e}", dir.display())
    })?;
    let chunks = read_apart(new.url.clone());
    let mut hasher = Sha1::new();
    let (mut done, mut shown) = (0_u64, None);
    let mut last = Instant::now();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        let chunk = match chunks.recv_timeout(Duration::from_millis(200)) {
            Ok(chunk) => chunk?,
            Err(RecvTimeoutError::Timeout) if last.elapsed() < STALLED => continue,
            Err(RecvTimeoutError::Timeout) => return Err("The download stalled.".into()),
            Err(RecvTimeoutError::Disconnected) => break,
        };
        last = Instant::now();
        done += chunk.len() as u64;
        if done > new.length {
            break;
        }
        hasher.update(&chunk);
        out.write_all(&chunk).map_err(|e| e.to_string())?;
        let share = (done * 100 / new.length.max(1)) as u32;
        if shown.replace(share) != Some(share) {
            progress(share);
        }
    }
    out.sync_all().map_err(|e| e.to_string())?;
    if done != new.length || super::hex(&hasher.finalize()) != new.sha1 {
        return Err("The download does not match the published AppImage.".into());
    }
    Ok(())
}

/// Read `url` on a thread of its own, a chunk at a time, so that a server
/// that stops answering keeps neither Cancel nor the stall from being
/// noticed. The thread ends with the download, or once nobody listens.
fn read_apart(url: String) -> Receiver<Result<Vec<u8>, String>> {
    let (send, receive) = sync_channel(4);
    std::thread::spawn(move || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .timeout_global(Some(LONGEST))
            .user_agent("Mote")
            .build()
            .into();
        let mut response = match agent.get(&url).call() {
            Ok(response) => response,
            Err(e) => {
                let _ = send.send(Err(format!("{url}: {e}")));
                return;
            }
        };
        let mut body = response.body_mut().as_reader();
        loop {
            let mut chunk = vec![0; 256 * 1024];
            let read = body.read(&mut chunk).map_err(|e| e.to_string());
            let ended = !matches!(read, Ok(n) if n > 0);
            if read != Ok(0)
                && send
                    .send(read.map(|n| {
                        chunk.truncate(n);
                        chunk
                    }))
                    .is_err()
            {
                return;
            }
            if ended {
                return;
            }
        }
    });
    receive
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_gives_the_bundle_and_stops_at_the_blank_line() {
        let header = "zsync: 0.6.2\nFilename: Mote-x86_64.AppImage\n\
                      MTime: Thu, 24 Dec 2026 19:03:21 +0000\nBlocksize: 2048\n\
                      Length: 39364993\nHash-Lengths: 2,2,5\n\
                      URL: https://mote.hyprlab.co/appimage/144/Mote-x86_64.AppImage\n\
                      SHA-1: 675594C4CE2D0F2AC77452C4D4D07464E91990E9\n\nURL: https://elsewhere\n";
        assert_eq!(
            parse_header(header),
            Some(Bundle {
                url: "https://mote.hyprlab.co/appimage/144/Mote-x86_64.AppImage".into(),
                sha1: "675594c4ce2d0f2ac77452c4d4d07464e91990e9".into(),
                length: 39_364_993,
            })
        );
        assert_eq!(parse_header("zsync: 0.6.2\nURL: http://plain\n"), None);
    }

    /// Answers one request with `body`, and says where.
    fn serve(body: &'static [u8]) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0; 4096]);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body);
        });
        format!("http://{address}/")
    }

    #[test]
    fn only_a_download_that_matches_replaces_the_bundle() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("mote-appimage-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bundle = dir.join("Mote-x86_64.AppImage");
        std::fs::write(&bundle, b"old").unwrap();
        std::fs::set_permissions(&bundle, std::fs::Permissions::from_mode(0o700)).unwrap();
        let part = part_path(&bundle).unwrap();
        assert_eq!(part.file_name().unwrap(), ".Mote-x86_64.AppImage.update");
        let new = |url: String, length| Bundle {
            url,
            sha1: super::super::hex(&Sha1::digest(b"newer")),
            length,
        };
        let go = AtomicBool::new(false);
        // Nobody there, another file, and one longer than it says.
        for wrong in [
            new("http://127.0.0.1:9/none".into(), 5),
            new(serve(b"other"), 5),
            new(serve(b"newer and more"), 5),
        ] {
            assert!(install(&bundle, &wrong, &go, |_| {}).is_err());
            assert_eq!(std::fs::read(&bundle).unwrap(), b"old");
            assert!(!part.exists());
        }
        let stop = AtomicBool::new(true);
        assert!(install(&bundle, &new(serve(b"newer"), 5), &stop, |_| {}).is_err());
        assert!(!part.exists());

        let mut shares = Vec::new();
        install(&bundle, &new(serve(b"newer"), 5), &go, |s| shares.push(s)).unwrap();
        assert_eq!(std::fs::read(&bundle).unwrap(), b"newer");
        assert_eq!(shares.last(), Some(&100));
        assert_eq!(
            std::fs::metadata(&bundle).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert!(!part.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
