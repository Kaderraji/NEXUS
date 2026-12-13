//! Native dialogs: creating an application record, and deleting one.

use std::rc::Rc;

use adw::prelude::*;
use uuid::Uuid;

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
    let engines =
        gtk::DropDown::from_strings(&["Automatic (not decided)", "WebKitGTK", "Chromium family"]);
    engines.set_selected(0);

    let hint = gtk::Label::new(Some(
        "WebKitGTK runs inside NEXUS. The Chromium family opens Google Chrome or Brave \
         in its own window, with a profile of its own.",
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

/// Confirms deleting an application.
///
/// Deletion removes the application row, its preferences and its lifecycle
/// history. It never deletes the profile directory and never stops a running
/// browser: an external Chromium window stays open, and its data stays on disk.
pub fn confirm_delete(
    parent: &adw::ApplicationWindow,
    name: &str,
    context: Rc<AppContext>,
    app_id: Uuid,
    on_deleted: impl Fn() + 'static,
) {
    let dialog = adw::AlertDialog::new(
        Some("Delete application?"),
        Some(&format!(
            "“{name}” will be removed from NEXUS. Its preference row and lifecycle \
             history are deleted; its profile directory and website data are kept."
        )),
    );
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("delete", "Delete");
    dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    dialog.connect_response(None, move |_: &adw::AlertDialog, response: &str| {
        if response != "delete" {
            return;
        }
        // The refresh below re-reads the registry through the dashboard, so
        // the mutable borrow must end before it. Bind the result first.
        let result = context.registry.borrow_mut().delete_app(app_id);
        match result {
            Ok(true) => {
                tracing::info!(%app_id, "application deleted");
                context.refresh_dashboard();
                on_deleted();
            }
            Ok(false) => tracing::warn!(%app_id, "delete affected no rows"),
            Err(error) => tracing::error!(%error, %app_id, "application delete failed"),
        }
    });

    dialog.present(Some(parent));
}
