//! Empty state shown when no application matches the current view.

use adw::prelude::*;

pub fn build(on_add: impl Fn() + 'static) -> adw::StatusPage {
    let page = adw::StatusPage::new();
    page.set_icon_name(Some("system-users-symbolic"));
    page.set_title("No applications yet");
    page.set_description(Some(
        "Add a web application to keep it in one place. Phase 1 stores the entry \
         and opens a native placeholder window.",
    ));

    let add = gtk::Button::with_label("Add Application");
    add.add_css_class("suggested-action");
    add.add_css_class("pill");
    add.set_halign(gtk::Align::Center);
    add.connect_clicked(move |_| on_add());
    page.set_child(Some(&add));

    page
}

/// Reuses the same page to report a database failure instead of showing a
/// misleading "no applications" message.
pub fn show_error(page: &adw::StatusPage, message: &str) {
    page.set_icon_name(Some("dialog-warning-symbolic"));
    page.set_title("Could not load applications");
    page.set_description(Some(message));
    page.set_child(None::<&gtk::Widget>);
}
