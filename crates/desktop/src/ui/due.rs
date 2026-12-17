//! Dated notes grouped into Overdue, Today, and Upcoming.

use std::cell::RefCell;
use std::rc::Rc;

use chrono::{Local, Utc};
use gtk::prelude::*;
use kernote_core::{Item, ItemStatus};
use kernote_desktop_core::normalize::item_schedule_anchor;
use kernote_desktop_core::ClientSnapshot;
use libadwaita as adw;

use super::item_card::build_item_card;
use super::util::{label, page_heading};
use crate::service::Command;

pub struct DuePage {
    pub root: gtk::ScrolledWindow,
    window: adw::ApplicationWindow,
    sender: async_channel::Sender<Command>,
    content: gtk::Box,
    last_items: RefCell<Option<Vec<Item>>>,
    show_notes: Rc<dyn Fn()>,
}

impl DuePage {
    pub fn new(
        window: &adw::ApplicationWindow,
        sender: &async_channel::Sender<Command>,
        show_notes: Rc<dyn Fn()>,
    ) -> Self {
        let content = gtk::Box::new(gtk::Orientation::Vertical, 16);
        content.set_margin_top(20);
        content.set_margin_bottom(24);
        content.set_margin_start(18);
        content.set_margin_end(18);
        content.append(&page_heading(
            "Due & reminders",
            Some("Everything with a date, earliest first."),
        ));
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
            last_items: RefCell::new(None),
            show_notes,
        }
    }

    pub fn refresh(&self, snapshot: &ClientSnapshot) {
        if self.last_items.borrow().as_ref() == Some(&snapshot.items) {
            return;
        }
        *self.last_items.borrow_mut() = Some(snapshot.items.clone());
        while let Some(child) = self.content.first_child() {
            self.content.remove(&child);
        }
        self.content.append(&page_heading(
            "Due & reminders",
            Some("Everything with a date, earliest first."),
        ));

        let now = Utc::now();
        let today = now.with_timezone(&Local).date_naive();
        let mut dated: Vec<_> = snapshot
            .items
            .iter()
            .filter(|item| !item.archived && item.status != ItemStatus::Done)
            .filter(|item| item.due_at.is_some() || item.remind_at.is_some())
            .cloned()
            .collect();
        dated.sort_by(|a, b| {
            item_schedule_anchor(a)
                .cmp(&item_schedule_anchor(b))
                .then_with(|| a.id.cmp(&b.id))
        });
        let mut overdue = Vec::new();
        let mut today_items = Vec::new();
        let mut upcoming = Vec::new();
        for item in dated {
            let Some(anchor) = item_schedule_anchor(&item) else {
                continue;
            };
            if anchor < now {
                overdue.push(item);
            } else if anchor.with_timezone(&Local).date_naive() == today {
                today_items.push(item);
            } else {
                upcoming.push(item);
            }
        }
        if overdue.is_empty() && today_items.is_empty() && upcoming.is_empty() {
            let empty = gtk::Box::new(gtk::Orientation::Vertical, 8);
            empty.add_css_class("subtle-box");
            empty.set_halign(gtk::Align::Center);
            empty.set_margin_top(28);
            empty.set_margin_bottom(28);
            empty.set_margin_start(32);
            empty.set_margin_end(32);
            let icon = gtk::Image::from_icon_name("x-office-calendar-symbolic");
            icon.set_pixel_size(36);
            icon.set_halign(gtk::Align::Center);
            empty.append(&icon);
            let title = label("No dated notes", "section-title");
            title.set_halign(gtk::Align::Center);
            empty.append(&title);
            let body = label(
                "Add a due date or reminder from any note's editor.",
                "hint-text",
            );
            body.set_halign(gtk::Align::Center);
            body.set_wrap(true);
            body.set_max_width_chars(42);
            empty.append(&body);
            let button = gtk::Button::with_label("Go to notes");
            button.add_css_class("pill");
            button.set_halign(gtk::Align::Center);
            let show_notes = self.show_notes.clone();
            button.connect_clicked(move |_| show_notes());
            empty.append(&button);
            self.content.append(&empty);
            return;
        }

        let groups = [
            ("Overdue", overdue, true),
            ("Today", today_items, false),
            ("Upcoming", upcoming, false),
        ];
        for (title, items, is_overdue) in groups {
            if items.is_empty() {
                continue;
            }
            let section = gtk::Box::new(gtk::Orientation::Vertical, 8);
            let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let title_label = label(title, "section-title");
            if is_overdue {
                title_label.add_css_class("overdue-text");
            }
            header.append(&title_label);
            let badge = label(&items.len().to_string(), "badge");
            if is_overdue {
                badge.add_css_class("badge-overdue");
            }
            header.append(&badge);
            section.append(&header);
            for item in &items {
                let card = build_item_card(item, snapshot, &self.window, &self.sender, false);
                section.append(&card);
            }
            self.content.append(&section);
        }
    }
}
