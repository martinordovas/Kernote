//! Settings: synchronization, server URL, appearance, language, and developer stats.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use chrono::Local;
use gtk::prelude::*;
use kernote_core::{AccentColor, ThemePreference};
use kernote_desktop_core::{ClientSnapshot, SyncStatus};
use libadwaita as adw;
use tokio::sync::oneshot;

use super::dialogs::present_auth_dialog;
use super::util::{
    accent_label, format_compact_datetime, label, page_heading, send_command, theme_label,
};
use crate::service::{await_reply, Command};

pub struct SettingsPage {
    pub root: gtk::ScrolledWindow,
    state: Rc<RefCell<ClientSnapshot>>,
    window: adw::ApplicationWindow,
    sender: async_channel::Sender<Command>,
    sync_status_box: gtk::Box,
    server_entry: gtk::Entry,
    server_apply: gtk::Button,
    server_status: gtk::Label,
    theme_buttons: Vec<(ThemePreference, gtk::ToggleButton)>,
    accent_buttons: Vec<(AccentColor, gtk::Button)>,
    accent_label_value: gtk::Label,
    stat_items: gtk::Label,
    stat_labels: gtk::Label,
    stat_rules: gtk::Label,
    stat_notifications: gtk::Label,
    storage_label: gtk::Label,
    backup_status: gtk::Label,
}

fn settings_section(title: &str) -> (gtk::Box, gtk::Box) {
    let section = gtk::Box::new(gtk::Orientation::Vertical, 10);
    section.add_css_class("settings-row");
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    header.append(&label(title, "section-title"));
    section.append(&header);
    (section, header)
}

impl SettingsPage {
    pub fn new(window: &adw::ApplicationWindow, sender: &async_channel::Sender<Command>) -> Self {
        let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
        content.set_margin_top(20);
        content.set_margin_bottom(24);
        content.set_margin_start(18);
        content.set_margin_end(18);
        content.append(&page_heading("Settings", None));

        // Synchronization card.
        let sync_section = gtk::Box::new(gtk::Orientation::Vertical, 10);
        sync_section.add_css_class("settings-row");
        let sync_status_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
        sync_section.append(&sync_status_box);

        let server_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let server_entry = gtk::Entry::new();
        server_entry.set_hexpand(true);
        server_entry.set_placeholder_text(Some("http://127.0.0.1:8787"));
        let server_apply = gtk::Button::with_label("Apply");
        server_apply.add_css_class("pill");
        server_row.append(&server_entry);
        server_row.append(&server_apply);
        let server_block = gtk::Box::new(gtk::Orientation::Vertical, 4);
        server_block.append(&label("Kernote server URL", "hint-text"));
        server_block.append(&server_row);
        let server_status = gtk::Label::new(None);
        server_status.add_css_class("hint-text");
        server_status.set_xalign(0.0);
        server_status.set_wrap(true);
        server_block.append(&server_status);
        sync_section.append(&server_block);
        content.append(&sync_section);

        // Appearance card.
        let (appearance_section, appearance_header) = settings_section("Appearance");
        let appearance_icon = gtk::Image::from_icon_name("applications-graphics-symbolic");
        appearance_icon.set_pixel_size(18);
        appearance_header.prepend(&appearance_icon);

        appearance_section.append(&label("Theme", "hint-text"));
        let theme_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        theme_box.add_css_class("linked");
        theme_box.set_homogeneous(true);
        let mut theme_buttons = Vec::new();
        let mut first: Option<gtk::ToggleButton> = None;
        for (preference, text) in [
            (ThemePreference::System, "System"),
            (ThemePreference::Light, "Light"),
            (ThemePreference::Dark, "Dark"),
        ] {
            let button = gtk::ToggleButton::with_label(text);
            if let Some(first) = &first {
                button.set_group(Some(first));
            } else {
                first = Some(button.clone());
            }
            theme_box.append(&button);
            theme_buttons.push((preference, button));
        }
        appearance_section.append(&theme_box);

        let accent_header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let accent_title = label("Accent color", "hint-text");
        accent_title.set_hexpand(true);
        let accent_label_value = label("Emerald", "hint-text");
        accent_header.append(&accent_title);
        accent_header.append(&accent_label_value);
        appearance_section.append(&accent_header);
        let accent_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        accent_box.set_halign(gtk::Align::Start);
        let mut accent_buttons = Vec::new();
        for (accent, css) in [
            (AccentColor::Emerald, "accent-emerald"),
            (AccentColor::Blue, "accent-blue"),
            (AccentColor::Violet, "accent-violet"),
            (AccentColor::Rose, "accent-rose"),
            (AccentColor::Amber, "accent-amber"),
        ] {
            let button = gtk::Button::new();
            button.add_css_class("accent-swatch");
            button.add_css_class(css);
            button.set_size_request(34, 34);
            button.set_tooltip_text(Some(accent_label(accent)));
            accent_box.append(&button);
            accent_buttons.push((accent, button));
        }
        appearance_section.append(&accent_box);
        content.append(&appearance_section);

        // Language card.
        let (language_section, language_header) = settings_section("Language");
        let language_icon = gtk::Image::from_icon_name("preferences-desktop-locale-symbolic");
        language_icon.set_pixel_size(18);
        language_header.prepend(&language_icon);
        let language_spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        language_spacer.set_hexpand(true);
        language_header.append(&language_spacer);
        language_header.append(&label("English", "badge"));
        content.append(&language_section);

        // Developer tools expander.
        let developer = gtk::Expander::new(Some("Developer tools"));
        let dev_content = gtk::Box::new(gtk::Orientation::Vertical, 10);
        dev_content.set_margin_top(10);
        let stats_grid = gtk::Grid::new();
        stats_grid.set_column_spacing(10);
        stats_grid.set_row_spacing(8);
        let stat_items = gtk::Label::new(Some("0"));
        let stat_labels = gtk::Label::new(Some("0"));
        let stat_rules = gtk::Label::new(Some("0"));
        let stat_notifications = gtk::Label::new(Some("0"));
        for (col, (title, value_label)) in [
            ("Notes & tasks", &stat_items),
            ("Labels", &stat_labels),
            ("Rules", &stat_rules),
            ("Notifications", &stat_notifications),
        ]
        .into_iter()
        .enumerate()
        {
            let stat = gtk::Box::new(gtk::Orientation::Vertical, 2);
            stat.add_css_class("subtle-box");
            stat.set_hexpand(true);
            stat.append(&label(title, "stat-label"));
            value_label.add_css_class("stat-value");
            value_label.set_xalign(0.0);
            stat.append(value_label);
            stats_grid.attach(&stat, col as i32, 0, 1, 1);
        }
        dev_content.append(&stats_grid);
        let storage_label = label("Saved locally in SQLite.", "hint-text");
        storage_label.set_wrap(true);
        dev_content.append(&storage_label);
        let backup_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let backup_button = gtk::Button::with_label("Export local backup");
        backup_button.add_css_class("pill");
        let backup_status = gtk::Label::new(None);
        backup_status.add_css_class("hint-text");
        backup_row.append(&backup_button);
        backup_row.append(&backup_status);
        dev_content.append(&backup_row);
        developer.set_child(Some(&dev_content));
        let dev_section = gtk::Box::new(gtk::Orientation::Vertical, 0);
        dev_section.add_css_class("settings-row");
        dev_section.append(&developer);
        content.append(&dev_section);

        let version_label = label(
            &format!("Kernote · Version {}", env!("CARGO_PKG_VERSION")),
            "hint-text",
        );
        content.append(&version_label);

        let clamp = adw::Clamp::new();
        clamp.set_maximum_size(820);
        clamp.set_child(Some(&content));
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.set_child(Some(&clamp));

        let page = Self {
            root: scroll,
            state: Rc::new(RefCell::new(ClientSnapshot::default())),
            window: window.clone(),
            sender: sender.clone(),
            sync_status_box,
            server_entry,
            server_apply,
            server_status,
            theme_buttons,
            accent_buttons,
            accent_label_value,
            stat_items,
            stat_labels,
            stat_rules,
            stat_notifications,
            storage_label,
            backup_status,
        };

        // Theme buttons.
        for (preference, button) in &page.theme_buttons {
            let page_sender = sender.clone();
            let state = page.state.clone();
            let preference = *preference;
            button.connect_toggled(move |button| {
                if !button.is_active() {
                    return;
                }
                let snapshot = state.borrow();
                let current_theme = snapshot
                    .settings
                    .as_ref()
                    .map(|settings| settings.theme)
                    .unwrap_or(snapshot.local_theme);
                let current_accent = snapshot
                    .settings
                    .as_ref()
                    .map(|settings| settings.accent)
                    .unwrap_or(snapshot.local_accent);
                if current_theme != preference {
                    send_command(
                        &page_sender,
                        Command::SetSettings {
                            theme: preference,
                            accent: current_accent,
                        },
                    );
                }
            });
        }

        // Accent buttons.
        for (accent, button) in &page.accent_buttons {
            let page_sender = sender.clone();
            let state = page.state.clone();
            let accent = *accent;
            button.connect_clicked(move |_| {
                let snapshot = state.borrow();
                let current_theme = snapshot
                    .settings
                    .as_ref()
                    .map(|settings| settings.theme)
                    .unwrap_or(snapshot.local_theme);
                send_command(
                    &page_sender,
                    Command::SetSettings {
                        theme: current_theme,
                        accent,
                    },
                );
            });
        }

        // Server URL apply.
        {
            let page_sender = sender.clone();
            let entry = page.server_entry.clone();
            let status = page.server_status.clone();
            let button = page.server_apply.clone();
            page.server_apply.connect_clicked(move |_| {
                let url = entry.text().trim().to_owned();
                button.set_sensitive(false);
                button.set_label("Applying…");
                status.remove_css_class("hint-text");
                status.add_css_class("hint-text");
                status.set_text("");
                let sender = page_sender.clone();
                let entry = entry.clone();
                let status = status.clone();
                let button = button.clone();
                gtk::glib::MainContext::default().spawn_local(async move {
                    let (reply_tx, reply_rx) = oneshot::channel();
                    send_command(
                        &sender,
                        Command::SetServerUrl {
                            url,
                            reply: reply_tx,
                        },
                    );
                    match await_reply(reply_rx).await {
                        Ok(()) => {
                            status.set_text("Server URL saved.");
                            let _ = entry;
                        }
                        Err(message) => {
                            status.remove_css_class("hint-text");
                            status.add_css_class("error-box");
                            status.set_text(&message);
                        }
                    }
                    button.set_sensitive(true);
                    button.set_label("Apply");
                });
            });
        }

        // Export backup.
        {
            let state = page.state.clone();
            let status = page.backup_status.clone();
            page.backup_button_connect(&backup_button, state, status);
        }

        page
    }

    fn backup_button_connect(
        &self,
        button: &gtk::Button,
        state: Rc<RefCell<ClientSnapshot>>,
        status: gtk::Label,
    ) {
        button.connect_clicked(move |_| {
            let snapshot = state.borrow().clone();
            let payload = serde_json::json!({
                "exported_at": chrono::Utc::now().to_rfc3339(),
                "items": snapshot.items,
                "rules": snapshot.rules,
                "notifications": snapshot.notifications,
            });
            let filename = format!("kernote-backup-{}.json", Local::now().format("%Y-%m-%d"));
            let path = std::env::var_os("HOME")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| std::path::PathBuf::from("."))
                .join(filename);
            match serde_json::to_string_pretty(&payload)
                .map_err(|error| error.to_string())
                .and_then(|text| std::fs::write(&path, text).map_err(|error| error.to_string()))
            {
                Ok(()) => status.set_text(&format!("Saved to {}", path.display())),
                Err(error) => status.set_text(&format!("Export failed: {error}")),
            }
        });
    }

    pub fn refresh(&self, snapshot: &ClientSnapshot) {
        *self.state.borrow_mut() = snapshot.clone();

        // Sync status section.
        while let Some(child) = self.sync_status_box.first_child() {
            self.sync_status_box.remove(&child);
        }
        if snapshot.authenticated {
            let title = label("Synchronization", "section-title");
            self.sync_status_box.append(&title);
            let detail_text = sync_detail(snapshot);
            let detail = label(&detail_text, "hint-text");
            detail.set_wrap(true);
            self.sync_status_box.append(&detail);
            let status_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let status_prefix = label("Status", "hint-text");
            let status_text = label(&sync_status_label(snapshot), "note-body");
            if snapshot.sync_status == SyncStatus::Error {
                status_text.add_css_class("error-text");
            }
            status_row.append(&status_prefix);
            status_row.append(&status_text);
            self.sync_status_box.append(&status_row);
            let sync_now = gtk::Button::with_label("Sync now");
            sync_now.add_css_class("suggested-action");
            sync_now.set_halign(gtk::Align::Start);
            sync_now.set_sensitive(snapshot.sync_status != SyncStatus::Syncing);
            let sender = self.sender.clone();
            sync_now.connect_clicked(move |_| send_command(&sender, Command::SyncNow));
            self.sync_status_box.append(&sync_now);
        } else {
            let title = label("Synchronization", "section-title");
            self.sync_status_box.append(&title);
            let detail = label(
                "Sign in to sync your notes and rules with your account.",
                "hint-text",
            );
            detail.set_wrap(true);
            self.sync_status_box.append(&detail);
            if let Some(email) = snapshot.pending_reauth_email.as_deref() {
                let notice = label(
                    &format!(
                        "Your session expired. Sign in again as {email} to resume syncing. Your local changes are saved."
                    ),
                    "info-box",
                );
                notice.set_wrap(true);
                self.sync_status_box.append(&notice);
            }
            let sign_in = gtk::Button::with_label("Sign in");
            sign_in.add_css_class("suggested-action");
            sign_in.set_halign(gtk::Align::Start);
            let window = self.window.clone();
            let sender = self.sender.clone();
            let snapshot = snapshot.clone();
            sign_in.connect_clicked(move |_| present_auth_dialog(&window, &sender, &snapshot));
            self.sync_status_box.append(&sign_in);
        }

        if !self.server_entry.has_focus() {
            self.server_entry.set_text(&snapshot.server_url);
        }

        let effective_theme = snapshot
            .settings
            .as_ref()
            .map(|settings| settings.theme)
            .unwrap_or(snapshot.local_theme);
        let effective_accent = snapshot
            .settings
            .as_ref()
            .map(|settings| settings.accent)
            .unwrap_or(snapshot.local_accent);
        for (preference, button) in &self.theme_buttons {
            button.set_active(*preference == effective_theme);
        }
        for (accent, button) in &self.accent_buttons {
            if *accent == effective_accent {
                button.add_css_class("accent-selected");
            } else {
                button.remove_css_class("accent-selected");
            }
        }
        self.accent_label_value
            .set_text(accent_label(effective_accent));
        let _ = theme_label;

        let labels_count: usize = snapshot
            .items
            .iter()
            .filter(|item| !item.archived)
            .flat_map(|item| {
                item.labels
                    .iter()
                    .map(|label_name| label_name.to_lowercase())
            })
            .collect::<BTreeSet<_>>()
            .len();
        self.stat_items.set_text(&snapshot.items.len().to_string());
        self.stat_labels.set_text(&labels_count.to_string());
        self.stat_rules.set_text(&snapshot.rules.len().to_string());
        self.stat_notifications
            .set_text(&snapshot.notifications.len().to_string());
        if snapshot.persistence_path.is_empty() {
            self.storage_label.set_text("Saved locally in SQLite.");
        } else {
            self.storage_label.set_text(&format!(
                "Saved locally in SQLite: {}",
                snapshot.persistence_path
            ));
        }
    }
}

fn sync_status_label(snapshot: &ClientSnapshot) -> String {
    let pending = snapshot.pending_count;
    if !snapshot.online || snapshot.sync_status == SyncStatus::Offline {
        return if pending > 0 {
            format!("Offline · {pending} pending")
        } else {
            "Offline".into()
        };
    }
    match snapshot.sync_status {
        SyncStatus::Syncing => "Syncing…".into(),
        SyncStatus::Error => {
            if pending > 0 {
                format!("Sync failed · {pending} pending")
            } else {
                "Sync failed".into()
            }
        }
        _ => {
            if pending > 0 {
                format!("{pending} pending")
            } else if snapshot.last_synced_at.is_some() {
                "Synced".into()
            } else {
                "Not synced yet".into()
            }
        }
    }
}

fn sync_detail(snapshot: &ClientSnapshot) -> String {
    if snapshot.sync_status == SyncStatus::Error {
        if let Some(error) = &snapshot.sync_error {
            return format!("{}: {error}", sync_status_label(snapshot));
        }
    }
    match snapshot.last_synced_at {
        Some(last) => format!("Last synced {}", format_compact_datetime(Some(last))),
        None => "Not synced yet".into(),
    }
}
