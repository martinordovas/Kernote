//! Full note editor dialog plus re-exports for the other modal dialogs.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use adw::prelude::*;
use chrono::Utc;
use gtk::prelude::*;
use kernote_core::{
    ChecklistEntry, Item, ItemStatus, ItemWrite, LabelColor, Recurrence, ReminderWeekday,
};
use kernote_desktop_core::normalize::{
    clean_single_line, item_write_has_content, local_utc_offset_minutes, new_id,
    next_local_reminder_for_weekdays, normalize_item_write, parse_labels, truncate_chars,
    write_from_item, MAX_CHECKLIST_ENTRIES, MAX_LABELS,
};
use kernote_desktop_core::ClientSnapshot;
use libadwaita as adw;

pub use super::auth_dialog::present_auth_dialog;
pub use super::notifications::present_notifications_dialog;
pub use super::rule_editor::present_rule_editor;

use super::date_time::DateTimePicker;
use super::dialog_shell::dialog_with_header;
use super::util::{
    label, label_color_class, label_color_name, send_command, weekday_order, weekday_short,
    RefreshHolder,
};
use crate::service::Command;

const LABEL_COLORS: [LabelColor; 8] = [
    LabelColor::Red,
    LabelColor::Orange,
    LabelColor::Amber,
    LabelColor::Green,
    LabelColor::Teal,
    LabelColor::Blue,
    LabelColor::Violet,
    LabelColor::Rose,
];

fn field_block(label_text: &str, widget: &impl IsA<gtk::Widget>) -> gtk::Box {
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 4);
    box_.append(&label(label_text, "hint-text"));
    box_.append(widget);
    box_
}

fn status_from_index(index: u32) -> ItemStatus {
    match index {
        1 => ItemStatus::Todo,
        2 => ItemStatus::Done,
        _ => ItemStatus::Note,
    }
}

fn status_to_index(status: ItemStatus) -> u32 {
    match status {
        ItemStatus::Note => 0,
        ItemStatus::Todo => 1,
        ItemStatus::Done => 2,
    }
}

fn recurrence_from_index(index: u32) -> Recurrence {
    match index {
        1 => Recurrence::Daily,
        2 => Recurrence::Weekly,
        3 => Recurrence::Monthly,
        _ => Recurrence::None,
    }
}

fn recurrence_to_index(recurrence: Recurrence) -> u32 {
    match recurrence {
        Recurrence::None => 0,
        Recurrence::Daily => 1,
        Recurrence::Weekly => 2,
        Recurrence::Monthly => 3,
    }
}

pub fn present_item_editor(
    window: &adw::ApplicationWindow,
    sender: &async_channel::Sender<Command>,
    snapshot: &ClientSnapshot,
    item: Option<Item>,
) {
    let is_edit = item.is_some();
    let write = item.as_ref().map(write_from_item).unwrap_or_default();
    let global_colors = snapshot.label_colors.clone();

    let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
    content.set_margin_top(14);
    content.set_margin_bottom(18);
    content.set_margin_start(18);
    content.set_margin_end(18);

    let title_entry = gtk::Entry::new();
    title_entry.set_placeholder_text(Some("Optional title"));
    title_entry.set_max_length(200);
    title_entry.set_text(write.title.as_deref().unwrap_or(""));
    content.append(&field_block("Title", &title_entry));

    let body_view = gtk::TextView::new();
    body_view.set_wrap_mode(gtk::WrapMode::WordChar);
    body_view.set_accepts_tab(false);
    body_view.set_top_margin(8);
    body_view.set_bottom_margin(8);
    body_view.set_left_margin(8);
    body_view.set_right_margin(8);
    body_view
        .buffer()
        .set_text(write.body.as_deref().unwrap_or(""));
    let body_scroll = gtk::ScrolledWindow::new();
    body_scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    body_scroll.set_min_content_height(110);
    body_scroll.set_child(Some(&body_view));
    body_scroll.add_css_class("subtle-box");
    content.append(&field_block("Note", &body_scroll));

    let status_drop = gtk::DropDown::from_strings(&["Note", "To-do", "Done"]);
    status_drop.set_selected(status_to_index(write.status.unwrap_or_default()));
    content.append(&field_block("Status", &status_drop));

    let schedule_box = gtk::Box::new(gtk::Orientation::Vertical, 10);
    schedule_box.add_css_class("subtle-box");
    schedule_box.append(&label("Schedule", "section-title"));

    let due_picker = DateTimePicker::new("Pick date and time");
    due_picker.set_value(write.due_at);
    let due_clear = gtk::Button::from_icon_name("edit-clear-symbolic");
    due_clear.add_css_class("flat");
    due_clear.set_tooltip_text(Some("Clear due date"));
    let due_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    due_row.append(&due_picker.widget);
    due_row.append(&due_clear);
    schedule_box.append(&field_block("Due", &due_row));

    let remind_picker = DateTimePicker::new("Pick date and time");
    remind_picker.set_value(write.remind_at);
    let remind_clear = gtk::Button::from_icon_name("edit-clear-symbolic");
    remind_clear.add_css_class("flat");
    remind_clear.set_tooltip_text(Some("Clear reminder"));
    let remind_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    remind_row.append(&remind_picker.widget);
    remind_row.append(&remind_clear);
    schedule_box.append(&field_block("Reminder", &remind_row));

    let weekdays_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    weekdays_row.set_halign(gtk::Align::Start);
    let mut weekday_buttons: Vec<(ReminderWeekday, gtk::ToggleButton)> = Vec::new();
    let initial_weekdays = write.remind_weekdays.clone().unwrap_or_default();
    for day in weekday_order() {
        let button = gtk::ToggleButton::with_label(weekday_short(day));
        button.add_css_class("weekday-button");
        button.set_active(initial_weekdays.contains(&day));
        weekdays_row.append(&button);
        weekday_buttons.push((day, button));
    }
    schedule_box.append(&field_block("Repeat reminder on", &weekdays_row));

    let recurrence_drop =
        gtk::DropDown::from_strings(&["Does not repeat", "Daily", "Weekly", "Monthly"]);
    recurrence_drop.set_selected(recurrence_to_index(write.recurrence.unwrap_or_default()));
    schedule_box.append(&field_block("Repeat", &recurrence_drop));
    content.append(&schedule_box);

    let labels_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let label_entry = gtk::Entry::new();
    label_entry.set_placeholder_text(Some("work, errands"));
    let add_label = gtk::Button::with_label("Add");
    add_label.add_css_class("pill");
    let label_add_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    label_add_row.append(&label_entry);
    label_add_row.append(&add_label);
    let labels_section = gtk::Box::new(gtk::Orientation::Vertical, 8);
    labels_section.add_css_class("subtle-box");
    labels_section.append(&label("Labels", "section-title"));
    labels_section.append(&labels_box);
    labels_section.append(&label_add_row);
    labels_section.append(&label(
        "Comma-separate multiple labels. Up to 20 labels.",
        "hint-text",
    ));
    content.append(&labels_section);

    let labels_state: Rc<RefCell<Vec<String>>> =
        Rc::new(RefCell::new(write.labels.clone().unwrap_or_default()));
    let colors_state: Rc<RefCell<BTreeMap<String, Option<LabelColor>>>> = Rc::new(RefCell::new(
        write
            .label_colors
            .clone()
            .unwrap_or_default()
            .into_iter()
            .map(|(key, color)| (key, Some(color)))
            .collect(),
    ));

    let checklist_state: Rc<RefCell<Vec<ChecklistEntry>>> =
        Rc::new(RefCell::new(write.checklist.clone().unwrap_or_default()));
    let checklist_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let new_checklist = gtk::Entry::new();
    new_checklist.set_placeholder_text(Some("Add a checklist item"));
    new_checklist.set_max_length(500);
    let add_checklist = gtk::Button::with_label("Add");
    add_checklist.add_css_class("pill");
    let checklist_add_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    checklist_add_row.append(&new_checklist);
    checklist_add_row.append(&add_checklist);
    let checklist_section = gtk::Box::new(gtk::Orientation::Vertical, 8);
    checklist_section.add_css_class("subtle-box");
    checklist_section.append(&label("Checklist", "section-title"));
    checklist_section.append(&checklist_box);
    checklist_section.append(&checklist_add_row);
    content.append(&checklist_section);

    let organize_section = gtk::Box::new(gtk::Orientation::Vertical, 8);
    organize_section.add_css_class("subtle-box");
    organize_section.append(&label("Organize", "section-title"));
    let pin_switch = gtk::Switch::new();
    pin_switch.set_active(write.pinned.unwrap_or(false));
    let pin_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let pin_label = label("Pin to top", "note-body");
    pin_label.set_hexpand(true);
    pin_row.append(&pin_label);
    pin_row.append(&pin_switch);
    organize_section.append(&pin_row);
    let archive_switch = gtk::Switch::new();
    archive_switch.set_active(write.archived.unwrap_or(false));
    let archive_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let archive_label = label("Archive", "note-body");
    archive_label.set_hexpand(true);
    archive_row.append(&archive_label);
    archive_row.append(&archive_switch);
    organize_section.append(&archive_row);
    content.append(&organize_section);

    let error_label = gtk::Label::new(None);
    error_label.add_css_class("error-box");
    error_label.set_wrap(true);
    error_label.set_visible(false);
    content.append(&error_label);

    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    footer.set_halign(gtk::Align::End);
    footer.set_margin_top(6);
    let delete = gtk::Button::with_label("Delete");
    delete.add_css_class("destructive-action");
    let cancel = gtk::Button::with_label("Cancel");
    cancel.add_css_class("flat");
    let submit = gtk::Button::with_label(if is_edit { "Save" } else { "Add note" });
    submit.add_css_class("suggested-action");
    if is_edit {
        footer.append(&delete);
    }
    footer.append(&cancel);
    footer.append(&submit);

    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_vexpand(true);
    scroll.set_child(Some(&content));
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    outer.set_vexpand(true);
    outer.append(&scroll);
    let footer_wrap = gtk::Box::new(gtk::Orientation::Vertical, 0);
    footer_wrap.set_margin_start(18);
    footer_wrap.set_margin_end(18);
    footer_wrap.set_margin_bottom(12);
    footer_wrap.append(&footer);
    outer.append(&footer_wrap);

    let dialog = dialog_with_header(
        if is_edit { "Edit note" } else { "New note" },
        &outer,
        560,
        Some(700),
    );

    // Date changes promote notes to tasks and clear invalid recurrence.
    {
        let status_drop = status_drop.clone();
        due_picker.connect_changed(move |value| {
            if value.is_some() && status_drop.selected() == 0 {
                status_drop.set_selected(1);
            }
        });
    }
    {
        let status_drop = status_drop.clone();
        let recurrence_drop = recurrence_drop.clone();
        let due_picker = due_picker.clone();
        let remind_picker_clone = remind_picker.clone();
        remind_picker.connect_changed(move |value| {
            if value.is_some() && status_drop.selected() == 0 {
                status_drop.set_selected(1);
            }
            if value.is_none()
                && due_picker.value().is_none()
                && remind_picker_clone.value().is_none()
            {
                recurrence_drop.set_selected(0);
            }
        });
    }
    {
        let due_picker = due_picker.clone();
        let remind_picker = remind_picker.clone();
        let recurrence_drop = recurrence_drop.clone();
        due_clear.connect_clicked(move |_| {
            due_picker.set_value(None);
            if due_picker.value().is_none() && remind_picker.value().is_none() {
                recurrence_drop.set_selected(0);
            }
        });
    }
    {
        let due_picker = due_picker.clone();
        let remind_picker = remind_picker.clone();
        let recurrence_drop = recurrence_drop.clone();
        remind_clear.connect_clicked(move |_| {
            remind_picker.set_value(None);
            if due_picker.value().is_none() && remind_picker.value().is_none() {
                recurrence_drop.set_selected(0);
            }
        });
    }
    for (_, button) in &weekday_buttons {
        let remind_picker = remind_picker.clone();
        let all_buttons: Vec<gtk::ToggleButton> = weekday_buttons
            .iter()
            .map(|(_, button)| button.clone())
            .collect();
        let status_drop = status_drop.clone();
        button.connect_toggled(move |_| {
            let selected: Vec<ReminderWeekday> = weekday_order()
                .into_iter()
                .zip(all_buttons.iter())
                .filter(|(_, button)| button.is_active())
                .map(|(day, _)| day)
                .collect();
            if selected.is_empty() {
                return;
            }
            if status_drop.selected() == 0 {
                status_drop.set_selected(1);
            }
            if remind_picker.value().is_none() {
                remind_picker.set_value(Some(next_local_reminder_for_weekdays(
                    &selected,
                    Utc::now(),
                )));
            }
        });
    }

    let labels_refresh_holder: RefreshHolder = Rc::new(RefCell::new(None));
    let refresh_labels: Rc<dyn Fn()> = {
        let labels_box = labels_box.clone();
        let labels_state = labels_state.clone();
        let colors_state = colors_state.clone();
        let global_colors = global_colors.clone();
        let holder = labels_refresh_holder.clone();
        Rc::new(move || {
            while let Some(child) = labels_box.first_child() {
                labels_box.remove(&child);
            }
            let labels_snapshot = labels_state.borrow().clone();
            for label_name in labels_snapshot {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                let key = label_name.to_lowercase();
                let color = match colors_state.borrow().get(&key) {
                    Some(value) => *value,
                    None => global_colors.get(&key).copied(),
                };
                let chip = label(&format!("#{label_name}"), "label-chip");
                if let Some(color) = color {
                    let class = label_color_class(Some(color));
                    if !class.is_empty() {
                        chip.add_css_class(class);
                    }
                }
                row.append(&chip);

                let color_button = gtk::MenuButton::new();
                color_button.add_css_class("flat");
                color_button.set_child(Some(&label(
                    color.map(label_color_name).unwrap_or("No color"),
                    "hint-text",
                )));
                let popover = gtk::Popover::new();
                let color_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
                color_box.set_margin_top(8);
                color_box.set_margin_bottom(8);
                color_box.set_margin_start(8);
                color_box.set_margin_end(8);
                let none_button = gtk::Button::with_label("No color");
                none_button.add_css_class("flat");
                {
                    let label_name = label_name.clone();
                    let colors_state = colors_state.clone();
                    let holder = holder.clone();
                    let popover = popover.clone();
                    none_button.connect_clicked(move |_| {
                        colors_state
                            .borrow_mut()
                            .insert(label_name.to_lowercase(), None);
                        if let Some(refresh) = holder.borrow().as_ref() {
                            refresh();
                        }
                        popover.popdown();
                    });
                }
                color_box.append(&none_button);
                for color in LABEL_COLORS {
                    let color_item = gtk::Button::with_label(label_color_name(color));
                    color_item.add_css_class("flat");
                    let label_name = label_name.clone();
                    let colors_state = colors_state.clone();
                    let holder = holder.clone();
                    let popover = popover.clone();
                    color_item.connect_clicked(move |_| {
                        colors_state
                            .borrow_mut()
                            .insert(label_name.to_lowercase(), Some(color));
                        if let Some(refresh) = holder.borrow().as_ref() {
                            refresh();
                        }
                        popover.popdown();
                    });
                    color_box.append(&color_item);
                }
                popover.set_child(Some(&color_box));
                color_button.set_popover(Some(&popover));
                row.append(&color_button);

                let remove = gtk::Button::from_icon_name("window-close-symbolic");
                remove.add_css_class("flat");
                remove.set_tooltip_text(Some(&format!("Remove label {label_name}")));
                let label_name = label_name.clone();
                let labels_state = labels_state.clone();
                let colors_state = colors_state.clone();
                let holder = holder.clone();
                remove.connect_clicked(move |_| {
                    labels_state
                        .borrow_mut()
                        .retain(|value| value != &label_name);
                    colors_state.borrow_mut().remove(&label_name.to_lowercase());
                    if let Some(refresh) = holder.borrow().as_ref() {
                        refresh();
                    }
                });
                row.append(&remove);
                labels_box.append(&row);
            }
        })
    };
    *labels_refresh_holder.borrow_mut() = Some(refresh_labels.clone());
    refresh_labels();

    let checklist_refresh_holder: RefreshHolder = Rc::new(RefCell::new(None));
    let refresh_checklist: Rc<dyn Fn()> = {
        let checklist_box = checklist_box.clone();
        let checklist_state = checklist_state.clone();
        let holder = checklist_refresh_holder.clone();
        Rc::new(move || {
            while let Some(child) = checklist_box.first_child() {
                checklist_box.remove(&child);
            }
            for entry in checklist_state.borrow().clone() {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                let check = gtk::CheckButton::new();
                check.set_active(entry.done);
                let id = entry.id.clone();
                let state = checklist_state.clone();
                check.connect_toggled(move |button| {
                    if let Some(entry) = state.borrow_mut().iter_mut().find(|e| e.id == id) {
                        entry.done = button.is_active();
                    }
                });
                row.append(&check);
                let text = gtk::Entry::new();
                text.set_text(&entry.text);
                text.set_hexpand(true);
                text.set_max_length(500);
                let id = entry.id.clone();
                let state = checklist_state.clone();
                text.connect_changed(move |entry_widget| {
                    if let Some(entry) = state.borrow_mut().iter_mut().find(|e| e.id == id) {
                        entry.text = entry_widget.text().to_string();
                    }
                });
                row.append(&text);
                let remove = gtk::Button::from_icon_name("window-close-symbolic");
                remove.add_css_class("flat");
                let id = entry.id.clone();
                let state = checklist_state.clone();
                let holder = holder.clone();
                remove.connect_clicked(move |_| {
                    state.borrow_mut().retain(|entry| entry.id != id);
                    if let Some(refresh) = holder.borrow().as_ref() {
                        refresh();
                    }
                });
                row.append(&remove);
                checklist_box.append(&row);
            }
        })
    };
    *checklist_refresh_holder.borrow_mut() = Some(refresh_checklist.clone());
    refresh_checklist();

    // Label add action.
    {
        let labels_state = labels_state.clone();
        let colors_state = colors_state.clone();
        let global_colors = global_colors.clone();
        let label_entry_for_add = label_entry.clone();
        let refresh = refresh_labels.clone();
        let error_label = error_label.clone();
        let add: Rc<dyn Fn()> = Rc::new(move || {
            let draft = label_entry_for_add.text().trim().to_owned();
            if draft.is_empty() {
                return;
            }
            let next = parse_labels(&draft, &labels_state.borrow());
            if next.len() > MAX_LABELS {
                error_label.set_text("An item can have at most 20 labels.");
                error_label.set_visible(true);
                return;
            }
            for label_name in &next {
                let key = label_name.to_lowercase();
                if !colors_state.borrow().contains_key(&key) {
                    if let Some(color) = global_colors.get(&key) {
                        colors_state.borrow_mut().insert(key, Some(*color));
                    }
                }
            }
            *labels_state.borrow_mut() = next;
            label_entry_for_add.set_text("");
            error_label.set_visible(false);
            refresh();
        });
        let add_click = add.clone();
        add_label.connect_clicked(move |_| add_click());
        label_entry.connect_activate(move |_| add());
    }

    // Checklist add action.
    {
        let checklist_state = checklist_state.clone();
        let new_checklist_for_add = new_checklist.clone();
        let error_label = error_label.clone();
        let refresh = refresh_checklist.clone();
        let add: Rc<dyn Fn()> = Rc::new(move || {
            let text = truncate_chars(&clean_single_line(&new_checklist_for_add.text()), 500);
            if text.is_empty() {
                return;
            }
            if checklist_state.borrow().len() >= MAX_CHECKLIST_ENTRIES {
                error_label.set_text("A checklist can have at most 100 items.");
                error_label.set_visible(true);
                return;
            }
            checklist_state.borrow_mut().push(ChecklistEntry {
                id: new_id(),
                text,
                done: false,
            });
            new_checklist_for_add.set_text("");
            error_label.set_visible(false);
            refresh();
        });
        let add_click = add.clone();
        add_checklist.connect_clicked(move |_| add_click());
        new_checklist.connect_activate(move |_| add());
    }

    {
        let dialog = dialog.clone();
        cancel.connect_clicked(move |_| {
            dialog.close();
        });
    }

    let editing_id = item.as_ref().map(|item| item.id.clone());
    {
        let sender = sender.clone();
        let dialog = dialog.clone();
        let title_entry = title_entry.clone();
        let body_view = body_view.clone();
        let status_drop = status_drop.clone();
        let due_picker = due_picker.clone();
        let remind_picker = remind_picker.clone();
        let recurrence_drop = recurrence_drop.clone();
        let weekday_buttons = weekday_buttons.clone();
        let label_entry = label_entry.clone();
        let labels_state = labels_state.clone();
        let colors_state = colors_state.clone();
        let global_colors = global_colors.clone();
        let checklist_state = checklist_state.clone();
        let new_checklist = new_checklist.clone();
        let pin_switch = pin_switch.clone();
        let archive_switch = archive_switch.clone();
        let error_label = error_label.clone();
        submit.connect_clicked(move |_| {
            let mut labels = labels_state.borrow().clone();
            let draft_label = label_entry.text().trim().to_owned();
            if !draft_label.is_empty() {
                labels = parse_labels(&draft_label, &labels);
                if labels.len() > MAX_LABELS {
                    error_label.set_text("An item can have at most 20 labels.");
                    error_label.set_visible(true);
                    return;
                }
            }
            let mut checklist = checklist_state.borrow().clone();
            let pending_checklist = truncate_chars(&clean_single_line(&new_checklist.text()), 500);
            if !pending_checklist.is_empty() {
                if checklist.len() >= MAX_CHECKLIST_ENTRIES {
                    error_label.set_text("A checklist can have at most 100 items.");
                    error_label.set_visible(true);
                    return;
                }
                checklist.push(ChecklistEntry {
                    id: new_id(),
                    text: pending_checklist,
                    done: false,
                });
            }
            let color_draft = colors_state.borrow().clone();
            let mut colors = BTreeMap::new();
            for label_name in &labels {
                let key = label_name.to_lowercase();
                let color = match color_draft.get(&key) {
                    Some(value) => *value,
                    None => global_colors.get(&key).copied(),
                };
                if let Some(color) = color {
                    colors.insert(key, color);
                }
            }
            let remind_at = remind_picker.value();
            let weekdays: Vec<ReminderWeekday> = if remind_at.is_some() {
                weekday_order()
                    .into_iter()
                    .filter(|day| {
                        weekday_buttons
                            .iter()
                            .any(|(candidate, button)| candidate == day && button.is_active())
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let offset = remind_at.map(local_utc_offset_minutes);
            let write = ItemWrite {
                title: {
                    let value = title_entry.text().trim().to_owned();
                    (!value.is_empty()).then_some(value)
                },
                body: {
                    let buffer = body_view.buffer();
                    let value = buffer
                        .text(&buffer.start_iter(), &buffer.end_iter(), true)
                        .to_string();
                    (!value.trim().is_empty()).then_some(value)
                },
                status: Some(status_from_index(status_drop.selected())),
                pinned: Some(pin_switch.is_active()),
                archived: Some(archive_switch.is_active()),
                labels: Some(labels),
                label_colors: Some(colors),
                checklist: Some(checklist),
                due_at: due_picker.value(),
                remind_at,
                remind_weekdays: Some(weekdays),
                remind_utc_offset_minutes: offset,
                recurrence: Some(recurrence_from_index(recurrence_drop.selected())),
            };
            let normalized = normalize_item_write(&write);
            if !item_write_has_content(&normalized) {
                error_label.set_text("Add a title, note text, or checklist item before saving.");
                error_label.set_visible(true);
                return;
            }
            if let Some(id) = &editing_id {
                send_command(
                    &sender,
                    Command::ReplaceItem {
                        id: id.clone(),
                        write: normalized,
                    },
                );
            } else {
                send_command(&sender, Command::CreateItem(normalized));
            }
            dialog.close();
        });
    }

    if is_edit {
        let sender = sender.clone();
        let item_id = item
            .as_ref()
            .map(|item| item.id.clone())
            .unwrap_or_default();
        let dialog_clone = dialog.clone();
        let window_owned = window.clone();
        delete.connect_clicked(move |_| {
            let alert = adw::AlertDialog::new(
                Some("Delete this note?"),
                Some("It will be removed from your synced devices."),
            );
            alert.add_response("cancel", "Keep note");
            alert.add_response("delete", "Delete");
            alert.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
            alert.set_default_response(Some("cancel"));
            alert.set_close_response("cancel");
            let sender = sender.clone();
            let item_id = item_id.clone();
            let editor_dialog = dialog_clone.clone();
            alert.connect_response(None, move |_, response| {
                if response == "delete" {
                    send_command(&sender, Command::DeleteItem(item_id.clone()));
                    editor_dialog.close();
                }
            });
            alert.present(Some(&window_owned));
        });
    }

    dialog.present(Some(window));
}
