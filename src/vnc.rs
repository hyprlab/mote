//! The VNC engine: RFB 3.3 to 3.8 (RFC 6143) and the community extensions
//! Linux servers use, run like the RDP engine on a thread of its own and
//! spoken to through [`crate::remote`]. The handshake runs over a stream
//! the engine holds, so it decides when, if ever, the stream becomes TLS.

mod apple;
mod clipboard;
mod decode;
mod dh;
mod group;
mod h264;
mod handshake;
mod input;
mod openssl;
mod ra2;
mod reader;
mod security;
mod session;

use tokio::sync::mpsc;

use crate::connection::address_text;
use crate::remote::route::{self, Waking};
use crate::remote::{Command, Ending, Event, Failure, Handle, Target};

/// How long a dropped session keeps trying to come back.
const RECONNECT_FOR: std::time::Duration = std::time::Duration::from_secs(120);

/// Connect to `target`, and keep the session going until it ends.
pub(crate) fn start(target: Target) -> (Handle, mpsc::Receiver<Event>) {
    // VeNCrypt's certificates go through rustls, as RDP's do.
    crate::remote::use_ring();
    let (commands, command_rx) = mpsc::unbounded_channel();
    let (event_tx, events) = mpsc::channel(8);
    // A thread and a runtime per session, as for RDP: one busy session
    // can't slow another.
    let spawned = std::thread::Builder::new()
        .name("vnc-session".into())
        .spawn(move || {
            match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime.block_on(run(target, event_tx, command_rx)),
                Err(e) => {
                    let failure = Failure::Protocol(e.to_string());
                    let _ = event_tx.blocking_send(Event::Ended(Ending::Failed(failure)));
                }
            }
        });
    if let Err(e) = spawned {
        tracing::error!("starting a session thread: {e}");
    }
    (Handle::new(commands), events)
}

/// Fill `bytes` from the system's source of random numbers. There is no
/// going on without one: every key here starts from it.
fn random(bytes: &mut [u8]) {
    getrandom::fill(bytes).expect("the system has random numbers");
}

async fn run(
    mut target: Target,
    events: mpsc::Sender<Event>,
    mut commands: mpsc::UnboundedReceiver<Command>,
) {
    let ending = match drive(&mut target, &events, &mut commands).await {
        Ok(ending) => ending,
        Err(failure) => Ending::Failed(failure),
    };
    let _ = events.send(Event::Ended(ending)).await;
}

async fn drive(
    target: &mut Target,
    events: &mpsc::Sender<Event>,
    commands: &mut mpsc::UnboundedReceiver<Command>,
) -> Result<Ending, Failure> {
    // Since when the session has been trying to come back, and how long it
    // waits before the next try.
    let mut lost: Option<(std::time::Instant, std::time::Duration)> = None;
    let mut keys = input::Keys::default();
    let mut ways = apple::Ways::default();
    // The last copy here while no session was up, for the next to hear.
    let mut early = None;
    loop {
        let opened = tokio::select! {
            opened = open(target, events, &mut ways) => opened,
            () = closed(commands, &mut early) => return Ok(Ending::Closed),
        };
        let opened = match opened {
            Ok(opened) => opened,
            Err(failure) => match &mut lost {
                Some((since, wait)) if failure.passing() && since.elapsed() < RECONNECT_FOR => {
                    tracing::info!("reconnecting failed; trying again in {wait:?}");
                    tokio::select! {
                        () = tokio::time::sleep(*wait) => {}
                        () = closed(commands, &mut early) => return Ok(Ending::Closed),
                    }
                    *wait = (*wait * 2).min(std::time::Duration::from_secs(10));
                    continue;
                }
                _ => return Err(failure),
            },
        };
        let details = Event::Details {
            security: opened.security.clone(),
            desktop: Some(opened.desktop.clone()).filter(|name| !name.trim().is_empty()),
        };
        if events
            .send(Event::Protection(opened.protection))
            .await
            .is_err()
            || events.send(details).await.is_err()
        {
            return Ok(Ending::Closed);
        }
        match session::run(opened, target, events, commands, &mut keys, early.take()).await {
            Err(Failure::Lost(why)) if target.reconnect => {
                tracing::info!("the connection dropped ({why}); reconnecting");
                lost = Some((std::time::Instant::now(), std::time::Duration::from_secs(1)));
                if events.send(Event::Reconnecting).await.is_err() {
                    return Ok(Ending::Closed);
                }
            }
            outcome => return outcome,
        }
    }
}

/// Go through the computer's addresses until one answers as a VNC server
/// and lets this computer in. A computer being woken gets more rounds of
/// them, until it wakes or its time is up.
async fn open(
    target: &mut Target,
    events: &mpsc::Sender<Event>,
    ways: &mut apple::Ways,
) -> Result<handshake::Opened, Failure> {
    let addresses = target.addresses.clone();
    let mut waking = target.wake.map(Waking::new);
    loop {
        if let Some(waking) = &mut waking {
            waking.send().await;
        }
        let mut missed = Vec::new();
        for (at, (host, port)) in addresses.iter().enumerate() {
            (target.host, target.port) = (host.clone(), *port);
            let address = address_text(host, *port);
            if addresses.len() > 1 {
                tracing::info!("trying {address}");
                let _ = events.send(Event::Trying(address.clone())).await;
            }
            let patience = route::patience(waking.is_some(), at + 1 == addresses.len());
            let mut asked = false;
            let mut result = attempt(target, events, patience, &mut asked, ways).await;
            // A server can give up on a connection while its certificate
            // or key waits on the user; once trusted, a second try goes
            // straight through.
            let dropped = matches!(
                result,
                Err(Failure::Rejected | Failure::Lost(_) | Failure::Unreachable(_))
            );
            if asked && dropped {
                tracing::info!("retrying after the question of trust");
                result = attempt(target, events, patience, &mut false, ways).await;
            }
            match result {
                Ok(opened) => return Ok(opened),
                Err(failure) if failure.not_there() => missed.push((address, failure)),
                Err(failure) => return Err(failure),
            }
        }
        let failure = Failure::from_missed(missed);
        let again = match &mut waking {
            Some(waking) if failure.asleep() => waking.wait(&target.host, events).await,
            _ => false,
        };
        if !again {
            return Err(failure);
        }
    }
}

/// One connection, or, to a Mac, as many as it takes to find a way in that
/// its macOS takes.
async fn attempt(
    target: &Target,
    events: &mpsc::Sender<Event>,
    patience: std::time::Duration,
    asked: &mut bool,
    ways: &mut apple::Ways,
) -> Result<handshake::Opened, Failure> {
    loop {
        let (stream, _) = route::open(target, events, patience).await?;
        match handshake::run(stream, target, events, asked, ways).await {
            // A Mac turns away a connection that comes at once after the
            // last.
            Err(failure) if !*asked && ways.failed(&failure) => {
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            }
            result => return result,
        }
    }
}

/// Resolves when the interface closes the session. What was copied here
/// meanwhile is kept for the session; a paste can't be answered without
/// one, and the rest is of no use to it.
async fn closed(
    commands: &mut mpsc::UnboundedReceiver<Command>,
    early: &mut Option<crate::remote::ClipboardCommand>,
) {
    while let Some(command) = commands.recv().await {
        match command {
            Command::Close => return,
            Command::Clipboard(copied @ crate::remote::ClipboardCommand::Copied { .. }) => {
                *early = Some(copied);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::clipboard::{Content, Kind};
    use crate::remote::input::{Input, Key};
    use crate::remote::{ClipboardCommand, ClipboardEvent, Frame, Via};

    /// The frame as a PPM picture.
    fn save_ppm(path: &str, frame: &Frame) {
        let mut out = format!("P6\n{} {}\n255\n", frame.width, frame.height).into_bytes();
        for row in frame.pixels.as_ref().chunks(frame.stride) {
            for bgrx in row[..usize::from(frame.width) * 4].chunks(4) {
                out.extend_from_slice(&[bgrx[2], bgrx[1], bgrx[0]]);
            }
        }
        std::fs::write(path, out).expect("writes the picture");
    }

    /// Connects to the VNC server in `MOTE_TEST_VNC` (`host:port`) with
    /// `MOTE_TEST_PASSWORD` (`mote` by default, as `temp/vnc/run.sh` sets
    /// it), and expects `MOTE_TEST_EXPECT`: `closed` (by default) once a
    /// frame came, `refused`, `declined` or `unsupported`.
    /// `MOTE_TEST_PICTURE=<file.ppm>` keeps the last frame;
    /// `MOTE_TEST_TYPE=<text>` types it (lower case letters and spaces)
    /// after the first frame, and keeps the frame two seconds later.
    /// With a Mac, `MOTE_TEST_APPLE=<srp|rsa|dhrecords|dh>` starts at that
    /// way in, and `MOTE_TEST_NO_RECORDS` plays a macOS that takes no
    /// records.
    /// `MOTE_TEST_VNC=localhost:5999 cargo test vnc::tests::live -- --ignored`.
    #[test]
    #[ignore]
    fn live() {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(
                tracing_subscriber::EnvFilter::try_from_env("MOTE_LOG")
                    .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("mote=info")),
            )
            .with_test_writer()
            .try_init();
        let var = |name: &str, default: &str| std::env::var(name).unwrap_or(default.into());
        let server = std::env::var("MOTE_TEST_VNC").expect("MOTE_TEST_VNC");
        let (host, port) = server.rsplit_once(':').expect("host:port");
        let port: u16 = port.parse().expect("port");
        let size: (u16, u16) = std::env::var("MOTE_TEST_SIZE")
            .ok()
            .and_then(|s| {
                let (w, h) = s.split_once('x')?;
                Some((w.parse().ok()?, h.parse().ok()?))
            })
            .unwrap_or((1024, 768));
        let target = Target {
            protocol: crate::connection::Protocol::Vnc,
            // MOTE_TEST_UNENCRYPTED=1 allows a server without encryption.
            allow_unencrypted: std::env::var_os("MOTE_TEST_UNENCRYPTED").is_some(),
            // MOTE_TEST_CODEC: best, lossless or low.
            vnc_codec: match var("MOTE_TEST_CODEC", "best").as_str() {
                "lossless" => crate::connection::VncCodec::Lossless,
                "low" => crate::connection::VncCodec::LowBandwidth,
                _ => crate::connection::VncCodec::Best,
            },
            // MOTE_TEST_SIZE=<width>x<height>: ask the server for that size.
            resize: std::env::var_os("MOTE_TEST_SIZE").is_some(),
            host: host.into(),
            port,
            addresses: vec![(host.into(), port)],
            // MOTE_TEST_USER: for the kinds of security that take one.
            username: var("MOTE_TEST_USER", ""),
            password: var("MOTE_TEST_PASSWORD", "mote"),
            domain: String::new(),
            width: size.0,
            height: size.1,
            scale: 100,
            quality: Default::default(),
            network: Default::default(),
            // MOTE_TEST_CLIPBOARD=<text>: offer that text as copied here,
            // and paste what the server copies.
            clipboard: std::env::var_os("MOTE_TEST_CLIPBOARD").is_some(),
            clipboard_files: false,
            sound: false,
            microphone: false,
            folder: None,
            via: Via::Direct,
            wake: None,
            reconnect: false,
            keyboard_layout: 0x409,
        };
        let typed = std::env::var("MOTE_TEST_TYPE").ok();
        let (handle, mut events) = start(target);
        // MOTE_TEST_SECONDS: stay that long, for the measurements.
        let stay = std::env::var("MOTE_TEST_SECONDS")
            .ok()
            .and_then(|s| s.parse::<u64>().ok());
        if let Some(seconds) = stay {
            let closer = handle.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(seconds));
                closer.send(Command::Close);
            });
        }
        let mut frames = 0;
        let mut typing_at = None;
        while let Some(event) = events.blocking_recv() {
            match event {
                Event::Connected { width, height } => {
                    eprintln!("connected {width}x{height}");
                    if std::env::var_os("MOTE_TEST_CLIPBOARD").is_some() {
                        handle.send(Command::Clipboard(ClipboardCommand::Copied {
                            kinds: vec![Kind::Text],
                            files: Vec::new(),
                        }));
                    }
                }
                Event::Clipboard(ClipboardEvent::Copied(kinds)) => {
                    eprintln!("remote copied {kinds:?}");
                    for kind in kinds {
                        let (reply, answer) = tokio::sync::oneshot::channel();
                        handle.send(Command::Clipboard(ClipboardCommand::Paste { kind, reply }));
                        std::thread::spawn(move || match answer.blocking_recv() {
                            Ok(Some(Content::Text(text))) => eprintln!("pasted text {text:?}"),
                            Ok(Some(Content::Html(html))) => eprintln!("pasted html {html:?}"),
                            other => eprintln!("pasted {:?}", other.ok().flatten().is_some()),
                        });
                    }
                }
                Event::Clipboard(ClipboardEvent::Wanted { kind, reply, .. }) => {
                    eprintln!("server wants {kind:?}");
                    let text = var("MOTE_TEST_CLIPBOARD", "");
                    let _ = reply.send(match kind {
                        Kind::Text => Some(Content::Text(text)),
                        _ => None,
                    });
                }
                Event::Certificate {
                    fingerprint,
                    of,
                    reply,
                    ..
                } => {
                    eprintln!("identity {of:?} {fingerprint}");
                    let _ = reply.send(crate::remote::Trust::Accepted);
                }
                Event::Protection(protection) => eprintln!("protection {protection:?}"),
                Event::KeepsSize => eprintln!("keeps its size"),
                Event::OneMonitor => eprintln!("one monitor only"),
                Event::Cursor(_) => eprintln!("cursor"),
                Event::Frame(frame) => {
                    frames += 1;
                    if let Ok(path) = std::env::var("MOTE_TEST_PICTURE") {
                        save_ppm(&path, &frame);
                    }
                    // MOTE_TEST_LAYOUT=<w>x<h>,<w>x<h>…: monitors side by
                    // side, the first the primary, after the first frame.
                    if frames == 1
                        && let Ok(layout) = std::env::var("MOTE_TEST_LAYOUT")
                    {
                        let mut x = 0;
                        let monitors = layout
                            .split(',')
                            .filter_map(|size| {
                                let (w, h) = size.split_once('x')?;
                                let (width, height) = (w.parse().ok()?, h.parse().ok()?);
                                let monitor = crate::remote::Monitor {
                                    x,
                                    y: 0,
                                    width,
                                    height,
                                    scale: 100,
                                };
                                x += width as i32;
                                Some(monitor)
                            })
                            .collect();
                        handle.send(Command::Layout(monitors));
                    }
                    // MOTE_TEST_CAPS=1: Caps Lock on, Num and Scroll Lock off,
                    // after the first frame.
                    if frames == 1 && std::env::var_os("MOTE_TEST_CAPS").is_some() {
                        handle.send(Command::Input(vec![Input::Locks {
                            caps: true,
                            num: false,
                            scroll: false,
                        }]));
                    }
                    match (&typed, typing_at) {
                        (Some(text), None) => {
                            let input = text.chars().flat_map(|c| {
                                let key = Key {
                                    scancode: scancode(c),
                                    keysym: u32::from(c),
                                };
                                [true, false].map(|down| Input::Key { key, down })
                            });
                            handle.send(Command::Input(input.collect()));
                            typing_at = Some(std::time::Instant::now());
                        }
                        (Some(_), Some(at)) if at.elapsed().as_secs() < 2 => {}
                        _ if stay.is_some() => {}
                        _ => handle.send(Command::Close),
                    }
                    handle.send(Command::FrameDone);
                    // An idle desktop sends nothing more: ask again soon.
                    if typing_at.is_some_and(|at| at.elapsed().as_secs() < 2) {
                        let handle = handle.clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_millis(500));
                            handle.send(Command::Input(vec![Input::Pointer { x: 1, y: 1 }]));
                        });
                    }
                }
                Event::Ended(ending) => {
                    let text = match ending {
                        Ending::Closed => "closed".to_owned(),
                        Ending::ServerClosed(_) => "server closed".to_owned(),
                        Ending::Failed(Failure::Refused) => "refused".to_owned(),
                        Ending::Failed(Failure::Declined(why)) => {
                            eprintln!("declined: {why}");
                            "declined".to_owned()
                        }
                        Ending::Failed(Failure::Security(
                            crate::remote::Security::Unsupported(kinds),
                        )) => {
                            eprintln!("unsupported: {kinds}");
                            "unsupported".to_owned()
                        }
                        Ending::Failed(Failure::Security(crate::remote::Security::Unencrypted)) => {
                            "unencrypted".to_owned()
                        }
                        Ending::Failed(Failure::Security(crate::remote::Security::Other(why))) => {
                            format!("security: {why}")
                        }
                        Ending::Failed(Failure::Protocol(e) | Failure::Lost(e)) => {
                            format!("failed: {e}")
                        }
                        Ending::Failed(Failure::Rejected) => "rejected".to_owned(),
                        Ending::Failed(_) => "failed".to_owned(),
                    };
                    eprintln!("ended: {text}, after {frames} frames");
                    assert_eq!(text, var("MOTE_TEST_EXPECT", "closed"));
                    return;
                }
                _ => {}
            }
        }
    }

    /// The scancode of a lower case letter or a space, on any layout's
    /// keyboard that has it where US English does.
    fn scancode(c: char) -> u16 {
        let rows = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];
        let starts = [0x10, 0x1E, 0x2C];
        for (row, start) in rows.iter().zip(starts) {
            if let Some(at) = row.find(c) {
                return start + at as u16;
            }
        }
        0x39
    }
}
