//! What the session does with what the engine tells it, and with how the
//! session ended.

use adw::prelude::*;
use relm4::prelude::*;

use super::*;

impl Session {
    pub(super) fn event(
        &mut self,
        event: Event,
        sender: &ComponentSender<Self>,
        root: &adw::ToolbarView,
    ) {
        match event {
            Event::Certificate {
                host,
                port,
                fingerprint,
                of,
                also,
                reply,
            } => {
                let known = also
                    .iter()
                    .chain([&(host.clone(), port)])
                    .filter_map(|(host, port)| {
                        config::trusted_fingerprint(host, *port, of == remote::Identity::ServerKey)
                    })
                    .collect();
                self.check_certificate((&host, port), fingerprint, of, known, reply, root);
            }
            Event::Trying(address) => {
                self.connecting
                    .set_description(Some(&gtk::glib::markup_escape_text(&address)));
                self.info.facts.borrow_mut().address.clone_from(&address);
                self.address = address;
            }
            Event::Waking => self.connecting.set_title(&i18n_f(
                "Waking {name}…",
                &[("name", &self.connection.title())],
            )),
            Event::Reconnecting => {
                self.connecting.set_title(&i18n_f(
                    "Reconnecting to {name}…",
                    &[("name", &self.connection.title())],
                ));
                self.page = Page::Connecting;
                self.unseen = false;
            }
            Event::Connected { width, height } => {
                tracing::info!("connected, {width}×{height}");
                self.info.facts.borrow_mut().connected(width, height);
                // A reactivation reports the desktop again; only a new
                // connection counts.
                if self.page != Page::Desktop && !self.unseen {
                    // The last connection's picture would show until the
                    // first frame, and parts of it after: the connecting
                    // page stays until then, and the picture starts empty.
                    self.unseen = true;
                    self.display.clear();
                    for display in self.spread.iter().flat_map(|s| s.displays()) {
                        display.clear();
                    }
                    let _ = sender.output(SessionOutput::Connected(self.connection.id.clone()));
                    self.tell_clipboard(sender);
                    // The window may have changed size while the session
                    // was away, and a layout of several monitors is gone.
                    sender.input(SessionInput::Resized);
                    if let (Some(spread), Some(handle)) = (&self.spread, &self.handle) {
                        handle.send(remote::Command::Layout(spread.layout.clone()));
                    }
                }
                if !self.unseen {
                    self.page = Page::Desktop;
                    self.display.grab_focus();
                }
                if std::mem::take(&mut self.remember) {
                    let _ = sender.output(SessionOutput::Remember {
                        id: self.connection.id.clone(),
                        username: self.username.clone(),
                        domain: self.domain.clone(),
                        password: self.password.clone(),
                    });
                }
            }
            Event::Frame(frame) => {
                self.info.facts.borrow_mut().frame();
                self.display.show_frame(frame);
                if std::mem::take(&mut self.unseen) {
                    self.page = Page::Desktop;
                    self.display.grab_focus();
                }
                self.check_size_kept(sender);
                if let (Some(spread), Some(texture)) = (&self.spread, self.display.texture()) {
                    for display in spread.displays() {
                        display.show_texture(texture.clone());
                    }
                }
                // The next frame can come now, and replace this one if it
                // isn't painted yet: what is painted is the newest there is.
                if let Some(handle) = &self.handle {
                    handle.send(remote::Command::FrameDone);
                }
            }
            Event::Bell => self.display.error_bell(),
            Event::Protection(protection) => {
                self.info.facts.borrow_mut().protection = Some(protection);
                self.tell_protection(protection, sender);
            }
            Event::Details { security, desktop } => {
                let mut facts = self.info.facts.borrow_mut();
                facts.security = Some(security);
                facts.desktop = desktop;
            }
            Event::Video(codec) => self.info.facts.borrow_mut().codec = Some(codec),
            Event::Received(total) => self.info.facts.borrow_mut().received(total),
            Event::Cursor(cursor) => {
                for display in self.spread.iter().flat_map(|s| s.displays()) {
                    display.set_remote_cursor(cursor.clone());
                }
                self.display.set_remote_cursor(cursor);
            }
            Event::KeepsSize => {
                self.display.set_keeps_size();
                self.check_size_kept(sender);
            }
            event @ (Event::Server(_)
            | Event::System(_)
            | Event::Graphics { .. }
            | Event::NoH264) => {
                if let Event::Server(server) = &event {
                    self.info.facts.borrow_mut().server =
                        Some(crate::ui::scan::server_name(*server));
                }
                if self.findings.learn(event) && self.h264_warning {
                    let toast =
                        adw::Toast::new(&i18n("The remote computer is not sending H.264 video"));
                    toast.set_button_label(Some(&i18n("How to Fix")));
                    toast.set_timeout(10);
                    let input = sender.input_sender().clone();
                    toast.connect_button_clicked(move |_| input.emit(SessionInput::H264Help));
                    self.toasts.add_toast(toast);
                }
            }
            Event::OneMonitor => {
                if self.spread.is_some() {
                    self.gather(sender);
                    self.toasts.add_toast(adw::Toast::new(&i18n(
                        "The remote desktop can only use one monitor",
                    )));
                }
            }
            Event::Clipboard(event) => {
                if let Some(clipboard) = &self.clipboard {
                    clipboard.event(event);
                }
            }
            Event::Ended(ending) => {
                self.finished();
                if let Some(spread) = self.spread.take() {
                    spread.close();
                    self.display.set_viewport(None);
                }
                self.display.report();
                self.clipboard = None;
                self.handle = None;
                self.ended(ending, sender);
            }
        }
    }

    fn ended(&mut self, ending: Ending, sender: &ComponentSender<Self>) {
        let unseen = std::mem::take(&mut self.unseen);
        let was_connected = self.page == Page::Desktop || unseen;
        if !matches!(ending, Ending::Closed) {
            let _ = sender.output(SessionOutput::Stopped(self.connection.id.clone()));
        }
        match endings::shown(
            ending,
            &self.connection,
            was_connected,
            self.findings.offered,
        ) {
            endings::Shown::Nothing => {}
            endings::Shown::SignIn(message) => {
                self.page = Page::SignIn;
                self.sign_in.refused(&message);
            }
            endings::Shown::Page {
                title,
                description,
                help,
                allow,
            } => {
                self.help.set_visible(help);
                self.allow.set_visible(allow);
                self.ended.set_title(&title);
                self.ended
                    .set_description(Some(&gtk::glib::markup_escape_text(&description)));
                self.page = Page::Ended;
            }
        }
    }

    /// Say, once for a connection, that its server protects the session
    /// less than encryption by a server known to be the right one.
    fn tell_protection(&mut self, protection: remote::Protection, sender: &ComponentSender<Self>) {
        use remote::Protection;
        let text = match protection {
            Protection::Verified => return,
            Protection::Unverified => i18n("Encrypted, but nothing shows which computer this is"),
            Protection::PasswordOnly => i18n("Only the password was encrypted, not the session"),
            Protection::Unencrypted => i18n("Not encrypted: the network can see this session"),
        };
        tracing::info!("{text}");
        if self.connection.protection_told {
            return;
        }
        self.connection.protection_told = true;
        let toast = adw::Toast::new(&text);
        toast.set_timeout(10);
        self.toasts.add_toast(toast);
        let _ = sender.output(SessionOutput::ProtectionTold(self.connection.id.clone()));
    }
}
