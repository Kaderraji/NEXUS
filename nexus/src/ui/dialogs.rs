//! Native dialog for creating an application record.
//!
//! This dialog only writes metadata. It never launches a browser or loads a URL.

use std::rc::Rc;

use adw::prelude::*;

use crate::application::AppContext;
use crate::models::app::BrowserEngine;

pub fn add_application(
    parent: &adw::ApplicationWindow,
    context: Rc<AppContext>,
    on_created: impl Fn() + 'static,
) {
    let dialog = adw::Dialog::new();
    dialog.set_title("Add application");

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();

    let cancel = gtk::Button::with_label("Cancel");
    let create = gtk::Button::with_label("Add");
    create.add_css_class("suggested-action");
    header.pack_start(&cancel);
    header.pack_end(&create);
    toolbar.add_top_bar(&header);

    let form = gtk::Box::new(gtk::Orientation::Vertical, 8);
    form.set_margin_top(18);
    form.set_margin_bottom(18);
    form.set_margin_start(18);
    form.set_margin_end(18);

    let name_label = gtk::Label::new(Some("Name"));
    name_label.set_xalign(0.0);
    let name_entry = gtk::Entry::new();
    name_entry.set_placeholder_text(Some("WhatsApp"));
    name_entry.set_activates_default(true);

    let url_label = gtk::Label::new(Some("Address"));
    url_label.set_xalign(0.0);
    let url_entry = gtk::Entry::new();
    url_entry.set_placeholder_text(Some("https://web.whatsapp.com"));
    url_entry.set_input_purpose(gtk::InputPurpose::Url);

    let engine_label = gtk::Label::new(Some("Engine preference"));
    engine_label.set_xalign(0.0);
    let engines = gtk::DropDown::from_strings(&[
        "Automatic (not decided)",
        "WebKitGTK",
        "Chromium family",
    ]);
    engines.set_selected(0);

    let hint = gtk::Label::new(Some(
        "Stored as metadata only. No engine is launched in Phase 1.",
    ));
    hint.set_xalign(0.0);
    hint.set_wrap(true);
    hint.add_css_class("dim-label");

    let error_label = gtk::Label::new(None);
    error_label.set_xalign(0.0);
    error_label.set_wrap(true);
    error_label.add_css_class("error");
    error_label.set_visible(false);

    form.append(&name_label);
    form.append(&name_entry);
    form.append(&url_label);
    form.append(&url_entry);
    form.append(&engine_label);
    form.append(&engines);
    form.append(&hint);
    form.append(&error_label);

    toolbar.set_content(Some(&form));
    dialog.set_child(Some(&toolbar));

    {
        let dialog = dialog.clone();
        cancel.connect_clicked(move |_| {
            dialog.close();
        });
    }

    {
        let dialog = dialog.clone();
        let name_entry = name_entry.clone();
        let url_entry = url_entry.clone();
        let engines = engines.clone();
        let error_label = error_label.clone();
        let context = Rc::clone(&context);
        let on_created = Rc::new(on_created);
        create.connect_clicked(move |_| {
            let engine = BrowserEngine::ALL
                .get(engines.selected() as usize)
                .copied()
                .unwrap_or(BrowserEngine::Auto);

            let result = context.registry.borrow_mut().create_app(
                name_entry.text().as_str(),
                url_entry.text().as_str(),
                engine,
            );

            match result {
                Ok(app) => {
                    tracing::info!(app_id = %app.id, name = %app.name, "application added");
                    dialog.close();
                    on_created();
                }
                Err(error) => {
                    tracing::warn!(%error, "application creation rejected");
                    error_label.set_text(&error.to_string());
                    error_label.set_visible(true);
                }
            }
        });
    }

    dialog.present(Some(parent));
}
