//! Settings window: startup intent, theme and logging level.
//!
//! Everything here is stored locally in `settings.toml`. Startup restoration is
//! recorded intent only; nothing reopens applications in Phase 1.

use std::rc::Rc;

use adw::prelude::*;

use crate::application::AppContext;
use crate::config::settings::{StartupBehavior, ThemePreference};

pub fn present(parent: &adw::ApplicationWindow, context: Rc<AppContext>) {
    let dialog = adw::PreferencesDialog::new();
    dialog.set_title("Settings");

    let page = adw::PreferencesPage::new();

    // Startup
    let startup_group = adw::PreferencesGroup::new();
    startup_group.set_title("Startup");

    let restore = adw::SwitchRow::new();
    restore.set_title("Reopen keep-alive applications");
    restore.set_subtitle(
        "Recorded only. Phase 1 does not reopen applications or run a lifecycle scheduler.",
    );
    restore.set_active(
        context.settings.borrow().startup == StartupBehavior::ReopenKeepAlive,
    );
    {
        let context = Rc::clone(&context);
        restore.connect_active_notify(move |row| {
            context.settings.borrow_mut().startup = if row.is_active() {
                StartupBehavior::ReopenKeepAlive
            } else {
                StartupBehavior::Nothing
            };
            if let Err(error) = context.save_settings() {
                tracing::error!(%error, "cannot save startup preference");
            }
        });
    }
    startup_group.add(&restore);
    page.add(&startup_group);

    // Appearance
    let appearance_group = adw::PreferencesGroup::new();
    appearance_group.set_title("Appearance");

    let theme = adw::ComboRow::new();
    theme.set_title("Theme");
    theme.set_model(Some(&gtk::StringList::new(&[
        "Follow system",
        "Light",
        "Dark",
    ])));
    theme.set_selected(match context.settings.borrow().theme {
        ThemePreference::System => 0,
        ThemePreference::Light => 1,
        ThemePreference::Dark => 2,
    });
    {
        let context = Rc::clone(&context);
        theme.connect_selected_notify(move |row| {
            context.settings.borrow_mut().theme = match row.selected() {
                1 => ThemePreference::Light,
                2 => ThemePreference::Dark,
                _ => ThemePreference::System,
            };
            if let Err(error) = context.save_settings() {
                tracing::error!(%error, "cannot save theme preference");
            }
        });
    }
    appearance_group.add(&theme);
    page.add(&appearance_group);

    // Logging
    let logging_group = adw::PreferencesGroup::new();
    logging_group.set_title("Logging");

    let level = adw::ComboRow::new();
    level.set_title("Log level");
    level.set_subtitle("Applies at next start. RUST_LOG overrides this value.");
    level.set_model(Some(&gtk::StringList::new(&["info", "debug", "warn"])));
    level.set_selected(match context.settings.borrow().log_level.as_str() {
        "debug" => 1,
        "warn" => 2,
        _ => 0,
    });
    {
        let context = Rc::clone(&context);
        level.connect_selected_notify(move |row| {
            let value = match row.selected() {
                1 => "debug",
                2 => "warn",
                _ => "info",
            };
            context.settings.borrow_mut().log_level = value.to_string();
            if let Err(error) = context.save_settings() {
                tracing::error!(%error, "cannot save log level");
            }
        });
    }

    let log_path = adw::ActionRow::new();
    log_path.set_title("Log file");
    log_path.set_subtitle(&context.paths.log_file().to_string_lossy());
    log_path.set_subtitle_selectable(true);

    logging_group.add(&level);
    logging_group.add(&log_path);
    page.add(&logging_group);

    dialog.add(&page);
    dialog.present(Some(parent));
}
