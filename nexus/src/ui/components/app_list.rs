//! One row in the dashboard application list.

use adw::prelude::*;

use crate::core::lifecycle::AppState;
use crate::models::app::AppConfig;

/// Builds a row with the application's name, URL, engine and lifecycle state.
/// The row itself is not clickable; the explicit button keeps keyboard order
/// predictable.
pub fn row(app: &AppConfig, state: AppState, on_open: impl Fn() + 'static) -> gtk::ListBoxRow {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    content.set_margin_top(10);
    content.set_margin_bottom(10);
    content.set_margin_start(12);
    content.set_margin_end(12);

    let labels = gtk::Box::new(gtk::Orientation::Vertical, 2);
    labels.set_hexpand(true);

    let name = gtk::Label::new(Some(&app.name));
    name.set_xalign(0.0);
    name.add_css_class("heading");

    let url = gtk::Label::new(Some(&app.url));
    url.set_xalign(0.0);
    url.set_ellipsize(gtk::pango::EllipsizeMode::End);
    url.set_max_width_chars(64);
    url.add_css_class("dim-label");

    labels.append(&name);
    labels.append(&url);

    let engine = gtk::Label::new(Some(app.engine.label()));
    engine.add_css_class("dim-label");
    engine.set_tooltip_text(Some(
        "Stored engine preference; no engine is launched in Phase 1",
    ));

    let lifecycle = gtk::Label::new(Some(state.label()));
    lifecycle.add_css_class("dim-label");
    lifecycle.set_tooltip_text(Some("Lifecycle state recorded in the database"));

    let open = gtk::Button::with_label("Open");
    open.add_css_class("flat");
    open.set_tooltip_text(Some("Open the application window"));
    open.connect_clicked(move |_| on_open());

    content.append(&labels);
    content.append(&engine);
    content.append(&lifecycle);
    content.append(&open);

    let row = gtk::ListBoxRow::new();
    row.set_child(Some(&content));
    row.set_activatable(false);
    row
}
