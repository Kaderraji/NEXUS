//! Main window: search, application list and entry points.

use std::rc::Rc;

use adw::prelude::*;

use crate::application::AppContext;
use crate::core::lifecycle::AppState;
use crate::ui::components::{app_list, empty_state};
use crate::ui::{dialogs, settings};

struct Dashboard {
    window: adw::ApplicationWindow,
    context: Rc<AppContext>,
    search: gtk::SearchEntry,
    list: gtk::ListBox,
    stack: gtk::Stack,
    empty: adw::StatusPage,
}

impl Dashboard {
    /// Re-reads the database and rebuilds the rows for the current filter.
    fn reload(self: &Rc<Self>) {
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }

        let query = self.search.text().to_lowercase();
        let apps = match self.context.registry.borrow().list_apps() {
            Ok(apps) => apps,
            Err(error) => {
                tracing::error!(%error, "cannot list applications");
                self.empty
                    .set_description(Some(&format!("Database error: {error}")));
                self.stack.set_visible_child_name("empty");
                return;
            }
        };

        let mut shown = 0usize;
        for app in apps {
            let matches = query.is_empty()
                || app.name.to_lowercase().contains(&query)
                || app.url.to_lowercase().contains(&query);
            if !matches {
                continue;
            }

            let state = self
                .context
                .registry
                .borrow()
                .state(app.id)
                .unwrap_or(AppState::Error);
            let context = Rc::clone(&self.context);
            let config = app.clone();
            let on_open = move || {
                crate::ui::launch::open(&config, Rc::clone(&context));
            };

            let delete_context = Rc::clone(&self.context);
            let delete_app = app.clone();
            let delete_parent = self.window.clone();
            let on_delete = move || {
                dialogs::confirm_delete(
                    &delete_parent,
                    &delete_app.name,
                    Rc::clone(&delete_context),
                    delete_app.id,
                    || {},
                );
            };

            self.list
                .append(&app_list::row(&app, state, on_open, on_delete));
            shown += 1;
        }

        if shown == 0 {
            self.empty.set_title("No applications yet");
            self.empty.set_icon_name(Some("system-users-symbolic"));
            self.empty.set_description(Some(if query.is_empty() {
                "Add a web application to keep it in one place. Phase 1 stores \
                 the entry and opens a native placeholder window."
            } else {
                "No application matches this search."
            }));
            self.stack.set_visible_child_name("empty");
        } else {
            self.stack.set_visible_child_name("list");
        }
    }
}

pub fn build(app: &adw::Application, context: Rc<AppContext>) -> adw::ApplicationWindow {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .default_width(960)
        .default_height(640)
        .build();
    window.set_title(Some("NEXUS"));

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();

    let title = gtk::Label::new(Some("NEXUS"));
    title.add_css_class("title-3");
    header.set_title_widget(Some(&title));

    let add_button = gtk::Button::from_icon_name("list-add-symbolic");
    add_button.add_css_class("flat");
    add_button.set_tooltip_text(Some("Add application"));

    let settings_button = gtk::Button::from_icon_name("emblem-system-symbolic");
    settings_button.add_css_class("flat");
    settings_button.set_tooltip_text(Some("Settings"));

    header.pack_end(&add_button);
    header.pack_end(&settings_button);
    toolbar.add_top_bar(&header);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.set_margin_top(10);
    content.set_margin_bottom(10);
    content.set_margin_start(10);
    content.set_margin_end(10);

    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some("Search applications"));
    search.set_hexpand(true);
    content.append(&search);

    let stack = gtk::Stack::new();
    stack.set_vexpand(true);

    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("boxed-list");
    list.set_valign(gtk::Align::Start);

    let scroller = gtk::ScrolledWindow::new();
    scroller.set_vexpand(true);
    scroller.set_child(Some(&list));

    let empty = empty_state::build(|| {});
    stack.add_named(&scroller, Some("list"));
    stack.add_named(&empty, Some("empty"));
    stack.set_visible_child_name("empty");

    content.append(&stack);
    toolbar.set_content(Some(&content));
    window.set_content(Some(&toolbar));

    let dashboard = Rc::new(Dashboard {
        window: window.clone(),
        context: Rc::clone(&context),
        search: search.clone(),
        list,
        stack,
        empty,
    });

    {
        let dashboard = Rc::clone(&dashboard);
        add_button.connect_clicked(move |_| open_add_dialog(&dashboard));
    }

    {
        let dashboard = Rc::clone(&dashboard);
        settings_button.connect_clicked(move |_| {
            settings::present(&dashboard.window, Rc::clone(&dashboard.context));
        });
    }

    {
        let dashboard = Rc::clone(&dashboard);
        search.connect_search_changed(move |_| dashboard.reload());
    }

    {
        // The empty state's button and the header button do the same thing.
        let add_dashboard = Rc::clone(&dashboard);
        let add = gtk::Button::with_label("Add Application");
        add.connect_clicked(move |_| open_add_dialog(&add_dashboard));
        dashboard.empty.set_child(Some(&add));
    }

    {
        // Other windows ask for a refresh through this action. Registering it
        // on the window keeps the callback with the widget it belongs to, so
        // the context only needs a weak handle to the dashboard.
        let refresh = gtk::gio::SimpleAction::new("refresh", None);
        let refresh_dashboard = Rc::clone(&dashboard);
        refresh.connect_activate(move |_, _| refresh_dashboard.reload());
        dashboard.window.add_action(&refresh);
        *dashboard.context.dashboard.borrow_mut() = Some(dashboard.window.downgrade());
    }

    dashboard.reload();
    window
}

fn open_add_dialog(dashboard: &Rc<Dashboard>) {
    let refresh_dashboard = Rc::clone(dashboard);
    dialogs::add_application(
        &dashboard.window,
        Rc::clone(&dashboard.context),
        move || refresh_dashboard.reload(),
    );
}
