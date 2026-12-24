//! Dragging on the rail. A group's circle moves its group: its slot
//! empties, and as the pointer moves along the rail the circles between
//! that slot and the one under the pointer slide over to open a gap there,
//! so the rail shows the order a drop will leave. A connection dragged here
//! from the list goes into the group it is dropped on. One drop target
//! covers the whole strip and finds the place from the pointer.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, glib};

use super::super::AppMsg;

/// What a group's drag carries: this marker, a tab, and the group's key.
/// A connection's carries its id alone.
const GROUP_DRAG: &str = "mote:group\t";

/// How near the strip's top or bottom edge a drag scrolls it, and how far
/// it moves at most each frame.
const EDGE: f64 = 32.0;
const STEP: f64 = 8.0;

/// The circles come after Quick Connect.
const FIRST: i32 = 1;

thread_local! {
    /// The slide's distance, one slot, which is only known once the rail
    /// is laid out.
    static SHIFT_CSS: OnceCell<(gtk::CssProvider, Cell<i32>)> = const { OnceCell::new() };
}

/// Whether what is dragged is a group, not a connection.
pub(in crate::app) fn is_group(payload: &str) -> bool {
    payload.starts_with(GROUP_DRAG)
}

/// Let a group's row be picked up by its circle.
pub(super) fn drag_source(row: &gtk::ListBoxRow, key: &str) {
    let drag = gtk::DragSource::new();
    drag.set_actions(gdk::DragAction::MOVE);
    let payload = format!("{GROUP_DRAG}{key}");
    drag.connect_prepare(glib::clone!(
        #[weak]
        row,
        #[upgrade_or]
        None,
        move |source, x, y| {
            // The circle alone under the pointer, held where it was grabbed.
            if let Some(circle) = super::face(&row) {
                let (dx, dy) = circle
                    .compute_bounds(&row)
                    .map_or((0.0, 0.0), |b| (f64::from(b.x()), f64::from(b.y())));
                source.set_icon(
                    Some(&gtk::WidgetPaintable::new(Some(&circle))),
                    (x - dx) as i32,
                    (y - dy) as i32,
                );
            }
            Some(gdk::ContentProvider::for_value(&payload.to_value()))
        }
    ));
    drag.connect_drag_begin(glib::clone!(
        #[weak]
        row,
        move |_, _| row.add_css_class("rail-dragged")
    ));
    drag.connect_drag_end(glib::clone!(
        #[weak]
        row,
        move |_, _, _| row.remove_css_class("rail-dragged")
    ));
    row.add_controller(drag);
}

/// Take drags on `list`, whose circles show the groups `keys` in order.
/// `scroller` is scrolled while the pointer is near its top or bottom edge.
pub(super) fn drop_target(
    list: &gtk::ListBox,
    scroller: &gtk::ScrolledWindow,
    keys: Rc<Vec<String>>,
    input: &relm4::Sender<AppMsg>,
) {
    let target = gtk::DropTarget::new(glib::Type::STRING, gdk::DragAction::MOVE);
    // Read as the drag comes in, so the hover knows what it is.
    target.set_preload(true);
    let scroll = Scroll::new(scroller);
    let aim = Rc::new(Aim {
        keys,
        middles: RefCell::default(),
    });

    target.connect_motion(glib::clone!(
        #[strong]
        aim,
        #[strong]
        scroll,
        #[weak]
        list,
        #[upgrade_or]
        gdk::DragAction::empty(),
        move |target, _, y| {
            let place = payload(target).and_then(|dragged| aim.at(&list, &dragged, y));
            aim.show(&list, place.as_ref());
            match place {
                Some(_) => {
                    scroll.follow(&list, y);
                    gdk::DragAction::MOVE
                }
                None => {
                    scroll.set(0.0);
                    gdk::DragAction::empty()
                }
            }
        }
    ));
    target.connect_leave(glib::clone!(
        #[strong]
        aim,
        #[strong]
        scroll,
        #[weak]
        list,
        move |_| {
            aim.show(&list, None);
            aim.middles.take();
            scroll.set(0.0);
        }
    ));
    let input = input.clone();
    target.connect_drop(glib::clone!(
        #[weak]
        list,
        #[upgrade_or]
        false,
        move |_, value, _, y| {
            scroll.set(0.0);
            let place = value
                .get::<String>()
                .ok()
                .and_then(|dragged| aim.at(&list, &dragged, y));
            aim.show(&list, None);
            let Some(place) = place else {
                return false;
            };
            let message = match place {
                Place::Gap { from, gap } => AppMsg::MoveGroup {
                    key: aim.keys[from].clone(),
                    gap,
                },
                Place::Into { at, connection } => AppMsg::SetGroup {
                    id: connection,
                    group: aim.keys[at].clone(),
                },
            };
            // Once GTK is done with the drop: the move rebuilds the strip,
            // this target and its list with it.
            let input = input.clone();
            glib::idle_add_local_once(move || input.emit(message));
            true
        }
    ));
    list.add_controller(target);
}

fn payload(target: &gtk::DropTarget) -> Option<String> {
    target.value()?.get::<String>().ok()
}

/// Where a drop would go.
enum Place {
    /// The group at `from`, into the gap before the one at `gap`.
    Gap { from: usize, gap: usize },
    /// A connection, into the group at `at`.
    Into { at: usize, connection: String },
}

struct Aim {
    keys: Rc<Vec<String>>,
    /// The circles' middles where they rest, taken before anything slides:
    /// the gap is found from these, so a circle sliding under the pointer
    /// does not move the gap back.
    middles: RefCell<Option<Vec<f64>>>,
}

impl Aim {
    fn at(&self, list: &gtk::ListBox, dragged: &str, y: f64) -> Option<Place> {
        let Some(key) = dragged.strip_prefix(GROUP_DRAG) else {
            let row = list.row_at_y(y as i32)?;
            let at = usize::try_from(row.index() - FIRST).ok()?;
            return (at < self.keys.len()).then(|| Place::Into {
                at,
                connection: dragged.to_owned(),
            });
        };
        let from = self.keys.iter().position(|k| k == key)?;
        let mut middles = self.middles.borrow_mut();
        let middles = middles.get_or_insert_with(|| {
            let bounds: Vec<_> = self
                .rows(list)
                .filter_map(|row| row.compute_bounds(list))
                .collect();
            if let [.., a, b] = bounds.as_slice() {
                set_slot((b.y() - a.y()).round() as i32);
            }
            bounds
                .iter()
                .map(|b| f64::from(b.y() + b.height() / 2.0))
                .collect()
        });
        let gap = middles.iter().take_while(|&&middle| y > middle).count();
        Some(Place::Gap { from, gap })
    }

    fn rows(&self, list: &gtk::ListBox) -> impl Iterator<Item = gtk::ListBoxRow> {
        (0..self.keys.len() as i32).filter_map(move |i| list.row_at_index(i + FIRST))
    }

    /// Slide the circles to open the gap a group would land in, or ring the
    /// one a connection would go into; at rest for neither. The slide
    /// itself is a CSS transition (styles.css).
    fn show(&self, list: &gtk::ListBox, place: Option<&Place>) {
        for (i, row) in self.rows(list).enumerate() {
            let way = match place {
                Some(&Place::Gap { from, gap }) => shift(i, from, gap),
                _ => 0,
            };
            let into = matches!(place, Some(Place::Into { at, .. }) if *at == i);
            for (class, on) in [
                ("rail-shift-up", way < 0),
                ("rail-shift-down", way > 0),
                ("rail-into", into),
            ] {
                if on {
                    row.add_css_class(class);
                } else {
                    row.remove_css_class(class);
                }
            }
        }
    }
}

/// Which way circle `i` slides while the one at `from` is aimed at `gap`:
/// up (-1) or down (1) a slot to make room, or not at all.
fn shift(i: usize, from: usize, gap: usize) -> i32 {
    let to = if gap > from { gap - 1 } else { gap };
    if from < i && i <= to {
        -1
    } else if to <= i && i < from {
        1
    } else {
        0
    }
}

/// Make a slide one slot, `px` tall: a circle's own height and the space
/// after it, as the theme and the text scale lay them out.
fn set_slot(px: i32) {
    if px <= 0 {
        return;
    }
    SHIFT_CSS.with(|cell| {
        let (provider, current) = cell.get_or_init(|| {
            let provider = gtk::CssProvider::new();
            if let Some(display) = gdk::Display::default() {
                gtk::style_context_add_provider_for_display(
                    &display,
                    &provider,
                    gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
                );
            }
            (provider, Cell::new(0))
        });
        if current.replace(px) != px {
            provider.load_from_string(&format!(
                ".rail-list > row.rail-shift-up {{ transform: translateY(-{px}px); }}\n\
                 .rail-list > row.rail-shift-down {{ transform: translateY({px}px); }}"
            ));
        }
    });
}

/// Scrolling the strip while a drag rests near its top or bottom edge,
/// which no pointer wheel can do mid-drag.
#[derive(Clone)]
struct Scroll {
    // Weak: the scroller holds the list, which holds the target holding this.
    scroller: glib::WeakRef<gtk::ScrolledWindow>,
    speed: Rc<Cell<f64>>,
    tick: Rc<RefCell<Option<glib::SourceId>>>,
}

impl Scroll {
    fn new(scroller: &gtk::ScrolledWindow) -> Self {
        Self {
            scroller: scroller.downgrade(),
            speed: Rc::default(),
            tick: Rc::default(),
        }
    }

    /// Set the speed from the pointer at `y` on `list`.
    fn follow(&self, list: &gtk::ListBox, y: f64) {
        let Some(scroller) = self.scroller.upgrade() else {
            return;
        };
        let Some(point) = list.compute_point(&scroller, &gtk::graphene::Point::new(0.0, y as f32))
        else {
            return;
        };
        let (y, height) = (f64::from(point.y()), f64::from(scroller.height()));
        self.set(if y < EDGE {
            -STEP * (EDGE - y) / EDGE
        } else if y > height - EDGE {
            STEP * (y - (height - EDGE)) / EDGE
        } else {
            0.0
        });
    }

    fn set(&self, speed: f64) {
        self.speed.set(speed);
        if speed == 0.0 {
            if let Some(tick) = self.tick.borrow_mut().take() {
                tick.remove();
            }
            return;
        }
        if self.tick.borrow().is_some() {
            return;
        }
        let this = self.clone();
        let tick = glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
            let Some(scroller) = this.scroller.upgrade().filter(|s| s.root().is_some()) else {
                this.tick.borrow_mut().take();
                return glib::ControlFlow::Break;
            };
            let adjustment = scroller.vadjustment();
            let end = (adjustment.upper() - adjustment.page_size()).max(0.0);
            adjustment.set_value((adjustment.value() + this.speed.get()).clamp(0.0, end));
            glib::ControlFlow::Continue
        });
        *self.tick.borrow_mut() = Some(tick);
    }
}

#[cfg(test)]
mod tests {
    use super::shift;

    #[test]
    fn circles_make_room() {
        let ways = |from, gap| (0..5).map(|i| shift(i, from, gap)).collect::<Vec<_>>();
        // Down from the first slot to the gap before the fourth.
        assert_eq!(ways(0, 3), [0, -1, -1, 0, 0]);
        // Down to the end.
        assert_eq!(ways(1, 5), [0, 0, -1, -1, -1]);
        // Up from the fourth to the top.
        assert_eq!(ways(3, 0), [1, 1, 1, 0, 0]);
        // Either side of itself: nothing moves.
        assert_eq!(ways(2, 2), [0; 5]);
        assert_eq!(ways(2, 3), [0; 5]);
    }
}
