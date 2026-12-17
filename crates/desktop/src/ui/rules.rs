//! Automation rules management page.

use std::cell::RefCell;

use adw::prelude::*;
use gtk::prelude::*;
use kernote_core::Rule;
use kernote_desktop_core::ClientSnapshot;
use libadwaita as adw;

use super::dialogs::present_rule_editor;
use super::util::{label, page_heading, rule_config_summary, send_command};
use crate::service::Command;

pub struct RulesPage {
    pub root: gtk::ScrolledWindow,
    window: adw::ApplicationWindow,
    sender: async_channel::Sender<Command>,
    content: gtk::Box,
    last_rules: RefCell<Option<Vec<Rule>>>,
}

impl RulesPage {
    pub fn new(window: &adw::ApplicationWindow, sender: &async_channel::Sender<Command>) -> Self {
        let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
        content.set_margin_top(20);
        content.set_margin_bottom(24);
        content.set_margin_start(18);
        content.set_margin_end(18);
        let clamp = adw::Clamp::new();
        clamp.set_maximum_size(780);
        clamp.set_child(Some(&content));
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.set_child(Some(&clamp));
        Self {
            root: scroll,
            window: window.clone(),
            sender: sender.clone(),
            content,
            last_rules: RefCell::new(None),
        }
    }

    pub fn refresh(&self, snapshot: &ClientSnapshot) {
        if self.last_rules.borrow().as_ref() == Some(&snapshot.rules) {
            return;
        }
        *self.last_rules.borrow_mut() = Some(snapshot.rules.clone());
        while let Some(child) = self.content.first_child() {
            self.content.remove(&child);
        }
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let heading = page_heading(
            "Automation rules",
            Some("Automate routine notes and reminders."),
        );
        heading.set_hexpand(true);
        header.append(&heading);
        let new_button = gtk::Button::with_label("New rule");
        new_button.add_css_class("suggested-action");
        new_button.set_valign(gtk::Align::Center);
        {
            let window = self.window.clone();
            let sender = self.sender.clone();
            new_button.connect_clicked(move |_| {
                present_rule_editor(&window, &sender, None);
            });
        }
        header.append(&new_button);
        self.content.append(&header);

        if snapshot.rules.is_empty() {
            let empty = gtk::Box::new(gtk::Orientation::Vertical, 8);
            empty.add_css_class("subtle-box");
            empty.set_halign(gtk::Align::Center);
            empty.set_margin_top(28);
            empty.set_margin_bottom(28);
            empty.set_margin_start(32);
            empty.set_margin_end(32);
            let icon = gtk::Image::from_icon_name("emblem-system-symbolic");
            icon.set_pixel_size(36);
            icon.set_halign(gtk::Align::Center);
            empty.append(&icon);
            let title = label("No automation rules yet", "section-title");
            title.set_halign(gtk::Align::Center);
            empty.append(&title);
            let body = label(
                "Pin notes by label, create follow-ups, or get a notification when something happens.",
                "hint-text",
            );
            body.set_halign(gtk::Align::Center);
            body.set_justify(gtk::Justification::Center);
            body.set_wrap(true);
            body.set_max_width_chars(46);
            empty.append(&body);
            let create = gtk::Button::with_label("Create your first rule");
            create.add_css_class("suggested-action");
            create.set_halign(gtk::Align::Center);
            let window = self.window.clone();
            let sender = self.sender.clone();
            create.connect_clicked(move |_| present_rule_editor(&window, &sender, None));
            empty.append(&create);
            self.content.append(&empty);
            return;
        }

        for rule in &snapshot.rules {
            self.content.append(&self.build_rule_card(rule));
        }
    }

    fn build_rule_card(&self, rule: &Rule) -> gtk::Widget {
        let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
        card.add_css_class("note-card");

        let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let titles = gtk::Box::new(gtk::Orientation::Vertical, 2);
        titles.set_hexpand(true);
        let name = label(&rule.name, "note-title");
        name.set_wrap(true);
        titles.append(&name);
        titles.append(&label(
            if rule.enabled { "Active" } else { "Paused" },
            "hint-text",
        ));
        header.append(&titles);
        let switch = gtk::Switch::new();
        switch.set_active(rule.enabled);
        switch.set_valign(gtk::Align::Center);
        {
            let sender = self.sender.clone();
            let id = rule.id.clone();
            switch.connect_active_notify(move |_| {
                send_command(&sender, Command::ToggleRule(id.clone()));
            });
        }
        header.append(&switch);
        card.append(&header);

        let summary = rule_config_summary(&rule.config);
        let summary_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        summary_box.add_css_class("subtle-box");
        self.append_summary_row(&summary_box, "When", &summary.0);
        if let Some(condition) = &summary.1 {
            self.append_summary_row(&summary_box, "If", condition);
        }
        self.append_summary_row(&summary_box, "Then", &summary.2);
        card.append(&summary_box);

        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        actions.set_halign(gtk::Align::End);
        let edit = gtk::Button::with_label("Edit");
        edit.add_css_class("flat");
        {
            let window = self.window.clone();
            let sender = self.sender.clone();
            let rule = rule.clone();
            edit.connect_clicked(move |_| {
                present_rule_editor(&window, &sender, Some(rule.clone()))
            });
        }
        let delete = gtk::Button::with_label("Delete");
        delete.add_css_class("flat");
        delete.add_css_class("destructive-text");
        {
            let window = self.window.clone();
            let sender = self.sender.clone();
            let rule = rule.clone();
            delete.connect_clicked(move |_| {
                let alert = adw::AlertDialog::new(
                    Some(&format!("Delete “{}”?", rule.name)),
                    Some("Existing notifications and run history stay on the server."),
                );
                alert.add_response("cancel", "Cancel");
                alert.add_response("delete", "Delete rule");
                alert.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
                alert.set_default_response(Some("cancel"));
                alert.set_close_response("cancel");
                let sender = sender.clone();
                let id = rule.id.clone();
                alert.connect_response(None, move |_, response| {
                    if response == "delete" {
                        send_command(&sender, Command::DeleteRule(id.clone()));
                    }
                });
                alert.present(Some(&window));
            });
        }
        actions.append(&edit);
        actions.append(&delete);
        card.append(&actions);
        card.upcast()
    }

    fn append_summary_row(&self, parent: &gtk::Box, key: &str, value: &str) {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let key_label = label(key, "rule-summary-key");
        key_label.set_size_request(42, -1);
        let value_label = label(value, "rule-summary-value");
        value_label.set_wrap(true);
        value_label.set_hexpand(true);
        row.append(&key_label);
        row.append(&value_label);
        parent.append(&row);
    }
}
