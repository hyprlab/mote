//! The remote desktop's size: the window's, or a fixed resolution.

use gtk::glib;
use gtk::prelude::*;
use relm4::prelude::*;

use super::{Page, Session, SessionInput, SessionOutput, device_scale, window_of};
use crate::connection::Scaling;
use crate::remote;
use crate::resolution::Resolution;

impl Session {
    /// The size and scale in percent to ask the server for, or None where
    /// the desktop keeps its size. A fixed resolution is a monitor of that
    /// size: at 100 %, whatever this screen's scale is.
    fn wanted_size(&self) -> Option<(u16, u16, u32)> {
        match self.resolution {
            Some(Resolution { width, height }) => Some((width, height, 100)),
            None if self.scaling == Scaling::Resize => self.window_size(),
            None => None,
        }
    }

    /// The size to connect with, once the window has one: a desktop that
    /// keeps its size starts with the window's.
    pub(super) fn first_size(&self) -> Option<(u16, u16, u32)> {
        let window = self.window_size()?;
        Some(self.wanted_size().unwrap_or(window))
    }

    /// The window settled on a size, or another one is wanted.
    pub(super) fn send_size(&self) {
        if self.spread.is_none()
            && (self.page == Page::Desktop || self.unseen)
            && let (Some(handle), Some((width, height, scale))) = (&self.handle, self.wanted_size())
        {
            self.display.set_asked(width, height);
            handle.send(remote::Command::Resize {
                width: width.into(),
                height: height.into(),
                scale,
            });
        }
    }

    /// Take a scaling and a resolution from the menu, and keep them.
    pub(super) fn set_size(
        &mut self,
        scaling: Scaling,
        resolution: Option<Resolution>,
        sender: &ComponentSender<Self>,
    ) {
        self.scaling = scaling.with(resolution);
        self.resolution = resolution;
        self.display.set_mode(self.scaling);
        // Each choice can change the other.
        let resolution = super::controls::resolution_key(resolution);
        self.actions
            .change_action_state("scaling", &self.scaling.key().to_variant());
        self.actions
            .change_action_state("resolution", &resolution.to_variant());
        let _ = sender.output(SessionOutput::Size {
            id: self.connection.id.clone(),
            scaling: self.scaling,
            resolution: self.resolution,
        });
        sender.input(SessionInput::Resized);
    }

    /// A server that answers a resize with a desktop of another size may
    /// just be slow, so it counts as keeping its size only if it still
    /// does a few seconds later.
    pub(super) fn check_size_kept(&mut self, sender: &ComponentSender<Self>) {
        if self.display.keeps_size() && !self.size_told && !self.size_checking {
            self.size_checking = true;
            let input = sender.input_sender().clone();
            glib::timeout_add_local_once(std::time::Duration::from_secs(3), move || {
                input.emit(SessionInput::SizeKept);
            });
        }
    }

    /// The size that fills the window, in the screen's own pixels, and the
    /// screen's scale in percent: the room the window has, so that one
    /// desktop pixel is one screen pixel. `None` until there is a size to
    /// go by. A session whose page isn't showing has none of its own, and
    /// takes its window's.
    fn window_size(&self) -> Option<(u16, u16, u32)> {
        let (w, h) = match (self.stack.width(), window_of(&self.stack)) {
            (0, Some(window)) if window.width() > 0 => {
                // Less the header the page would have.
                (window.width(), window.height() - 46)
            }
            (0, _) => return None,
            (w, _) => (
                w,
                self.pushed
                    .full_height()
                    .unwrap_or_else(|| self.stack.height()),
            ),
        };
        let device = device_scale(&self.stack);
        let pixels = |logical: i32| (f64::from(logical) * device).round() as i32;
        // Servers want an even width, and nothing smaller than 200.
        let w = (pixels(w).clamp(200, 8192) & !1) as u16;
        let h = pixels(h).clamp(200, 8192) as u16;
        let scale = ((device * 100.0).round() as u32).clamp(100, 500);
        Some((w, h, scale))
    }
}
