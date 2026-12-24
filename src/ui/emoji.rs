//! Picking an emoji, for a connection's avatar or a group, without keeping
//! any of it in memory.
//!
//! GTK's own chooser makes a label for each of its nearly two thousand
//! emoji. With a color emoji font drawn as vectors (Fedora's Noto Color
//! Emoji is COLRv1), cairo keeps every glyph it has measured as a
//! recording, and Pango and cairo keep the font long after the chooser is
//! gone: Hylki measured 190 MB for a chooser that was only built and nearly
//! 600 MB for one shown.
//!
//! This one, first made for Cargo, is built when it is asked for and
//! destroyed when it closes. Its grid makes cells only for the emoji on
//! screen, each drawn into pixels rather than shown as text, so GTK's
//! renderer never caches emoji glyphs (it would keep their font alive).
//! Its list of emoji is read from GTK's resources while it is open and
//! dropped with it, and once it has closed [`release`] clears the font
//! caches its drawing filled and gives the freed memory back. The emoji
//! picked is kept as an image ([`super::avatar::keep_emoji`]), so showing
//! it never loads the font again.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{cairo, gdk, gio, glib, graphene, gsk, pango};

use crate::i18n::{i18n, i18n_noop};

/// One emoji from GTK's list.
struct Emoji {
    text: String,
    /// Name and keywords, lower case, for the search.
    words: String,
    group: u32,
}

/// A cell's size, in points.
const CELL: i32 = 32;

/// How much of its square an emoji in a cell fills.
const CELL_FILL: f32 = 0.8;

/// The groups shown as tabs, in GTK's order. Group 2 is skin tones and hair
/// styles, parts of other emoji rather than emoji of their own.
const GROUPS: [(u32, &str, &str); 9] = [
    (0, "emoji-people-symbolic", i18n_noop("Smileys")),
    (1, "emoji-body-symbolic", i18n_noop("People")),
    (3, "emoji-nature-symbolic", i18n_noop("Animals and Nature")),
    (4, "emoji-food-symbolic", i18n_noop("Food and Drink")),
    (5, "emoji-travel-symbolic", i18n_noop("Travel and Places")),
    (6, "emoji-activities-symbolic", i18n_noop("Activities")),
    (7, "emoji-objects-symbolic", i18n_noop("Objects")),
    (8, "emoji-symbols-symbolic", i18n_noop("Symbols")),
    (9, "emoji-flags-symbolic", i18n_noop("Flags")),
];

/// GTK's emoji list, `a(aussasasu)`: code points, name, translated name,
/// keywords, translated keywords, group. A light skin tone (U+1F3FB), or a
/// zero in newer lists, marks where a tone may go; with none chosen it is
/// left out, as GTK's chooser does. A zero kept would be a NUL inside the
/// text, which GTK refuses.
fn load() -> Vec<Emoji> {
    let Ok(bytes) = gio::resources_lookup_data(
        "/org/gtk/libgtk/emoji/en.data",
        gio::ResourceLookupFlags::NONE,
    ) else {
        return Vec::new();
    };
    let ty = glib::VariantTy::new("a(aussasasu)").expect("a valid type");
    let list = glib::Variant::from_bytes_with_type(&bytes, ty);
    let mut out = Vec::with_capacity(list.n_children());
    for item in list.iter() {
        let Some((codes, name, local, keys, local_keys, group)) =
            item.get::<(Vec<u32>, String, String, Vec<String>, Vec<String>, u32)>()
        else {
            continue;
        };
        if group == 2 {
            continue;
        }
        let text: String = codes
            .iter()
            .filter(|c| **c != 0x1F3FB && **c != 0)
            .filter_map(|c| char::from_u32(*c))
            .collect();
        if text.is_empty() {
            continue;
        }
        let words =
            format!("{name} {local} {} {}", keys.join(" "), local_keys.join(" ")).to_lowercase();
        out.push(Emoji { text, words, group });
    }
    out
}

/// `text` in the middle of a square `pixels` to a side, filling `fill` of
/// it, over `background` if there is one. Drawn by cairo and handed back as
/// pixels: the renderer a window has would keep the glyph, and its font.
pub(super) fn draw(
    widget: &impl IsA<gtk::Widget>,
    text: &str,
    pixels: i32,
    fill: f32,
    background: Option<gdk::RGBA>,
) -> Option<gdk::Texture> {
    let side = pixels as f32;
    let layout = widget.create_pango_layout(Some(text));
    let mut font = pango::FontDescription::from_string("Sans");
    font.set_absolute_size(f64::from(side * fill) * f64::from(pango::SCALE));
    layout.set_font_description(Some(&font));
    // Its ink centered, not its line: emoji sit off the middle of theirs.
    let (ink, _) = layout.pixel_extents();
    let area = graphene::Rect::new(0.0, 0.0, side, side);
    let snapshot = gtk::Snapshot::new();
    // Drawn even with no background, so the picture is the whole square.
    snapshot.append_color(
        &background.unwrap_or(gdk::RGBA::new(0.0, 0.0, 0.0, 0.0)),
        &area,
    );
    snapshot.translate(&graphene::Point::new(
        (side - ink.width() as f32) / 2.0 - ink.x() as f32,
        (side - ink.height() as f32) / 2.0 - ink.y() as f32,
    ));
    snapshot.append_layout(&layout, &gdk::RGBA::BLACK);
    let node = snapshot.to_node()?;
    let renderer = gsk::CairoRenderer::new();
    renderer
        .realize_for_display(&widget.display())
        .inspect_err(|e| tracing::warn!("drawing an emoji: {e}"))
        .ok()?;
    let texture = renderer.render_texture(&node, Some(&area));
    renderer.unrealize();
    Some(texture)
}

/// Ask for an emoji. `picked` gets it when one is chosen, with the dialog
/// it was chosen in, still open, to draw it by.
pub(super) fn pick(parent: &impl IsA<gtk::Widget>, picked: impl Fn(&adw::Dialog, &str) + 'static) {
    let all = Rc::new(load());
    let dialog = adw::Dialog::new();
    dialog.add_css_class("emoji-picker");
    dialog.set_title(&i18n("Choose Emoji"));
    dialog.set_content_width(420);
    dialog.set_content_height(460);
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some(&i18n("Search")));
    search.set_hexpand(true);
    search.set_margin_start(12);
    search.set_margin_end(12);
    search.set_margin_top(6);
    search.set_margin_bottom(6);
    let tabs = adw::ToggleGroup::new();
    tabs.add_css_class("flat");
    tabs.set_halign(gtk::Align::Center);
    tabs.set_margin_bottom(6);
    for (group, icon, name) in GROUPS {
        tabs.add(
            adw::Toggle::builder()
                .name(group.to_string())
                .icon_name(icon)
                .tooltip(i18n(name))
                .build(),
        );
    }
    tabs.set_active_name(Some("0"));

    let shown = gtk::StringList::new(&[]);
    let grid = gtk::GridView::new(
        Some(gtk::NoSelection::new(Some(shown.clone()))),
        Some(cells()),
    );
    grid.set_max_columns(8);
    grid.set_min_columns(6);
    grid.set_single_click_activate(true);
    grid.add_css_class("emoji-grid");
    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&grid)
        .build();
    let empty = adw::StatusPage::new();
    empty.set_icon_name(Some("system-search-symbolic"));
    empty.set_title(&i18n("No Results"));
    empty.add_css_class("compact");
    let stack = gtk::Stack::new();
    stack.add_named(&scroller, Some("grid"));
    stack.add_named(&empty, Some("empty"));

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&search);
    content.append(&tabs);
    content.append(&stack);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&content));
    dialog.set_child(Some(&view));

    // What the search finds in every group, or else the tab's group. Weak:
    // the handlers live on the widgets they would otherwise hold.
    let refill = Rc::new(glib::clone!(
        #[weak]
        tabs,
        #[weak]
        search,
        #[weak]
        stack,
        #[weak]
        scroller,
        move || {
            let needle = search.text().trim().to_lowercase();
            let group: u32 = tabs.active_name().and_then(|n| n.parse().ok()).unwrap_or(0);
            let items: Vec<&str> = all
                .iter()
                .filter(|e| {
                    if needle.is_empty() {
                        e.group == group
                    } else {
                        e.words.contains(&needle)
                    }
                })
                .map(|e| e.text.as_str())
                .collect();
            shown.splice(0, shown.n_items(), &items);
            scroller.vadjustment().set_value(0.0);
            tabs.set_sensitive(needle.is_empty());
            stack.set_visible_child_name(if items.is_empty() { "empty" } else { "grid" });
        }
    ));
    refill();
    let again = refill.clone();
    tabs.connect_active_name_notify(move |_| again());
    search.connect_search_changed(move |_| refill());

    grid.connect_activate(glib::clone!(
        #[weak]
        dialog,
        move |grid, position| {
            let text = grid
                .model()
                .and_then(|m| m.item(position))
                .and_downcast::<gtk::StringObject>()
                .map(|s| s.string());
            if let Some(text) = text {
                picked(&dialog, &text);
            }
            dialog.close();
        }
    ));
    dialog.connect_closed(|dialog| {
        let fonts = dialog.pango_context().font_map();
        // Once the dialog has faded out and its cells are gone.
        glib::timeout_add_local_once(Duration::from_millis(800), move || {
            release(fonts.as_ref());
        });
    });
    dialog.present(Some(parent));
    search.grab_focus();
}

/// The grid's cells. It makes them for the rows on screen and reuses them
/// as it scrolls, so a few dozen emoji are drawn, not the whole list.
fn cells() -> gtk::SignalListItemFactory {
    let drawn: RefCell<HashMap<String, gdk::Texture>> = RefCell::default();
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
            let image = gtk::Image::new();
            image.set_pixel_size(CELL);
            image.add_css_class("emoji-cell");
            item.set_child(Some(&image));
        }
    });
    factory.connect_bind(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let (Some(text), Some(image)) = (
            item.item()
                .and_downcast::<gtk::StringObject>()
                .map(|s| s.string()),
            item.child().and_downcast::<gtk::Image>(),
        ) else {
            return;
        };
        let mut drawn = drawn.borrow_mut();
        if !drawn.contains_key(text.as_str()) {
            let pixels = CELL * image.scale_factor();
            if let Some(texture) = draw(&image, &text, pixels, CELL_FILL, None) {
                drawn.insert(text.to_string(), texture);
            }
        }
        image.set_paintable(drawn.get(text.as_str()));
        image.update_property(&[gtk::accessible::Property::Label(&text)]);
    });
    factory
}

/// cairo keeps this many fonts nobody uses any more
/// (CAIRO_SCALED_FONT_MAX_HOLDOVERS is 256); passing more than that through
/// pushes the emoji fonts off the list, and they are freed.
const PUSH_THROUGH: usize = 300;

/// Let go of what drawing emoji left behind: Pango's font cache, cairo's
/// unused fonts with their glyph recordings, and the freed memory itself.
fn release(fonts: Option<&pango::FontMap>) {
    let started = std::time::Instant::now();
    // What it calls is in the libraries GTK has loaded, though not on every
    // platform: macOS has neither, and draws emoji without either.
    let loaded = libloading::os::unix::Library::this();
    if let Some(fonts) = fonts {
        clear_pango_cache(&loaded, fonts);
    }
    if let (Ok(face), Ok(options)) = (
        cairo::FontFace::toy_create(
            "sans-serif",
            cairo::FontSlant::Normal,
            cairo::FontWeight::Normal,
        ),
        cairo::FontOptions::new(),
    ) {
        let identity = cairo::Matrix::identity();
        for i in 0..PUSH_THROUGH {
            // A different size each time: cairo hands back the same font
            // for the same size, which would push nothing off.
            let size = 1.0 + i as f64 / 64.0;
            let matrix = cairo::Matrix::new(size, 0.0, 0.0, size, 0.0, 0.0);
            let _ = cairo::ScaledFont::new(&face, &matrix, &identity, &options);
        }
    }
    // SAFETY: glibc's malloc_trim, called with its own signature, only
    // hands free pages back to the system.
    unsafe {
        type Trim = unsafe extern "C" fn(usize) -> std::ffi::c_int;
        if let Ok(trim) = loaded.get::<Trim>(b"malloc_trim\0") {
            trim(0);
        }
    }
    tracing::debug!("emoji: fonts released in {:?}", started.elapsed());
}

/// `pango_fc_font_map_cache_clear` on the font map GTK draws with. It is in
/// libpangoft2, which GTK has loaded but Mote does not link.
fn clear_pango_cache(loaded: &libloading::os::unix::Library, fonts: &pango::FontMap) {
    use glib::translate::ToGlibPtr;
    type GetType = unsafe extern "C" fn() -> glib::ffi::GType;
    type CacheClear = unsafe extern "C" fn(*mut pango::ffi::PangoFontMap);
    // SAFETY: each function has the signature pango.h gives it, and the
    // second is only called on a font map that is a PangoFcFontMap.
    unsafe {
        let (Ok(get_type), Ok(clear)) = (
            loaded.get::<GetType>(b"pango_fc_font_map_get_type\0"),
            loaded.get::<CacheClear>(b"pango_fc_font_map_cache_clear\0"),
        ) else {
            return;
        };
        let fonts: *mut pango::ffi::PangoFontMap = fonts.to_glib_none().0;
        if glib::gobject_ffi::g_type_check_instance_is_a(fonts.cast(), get_type()) != 0 {
            clear(fonts);
        }
    }
}

// Not on macOS, where GTK only starts on the main thread, which tests don't
// run on.
#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use super::*;

    /// Every emoji's text can go to GTK: no NUL inside, none empty.
    #[test]
    fn texts_are_whole() {
        if gtk::init().is_err() {
            return; // No display: GTK's resources are not there to read.
        }
        let all = load();
        assert!(!all.is_empty(), "the emoji list loads");
        for emoji in &all {
            assert!(
                !emoji.text.is_empty() && !emoji.text.contains('\0'),
                "{:?}",
                emoji.words
            );
        }
    }
}
