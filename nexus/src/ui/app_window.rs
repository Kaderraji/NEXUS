//! Native placeholder window for one application.
//!
//! It deliberately contains no web view: browser integration is out of scope
//! for Phase 1 and must not be simulated.

use std::rc::Rc;

use adw::prelude::*;

use crate::application::AppContext;
use crate::core::lifecycle::AppState;
use crate::models::app::AppConfig;

pub fn build(
    config: &AppConfig,
    state: AppState,
    context: Rc<AppContext>,
) -> adw::ApplicationWindow {
    let window = adw::ApplicationWindow::builder()
        .default_width(720)
        .default_height(620)
        .build();
    window.set_title(Some(&config.name));

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(
        &adw::WindowTitle::new(&config.name, config.engine.label()),
    ));

    let delete = gtk::Button::from_icon_name("user-trash-symbolic");
    delete.add_css_class("flat");
    delete.set_tooltip_text(Some("Delete application"));
    header.pack_end(&delete);
    toolbar.add_top_bar(&header);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 18);
    content.set_margin_top(24);
    content.set_margin_bottom(24);
    content.set_margin_start(24);
    content.set_margin_end(24);

    let status = adw::StatusPage::new();
    // Without this the details list takes the space and the status text is
    // clipped when the window is short.
    status.set_vexpand(true);
    status.set_icon_name(Some("web-browser-symbolic"));
    status.set_title(&config.name);
    status.set_description(Some(
        "Browser integration is not implemented. This window is a native \
         placeholder: no website is loaded and no engine is launched.",
    ));

    let details = gtk::ListBox::new();
    details.set_selection_mode(gtk::SelectionMode::None);
    details.add_css_class("boxed-list");

    let rows = [
        ("Address", config.url.clone()),
        ("Engine preference", config.engine.label().to_string()),
        ("Lifecycle state", state.label().to_string()),
        ("Profile", config.profile_id.to_string()),
    ];
    for (title, value) in rows {
        let row = adw::ActionRow::new();
        row.set_title(title);
        row.set_subtitle(&value);
        row.set_subtitle_selectable(true);
        details.append(&row);
    }

    content.append(&status);
    content.append(&details);
    toolbar.set_content(Some(&content));
    window.set_content(Some(&toolbar));

    {
        let context = Rc::clone(&context);
        let window = window.clone();
        let app_id = config.id;
        let name = config.name.clone();
        delete.connect_clicked(move |_| {
            confirm_delete(&window, &context, app_id, &name);
        });
    }

    window
}

// libadwaita 1.6 deprecates `MessageDialog` in favour of `AlertDialog`, whose
// confirmation path is callback-based (`choose`). Phase 1 stays synchronous, so
// the deprecated-but-functional dialog is used deliberately.
#[allow(deprecated)]
fn confirm_delete(
    parent: &adw::ApplicationWindow,
    context: &Rc<AppContext>,
    app_id: uuid::Uuid,
    name: &str,
) {
    let dialog = adw::MessageDialog::new(
        Some(parent),
        Some("Delete application?"),
        Some(&format!(
            "“{name}” will be removed from NEXUS. Its preference row and \
             lifecycle history are deleted; the engine profile metadata is kept."
        )),
    );
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("delete", "Delete");
    dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    let context = Rc::clone(context);
    let parent = parent.clone();
    dialog.connect_response(None, move |dialog: &adw::MessageDialog, response: &str| {
        if response == "delete" {
            match context.registry.borrow_mut().delete_app(app_id) {
                Ok(true) => {
                    tracing::info!(%app_id, "application deleted from window");
                    if let Some(refresh) = context.refresh_dashboard.borrow().clone() {
                        refresh();
                    }
                    parent.close();
                }
                Ok(false) => tracing::warn!(%app_id, "delete affected no rows"),
                Err(error) => {
                    tracing::error!(%error, %app_id, "application delete failed");
                }
            }
        }
        dialog.close();
    });

    dialog.present();
}
