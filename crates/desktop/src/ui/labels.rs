//! Label directory derived from active notes.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use gtk::prelude::*;
use kernote_core::Item;
use kernote_desktop_core::ClientSnapshot;
use libadwaita as adw;

use super::util::{label, label_color_class, page_heading};
use crate::service::Command;

pub struct LabelsPage {
    pub root: gtk::ScrolledWindow,
    content: gtk::Box,
    last_items: RefCell<Option<Vec<Item>>>,
    select_label: Rc<dyn Fn(String)>,
}

impl LabelsPage {
    pub fn new(_sender: &async_channel::Sender<Command>, select_label: Rc<dyn Fn(String)>) -> Self {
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
            content,
            last_items: RefCell::new(None),
            select_label,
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
            "Labels",
            Some("Browse your notes and tasks by label."),
        ));
        let mut counts: BTreeMap<String, (String, usize)> = BTreeMap::new();
        for item in &snapshot.items {
            if item.archived {
                continue;
            }
            for label_name in &item.labels {
                let key = label_name.to_lowercase();
                let entry = counts.entry(key).or_insert_with(|| (label_name.clone(), 0));
                entry.1 += 1;
            }
        }
        let mut entries: Vec<(String, String, usize)> = counts
            .into_iter()
            .map(|(key, (name, count))| (key, name, count))
            .collect();
        entries.sort_by(|a, b| {
            b.2.cmp(&a.2)
                .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
        });
        if entries.is_empty() {
            let empty = gtk::Box::new(gtk::Orientation::Vertical, 8);
            empty.add_css_class("subtle-box");
            empty.set_halign(gtk::Align::Center);
            empty.set_margin_top(28);
            empty.set_margin_bottom(28);
            empty.set_margin_start(32);
            empty.set_margin_end(32);
            let icon = gtk::Image::from_icon_name("tag-symbolic");
            icon.set_pixel_size(36);
            icon.set_halign(gtk::Align::Center);
            empty.append(&icon);
            let title = label("No labels yet", "section-title");
            title.set_halign(gtk::Align::Center);
            empty.append(&title);
            let body = label(
                "Add a label from quick capture or a note's editor. Labels make it easy to filter your notes and can trigger automation rules.",
                "hint-text",
            );
            body.set_halign(gtk::Align::Center);
            body.set_justify(gtk::Justification::Center);
            body.set_wrap(true);
            body.set_max_width_chars(48);
            empty.append(&body);
            self.content.append(&empty);
            return;
        }
        for (key, name, count) in entries {
            let button = gtk::Button::new();
            button.add_css_class("note-card");
            button.set_halign(gtk::Align::Fill);
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            let chip = label(&format!("#{name}"), "label-chip");
            if let Some(color) = snapshot.label_colors.get(&key) {
                let class = label_color_class(Some(*color));
                if !class.is_empty() {
                    chip.add_css_class(class);
                }
            }
            row.append(&chip);
            let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            spacer.set_hexpand(true);
            row.append(&spacer);
            let count_label = label(&count.to_string(), "badge");
            row.append(&count_label);
            let arrow = gtk::Image::from_icon_name("go-next-symbolic");
            row.append(&arrow);
            button.set_child(Some(&row));
            let select_label = self.select_label.clone();
            let name_clone = name.clone();
            button.connect_clicked(move |_| select_label(name_clone.clone()));
            self.content.append(&button);
        }
    }
}
