//! Keep-style note card used by Notes, Due, and search results.

use chrono::Utc;
use gtk::prelude::*;
use kernote_core::{Item, ItemStatus};
use kernote_desktop_core::ClientSnapshot;

use super::dialogs::present_item_editor;
use super::util::{
    format_compact_datetime, format_weekday_list, item_title, label_color_class, recurrence_label,
};
use crate::service::Command;

pub fn build_item_card(
    item: &Item,
    snapshot: &ClientSnapshot,
    window: &libadwaita::ApplicationWindow,
    sender: &async_channel::Sender<Command>,
    fixed_width: bool,
) -> gtk::Widget {
    let done = item.status == ItemStatus::Done;
    let card = gtk::Box::new(gtk::Orientation::Vertical, 6);
    card.add_css_class("note-card");
    if done {
        card.add_css_class("note-card-done");
    }
    if fixed_width {
        card.set_width_request(310);
    } else {
        card.set_hexpand(true);
    }

    let top = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    top.set_valign(gtk::Align::Start);

    if item.status != ItemStatus::Note {
        let check_button = gtk::Button::new();
        check_button.add_css_class("flat");
        check_button.set_valign(gtk::Align::Start);
        check_button.set_tooltip_text(Some(if done {
            "Mark as not done"
        } else {
            "Mark as done"
        }));
        let check_label = gtk::Label::new(Some(if done { "✓" } else { "" }));
        check_label.set_size_request(20, 20);
        check_button.set_child(Some(&check_label));
        check_button.add_css_class("check-button");
        if done {
            check_button.add_css_class("check-button-checked");
        }
        let sender_clone = sender.clone();
        let item_id = item.id.clone();
        check_button.connect_clicked(move |_| {
            let _ = sender_clone.send_blocking(Command::ToggleDone(item_id.clone()));
        });
        top.append(&check_button);
    }

    let content_button = gtk::Button::new();
    content_button.add_css_class("flat");
    content_button.set_hexpand(true);
    content_button.set_halign(gtk::Align::Fill);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
    content.set_halign(gtk::Align::Fill);

    let title_text = item_title(item);
    let has_title = item
        .title
        .as_deref()
        .is_some_and(|title| !title.trim().is_empty());
    if has_title {
        let title = gtk::Label::new(Some(&title_text));
        title.set_xalign(0.0);
        title.set_wrap(true);
        title.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        title.add_css_class("note-title");
        if done {
            title.add_css_class("note-body-done");
        }
        content.append(&title);
    }
    if let Some(body) = item
        .body
        .as_deref()
        .map(str::trim)
        .filter(|body| !body.is_empty())
    {
        let body_label = gtk::Label::new(Some(body));
        body_label.set_xalign(0.0);
        body_label.set_wrap(true);
        body_label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        body_label.set_lines(8);
        body_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        body_label.add_css_class("note-body");
        if done {
            body_label.add_css_class("note-body-done");
        }
        content.append(&body_label);
    }
    if !has_title
        && item
            .body
            .as_deref()
            .map(str::trim)
            .unwrap_or_default()
            .is_empty()
    {
        let label = gtk::Label::new(Some("Checklist"));
        label.set_xalign(0.0);
        label.add_css_class("hint-text");
        content.append(&label);
    }
    content_button.set_child(Some(&content));
    {
        let sender_clone = sender.clone();
        let snapshot_clone = snapshot.clone();
        let window_clone = window.clone();
        let item_clone = item.clone();
        content_button.connect_clicked(move |_| {
            present_item_editor(
                &window_clone,
                &sender_clone,
                &snapshot_clone,
                Some(item_clone.clone()),
            );
        });
    }
    top.append(&content_button);

    let pin_button = gtk::Button::new();
    pin_button.add_css_class("flat");
    pin_button.set_valign(gtk::Align::Start);
    pin_button.set_tooltip_text(Some(if item.pinned {
        "Unpin item"
    } else {
        "Pin item"
    }));
    let pin_icon = gtk::Image::from_icon_name("view-pin-symbolic");
    pin_button.set_child(Some(&pin_icon));
    if item.pinned {
        pin_button.add_css_class("pin-active");
    }
    {
        let sender_clone = sender.clone();
        let item_id = item.id.clone();
        pin_button.connect_clicked(move |_| {
            let _ = sender_clone.send_blocking(Command::TogglePin(item_id.clone()));
        });
    }
    top.append(&pin_button);
    card.append(&top);

    if !item.checklist.is_empty() {
        let checklist_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        for entry in item.checklist.iter().take(4) {
            let row = gtk::Button::new();
            row.add_css_class("flat");
            row.set_halign(gtk::Align::Fill);
            let row_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let mark = gtk::Label::new(Some(if entry.done { "✓" } else { "○" }));
            mark.set_size_request(16, 16);
            let text = gtk::Label::new(Some(&entry.text));
            text.set_xalign(0.0);
            text.set_wrap(true);
            text.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            text.set_hexpand(true);
            if entry.done {
                text.add_css_class("note-body-done");
            }
            row_box.append(&mark);
            row_box.append(&text);
            row.set_child(Some(&row_box));
            let sender_clone = sender.clone();
            let item_id = item.id.clone();
            let entry_id = entry.id.clone();
            row.connect_clicked(move |_| {
                let _ = sender_clone.send_blocking(Command::ToggleChecklistEntry {
                    id: item_id.clone(),
                    entry_id: entry_id.clone(),
                });
            });
            checklist_box.append(&row);
        }
        if item.checklist.len() > 4 {
            let more = gtk::Label::new(Some(&format!("+{} more", item.checklist.len() - 4)));
            more.set_xalign(0.0);
            more.add_css_class("hint-text");
            checklist_box.append(&more);
        }
        card.append(&checklist_box);
    }

    let now = Utc::now();
    let due_overdue = item
        .due_at
        .is_some_and(|due| !done && !item.archived && due < now);
    let remind_overdue = item
        .remind_at
        .is_some_and(|remind| !done && !item.archived && remind < now);
    let has_meta = item.due_at.is_some()
        || item.remind_at.is_some()
        || item.recurrence != kernote_core::Recurrence::None
        || !item.labels.is_empty();
    if has_meta {
        let meta = gtk::FlowBox::new();
        meta.set_selection_mode(gtk::SelectionMode::None);
        meta.set_homogeneous(false);
        meta.set_max_children_per_line(6);
        meta.set_min_children_per_line(1);
        meta.set_column_spacing(4);
        meta.set_row_spacing(4);
        meta.set_halign(gtk::Align::Start);
        meta.set_valign(gtk::Align::Start);
        if item.due_at.is_some() {
            let badge = gtk::Label::new(Some(&format!(
                "Due {}",
                format_compact_datetime(item.due_at)
            )));
            badge.add_css_class("badge");
            badge.add_css_class(if due_overdue {
                "badge-overdue"
            } else {
                "badge-date"
            });
            meta.insert(&badge, -1);
        }
        if item.remind_at.is_some() {
            let mut text = format!("Reminder {}", format_compact_datetime(item.remind_at));
            let weekdays = format_weekday_list(&item.remind_weekdays);
            if !weekdays.is_empty() {
                text.push_str(&format!(" · {weekdays}"));
            }
            let badge = gtk::Label::new(Some(&text));
            badge.add_css_class("badge");
            if remind_overdue {
                badge.add_css_class("badge-overdue");
            } else if !done {
                badge.add_css_class("badge-date");
            }
            meta.insert(&badge, -1);
        }
        let recurrence = recurrence_label(item.recurrence);
        if !recurrence.is_empty() {
            let badge = gtk::Label::new(Some(recurrence));
            badge.add_css_class("badge");
            meta.insert(&badge, -1);
        }
        for label in &item.labels {
            let key = label.to_lowercase();
            let chip = gtk::Label::new(Some(&format!("#{label}")));
            chip.add_css_class("label-chip");
            if let Some(color) = snapshot.label_colors.get(&key) {
                let class = label_color_class(Some(*color));
                if !class.is_empty() {
                    chip.add_css_class(class);
                }
            }
            meta.insert(&chip, -1);
        }
        card.append(&meta);
    }

    card.upcast()
}
