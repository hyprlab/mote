//! The rows that say how large the remote desktop is and how it meets the
//! window, in the connection editor and in New Connection Defaults:
//! Resolution, the sides of a custom one, and Scaling, which offers what
//! the resolution leaves possible.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::connection::{Kind, Scaling};
use crate::i18n::i18n;
use crate::resolution::{Resolution, SIDES};
use crate::ui::session::scaling_label;

#[derive(Clone, glib::Downgrade)]
// The weak reference the derive makes is `pub`, and so must this be.
#[allow(unreachable_pub)]
pub struct SizeRows {
    resolution: adw::ComboRow,
    width: adw::SpinRow,
    height: adw::SpinRow,
    scaling: adw::ComboRow,
    state: Rc<State>,
}

struct State {
    kind: Cell<Kind>,
    /// The ways of scaling in the row, in its order.
    offered: RefCell<Vec<Scaling>>,
    /// The rows are being filled in, not chosen from.
    filling: Cell<bool>,
    changed: Box<dyn Fn(Option<Resolution>, Scaling)>,
}

impl SizeRows {
    /// `changed` hears what is chosen from then on.
    pub(crate) fn new(
        kind: Kind,
        resolution: Option<Resolution>,
        scaling: Scaling,
        changed: impl Fn(Option<Resolution>, Scaling) + 'static,
    ) -> Self {
        let mut labels = vec![i18n("Match Window")];
        labels.extend(Resolution::PRESETS.map(Resolution::label));
        labels.push(i18n("Custom"));
        let side = |title: &str, value: u16| {
            let (least, most) = (f64::from(*SIDES.start()), f64::from(*SIDES.end()));
            let row = adw::SpinRow::with_range(least, most, 1.0);
            row.set_title(title);
            row.set_value(value.into());
            row
        };
        // What Custom starts from.
        let sides = resolution.unwrap_or(Resolution::new(1920, 1080));
        let rows = Self {
            resolution: adw::ComboRow::new(),
            width: side(&i18n("Width"), sides.width),
            height: side(&i18n("Height"), sides.height),
            scaling: adw::ComboRow::new(),
            state: Rc::new(State {
                kind: Cell::new(kind),
                offered: RefCell::default(),
                filling: Cell::new(true),
                changed: Box::new(changed),
            }),
        };
        rows.resolution.set_title(&i18n("Resolution"));
        rows.resolution.set_model(Some(&strings(&labels)));
        rows.resolution.set_selected(match resolution {
            None => 0,
            Some(size) => Resolution::PRESETS
                .iter()
                .position(|preset| *preset == size)
                .map_or(custom(), |at| at as u32 + 1),
        });
        rows.scaling.set_title(&i18n("Scaling"));
        rows.offer(scaling);
        rows.state.filling.set(false);

        rows.resolution.connect_selected_notify(glib::clone!(
            #[weak]
            rows,
            move |_| rows.resolution_chosen()
        ));
        for row in [&rows.width, &rows.height] {
            row.connect_value_notify(glib::clone!(
                #[weak]
                rows,
                move |_| rows.tell()
            ));
        }
        rows.scaling.connect_selected_notify(glib::clone!(
            #[weak]
            rows,
            move |_| rows.tell()
        ));
        rows
    }

    pub(crate) fn add_to(&self, group: &adw::PreferencesGroup) {
        group.add(&self.resolution);
        group.add(&self.width);
        group.add(&self.height);
        group.add(&self.scaling);
    }

    /// The resolution chosen; None matches the window, and a Mac keeps its
    /// own.
    pub(crate) fn resolution(&self) -> Option<Resolution> {
        if self.state.kind.get() == Kind::Macos {
            return None;
        }
        match self.resolution.selected() {
            0 => None,
            at if at == custom() => {
                // A number typed but not yet committed by leaving the field.
                self.width.update();
                self.height.update();
                Some(Resolution::new(
                    self.width.value() as u16,
                    self.height.value() as u16,
                ))
            }
            at => Resolution::PRESETS.get(at as usize - 1).copied(),
        }
    }

    pub(crate) fn scaling(&self) -> Scaling {
        let offered = self.state.offered.borrow();
        let chosen = offered.get(self.scaling.selected() as usize);
        chosen.or(offered.first()).copied().unwrap_or_default()
    }

    /// Follow the protocol chosen, keeping the scaling where it is offered.
    pub(crate) fn set_kind(&self, kind: Kind) {
        let scaling = self.scaling();
        self.state.kind.set(kind);
        self.offer(scaling);
    }

    /// Offer the ways of scaling there are, with `scaling` chosen where it
    /// is one of them, and otherwise the first.
    fn offer(&self, scaling: Scaling) {
        let mac = self.state.kind.get() == Kind::Macos;
        self.resolution.set_visible(!mac);
        let typed = !mac && self.resolution.selected() == custom();
        self.width.set_visible(typed);
        self.height.set_visible(typed);

        // Neither a fixed desktop nor a Mac's takes the window's size.
        let follows = !mac && self.resolution.selected() == 0;
        let offered: Vec<Scaling> = Scaling::ALL
            .into_iter()
            .filter(|s| follows || *s != Scaling::Resize)
            .collect();
        let chosen = offered.iter().position(|s| *s == scaling).unwrap_or(0);
        let labels: Vec<String> = offered.iter().map(|s| scaling_label(*s)).collect();
        let filling = self.state.filling.replace(true);
        self.state.offered.replace(offered);
        self.scaling.set_model(Some(&strings(&labels)));
        self.scaling.set_selected(chosen as u32);
        self.state.filling.set(filling);
    }

    fn resolution_chosen(&self) {
        let fixed = !self.state.offered.borrow().contains(&Scaling::Resize);
        let follows = self.resolution.selected() == 0;
        // From a fixed resolution back to the window's, it follows it.
        self.offer(if fixed && follows {
            Scaling::Resize
        } else {
            self.scaling()
        });
        self.tell();
    }

    fn tell(&self) {
        if !self.state.filling.get() {
            (self.state.changed)(self.resolution(), self.scaling());
        }
    }
}

/// The place of Custom in the row: after Match Window and the presets.
fn custom() -> u32 {
    Resolution::PRESETS.len() as u32 + 1
}

fn strings(labels: &[String]) -> gtk::StringList {
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    gtk::StringList::new(&labels)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs a display: `cargo test size_rows -- --ignored`.
    #[test]
    #[ignore]
    fn the_scaling_follows_the_resolution() {
        adw::init().unwrap();
        let told = Rc::new(RefCell::new(Vec::new()));
        let heard = told.clone();
        let rows = SizeRows::new(Kind::Rdp, None, Scaling::Resize, move |r, s| {
            heard.borrow_mut().push((r, s));
        });
        let full_hd = Resolution::new(1920, 1080);
        let at = 1 + Resolution::PRESETS
            .iter()
            .position(|r| *r == full_hd)
            .unwrap() as u32;

        // A preset can't be resized with the window, and is told once.
        rows.resolution.set_selected(at);
        assert_eq!(told.take(), [(Some(full_hd), Scaling::Fit)]);
        assert!(!rows.width.is_visible());
        rows.scaling.set_selected(1);
        assert_eq!(told.take(), [(Some(full_hd), Scaling::Actual)]);

        // Custom shows its sides, and keeps the scaling.
        rows.resolution.set_selected(custom());
        assert!(rows.width.is_visible() && rows.height.is_visible());
        told.take();
        rows.width.set_value(1501.0);
        let custom_size = Some(Resolution::new(1500, 1080));
        assert_eq!(told.take(), [(custom_size, Scaling::Actual)]);

        // A Mac keeps its size; back at RDP, the choice is still there.
        rows.set_kind(Kind::Macos);
        assert_eq!((rows.resolution(), rows.scaling()), (None, Scaling::Actual));
        assert!(!rows.resolution.is_visible() && !rows.width.is_visible());
        rows.set_kind(Kind::Rdp);
        assert_eq!(rows.resolution(), custom_size);

        // Back to the window's size, it follows the window.
        rows.resolution.set_selected(0);
        assert_eq!((rows.resolution(), rows.scaling()), (None, Scaling::Resize));
        assert!(!rows.width.is_visible());

        // Nothing keeps the rows once they are let go of.
        let weak = rows.resolution.downgrade();
        drop(rows);
        assert!(weak.upgrade().is_none());
    }
}
