//! The name beside an item of the rail, shown the moment the pointer is on
//! it in place of a tooltip's wait: the strip is icons alone, read by
//! pointing along it.

use adw::prelude::*;
use gtk::{cairo, glib};

/// How far the arrow reaches out of the label, and how tall it is where it
/// meets it.
const ARROW_DEPTH: f64 = 7.0;
const ARROW_HEIGHT: f64 = 14.0;
/// How far the arrow's tip stands from the circle.
const TIP_GAP: f32 = 5.0;
/// Room left round the label for its shadow.
const SHADOW: f64 = 4.0;

pub(super) fn attach(row: &gtk::ListBoxRow, name: &str) {
    let pad = SHADOW as i32;
    let label = gtk::Label::new(Some(name));
    label.add_css_class("caption-heading");
    label.set_margin_start(pad + ARROW_DEPTH as i32 + 10);
    label.set_margin_end(pad + 10);
    label.set_margin_top(pad + 6);
    label.set_margin_bottom(pad + 6);
    // GTK's own arrow has a fixed size, larger than this wants: the bubble
    // and a smaller arrow are drawn as one shape behind the text.
    let shape = gtk::DrawingArea::new();
    shape.add_css_class("rail-label-shape");
    shape.set_draw_func(draw_shape);
    let content = gtk::Overlay::new();
    content.set_child(Some(&shape));
    content.add_overlay(&label);
    content.set_measure_overlay(&label, true);
    // Shown and hidden by the pointer alone: no grab, no focus, no clicks.
    let popover = gtk::Popover::builder()
        .css_classes(["rail-label"])
        .has_arrow(false)
        .position(gtk::PositionType::Right)
        .autohide(false)
        .can_focus(false)
        .can_target(false)
        .child(&content)
        .build();
    popover.set_parent(row);
    // can_target alone leaves the popover's surface taking the pointer
    // where it reaches back over the row, which would flicker the label;
    // an empty input region lets the pointer through. GTK sets the region
    // at each layout, so it is cleared again after GTK's own handler.
    popover.connect_realize(|popover| {
        if let Some(surface) = popover.surface() {
            surface.connect_layout(|surface, _, _| {
                surface.set_input_region(Some(&cairo::Region::create()));
            });
        }
    });
    let motion = gtk::EventControllerMotion::new();
    motion.connect_enter(glib::clone!(
        #[weak]
        row,
        #[weak]
        popover,
        move |_, _, _| {
            if !menu_open(&row, &popover) {
                popover.set_pointing_to(super::face_area(&row, TIP_GAP - SHADOW as f32).as_ref());
                popover.popup();
            }
        }
    ));
    motion.connect_leave(glib::clone!(
        #[weak]
        popover,
        move |_| popover.popdown()
    ));
    row.add_controller(motion);
    // Any press puts the label away: a pick moves on, and a right click
    // opens the menu the label would sit on.
    let press = gtk::GestureClick::new();
    press.set_button(0);
    press.set_propagation_phase(gtk::PropagationPhase::Capture);
    press.connect_pressed(glib::clone!(
        #[weak]
        popover,
        move |_, _, _, _| popover.popdown()
    ));
    row.add_controller(press);
    row.connect_unmap(glib::clone!(
        #[weak]
        popover,
        move |_| popover.popdown()
    ));
    row.connect_destroy(move |_| popover.unparent());
}

/// Whether a menu of the row's, any popover besides its label, is open.
fn menu_open(row: &gtk::ListBoxRow, label: &gtk::Popover) -> bool {
    let mut child = row.first_child();
    while let Some(widget) = child {
        if widget.is::<gtk::Popover>()
            && widget != *label.upcast_ref::<gtk::Widget>()
            && widget.is_visible()
        {
            return true;
        }
        child = widget.next_sibling();
    }
    false
}

/// The bubble and its arrow as one outline, over a soft shadow.
fn draw_shape(area: &gtk::DrawingArea, cr: &cairo::Context, w: i32, h: i32) {
    use std::f64::consts::{FRAC_PI_2, PI};
    let (w, h) = (f64::from(w), f64::from(h));
    let pad = SHADOW + 0.5;
    // In a right-to-left language the label is to the rail's left, its
    // arrow at its other end.
    if area.direction() == gtk::TextDirection::Rtl {
        cr.translate(w, 0.0);
        cr.scale(-1.0, 1.0);
    }
    let (tip, top, right, bottom) = (pad, pad, w - pad, h - pad);
    let left = tip + ARROW_DEPTH;
    let r = 6.0_f64.min((bottom - top) / 2.0);
    let (mid, half) = (h / 2.0, ARROW_HEIGHT / 2.0);
    let trace = |dy: f64| {
        cr.new_path();
        cr.move_to(left, mid - half + dy);
        cr.line_to(tip, mid + dy);
        cr.line_to(left, mid + half + dy);
        cr.arc_negative(left + r, bottom - r + dy, r, PI, FRAC_PI_2);
        cr.arc_negative(right - r, bottom - r + dy, r, FRAC_PI_2, 0.0);
        cr.arc_negative(right - r, top + r + dy, r, 0.0, -FRAC_PI_2);
        cr.arc_negative(left + r, top + r + dy, r, -FRAC_PI_2, -PI);
        cr.close_path();
    };
    trace(1.0);
    let shade = if adw::StyleManager::default().is_dark() {
        0.04
    } else {
        0.02
    };
    cr.set_source_rgba(0.0, 0.0, 0.0, shade);
    for i in (1..=SHADOW as i32).rev() {
        cr.set_line_width(2.0 * f64::from(i));
        let _ = cr.stroke_preserve();
    }
    trace(0.0);
    let paint = |color: gtk::gdk::RGBA, alpha: f64| {
        cr.set_source_rgba(
            color.red().into(),
            color.green().into(),
            color.blue().into(),
            f64::from(color.alpha()) * alpha,
        );
    };
    paint(area.color(), 1.0);
    let _ = cr.fill_preserve();
    let edge = area
        .ancestor(gtk::Popover::static_type())
        .map_or_else(|| area.color(), |popover| popover.color());
    paint(edge, 0.15);
    cr.set_line_width(1.0);
    let _ = cr.stroke();
}
