//! In-app notifications dialog with optimistic read/unread updates.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use chrono::Utc;
use gtk::prelude::*;
use kernote_desktop_core::ClientSnapshot;
use libadwaita as adw;

use super::dialog_shell::dialog_with_header;
use super::util::{format_compact_datetime, label, send_command, RefreshHolder};
use crate::service::Command;

pub fn present_notifications_dialog(
    window: &adw::ApplicationWindow,
    sender: &async_channel::Sender<Command>,
    snapshot: &ClientSnapshot,
) {
    let local = Rc::new(RefCell::new(snapshot.clone()));
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.set_size_request(420, 560);

    let toolbar_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    toolbar_row.set_margin_top(10);
    toolbar_row.set_margin_bottom(10);
    toolbar_row.set_margin_start(18);
    toolbar_row.set_margin_end(18);
    let title = label("Notifications", "section-title");
    title.set_hexpand(true);
    toolbar_row.append(&title);
    let mark_all = gtk::Button::with_label("Mark all read");
    mark_all.add_css_class("flat");
    toolbar_row.append(&mark_all);
    content.append(&toolbar_row);

    let scrolled = gtk::ScrolledWindow::new();
    scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scrolled.set_vexpand(true);
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("boxed-list");
    list.set_margin_start(12);
    list.set_margin_end(12);
    list.set_margin_bottom(12);
    scrolled.set_child(Some(&list));
    content.append(&scrolled);

    let refresh_holder: RefreshHolder = Rc::new(RefCell::new(None));
    let refresh_list: Rc<dyn Fn()> = {
        let local = local.clone();
        let list = list.clone();
        let sender = sender.clone();
        let mark_all = mark_all.clone();
        let refresh_holder = refresh_holder.clone();
        Rc::new(move || {
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            let snapshot = local.borrow().clone();
            let notifications = snapshot.notifications;
            let unread = notifications
                .iter()
                .filter(|notification| notification.read_at.is_none())
                .count();
            mark_all.set_visible(unread > 0);
            mark_all.set_label(&format!("Mark all read ({unread})"));
            if notifications.is_empty() {
                let empty = gtk::Box::new(gtk::Orientation::Vertical, 8);
                empty.set_margin_top(56);
                empty.set_margin_bottom(56);
                empty.set_halign(gtk::Align::Center);
                let icon = gtk::Image::from_icon_name("preferences-system-notifications-symbolic");
                icon.set_pixel_size(42);
                icon.set_halign(gtk::Align::Center);
                empty.append(&icon);
                let title = label("No notifications", "section-title");
                title.set_halign(gtk::Align::Center);
                empty.append(&title);
                let body = label(
                    "Reminders and automation notifications will show up here. Unread items stay marked until you mark them read.",
                    "hint-text",
                );
                body.set_halign(gtk::Align::Center);
                body.set_justify(gtk::Justification::Center);
                body.set_wrap(true);
                body.set_max_width_chars(38);
                empty.append(&body);
                let empty_row = gtk::ListBoxRow::new();
                empty_row.set_activatable(false);
                empty_row.set_selectable(false);
                empty_row.set_child(Some(&empty));
                list.append(&empty_row);
                return;
            }
            for notification in &notifications {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                row.set_margin_top(10);
                row.set_margin_bottom(10);
                row.set_margin_start(12);
                row.set_margin_end(12);
                let dot = gtk::Box::new(gtk::Orientation::Vertical, 0);
                dot.set_valign(gtk::Align::Start);
                dot.set_margin_top(5);
                dot.set_size_request(8, 8);
                dot.add_css_class(if notification.read_at.is_none() {
                    "notification-dot"
                } else {
                    "notification-dot-read"
                });
                row.append(&dot);
                let text_box = gtk::Box::new(gtk::Orientation::Vertical, 3);
                text_box.set_hexpand(true);
                let title_label = label(&notification.title, "note-title");
                title_label.set_wrap(true);
                text_box.append(&title_label);
                if let Some(body) = notification
                    .body
                    .as_deref()
                    .filter(|body| !body.trim().is_empty())
                {
                    let body_label = label(body, "note-body");
                    body_label.set_wrap(true);
                    body_label.set_lines(4);
                    body_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
                    text_box.append(&body_label);
                }
                let time_text = format_compact_datetime(Some(notification.created_at));
                let meta_text = if notification.read_at.is_none() {
                    format!("{time_text} · Unread")
                } else {
                    time_text
                };
                text_box.append(&label(&meta_text, "hint-text"));
                row.append(&text_box);
                let toggle = gtk::Button::with_label(if notification.read_at.is_some() {
                    "Mark unread"
                } else {
                    "Mark read"
                });
                toggle.add_css_class("flat");
                let id = notification.id.clone();
                let currently_read = notification.read_at.is_some();
                let local = local.clone();
                let refresh_holder = refresh_holder.clone();
                let sender = sender.clone();
                toggle.connect_clicked(move |_| {
                    let new_read = !currently_read;
                    {
                        let mut snapshot = local.borrow_mut();
                        if let Some(entry) = snapshot
                            .notifications
                            .iter_mut()
                            .find(|entry| entry.id == id)
                        {
                            entry.read_at = new_read.then_some(Utc::now());
                        }
                    }
                    send_command(
                        &sender,
                        Command::SetNotificationRead {
                            id: id.clone(),
                            read: new_read,
                        },
                    );
                    if let Some(refresh) = refresh_holder.borrow().as_ref() {
                        refresh();
                    }
                });
                row.append(&toggle);
                let list_row = gtk::ListBoxRow::new();
                list_row.set_activatable(false);
                list_row.set_selectable(false);
                list_row.set_child(Some(&row));
                list.append(&list_row);
            }
        })
    };
    *refresh_holder.borrow_mut() = Some(refresh_list.clone());

    {
        let local = local.clone();
        let refresh_holder = refresh_holder.clone();
        let sender = sender.clone();
        mark_all.connect_clicked(move |_| {
            {
                let mut snapshot = local.borrow_mut();
                let now = Utc::now();
                for notification in &mut snapshot.notifications {
                    if notification.read_at.is_none() {
                        notification.read_at = Some(now);
                    }
                }
            }
            send_command(&sender, Command::MarkAllNotificationsRead);
            if let Some(refresh) = refresh_holder.borrow().as_ref() {
                refresh();
            }
        });
    }

    refresh_list();
    let dialog = dialog_with_header("Notifications", &content, 440, Some(560));
    dialog.present(Some(window));
}
