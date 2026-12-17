//! Create/edit form for declarative automation rules.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::prelude::*;
use kernote_core::{
    ItemStatus, Rule, RuleAction, RuleCondition, RuleConfig, RuleTrigger, RuleWrite,
};
use kernote_desktop_core::normalize::{
    clean_single_line, normalize_rule_write, parse_labels, MAX_LABELS,
};
use libadwaita as adw;

use super::dialog_shell::dialog_with_header;
use super::util::{label, send_command};
use crate::service::Command;

const TRIGGER_LABELS: [&str; 4] = [
    "An item is completed",
    "An item becomes due",
    "A label is added",
    "On a schedule",
];
const ACTION_LABELS: [&str; 7] = [
    "Reschedule the item",
    "Clone the item",
    "Create a new note",
    "Add a label",
    "Remove a label",
    "Pin the item",
    "Send a notification",
];
const ALL_ACTION_ORDER: [usize; 7] = [0, 1, 2, 3, 4, 5, 6];
const SCHEDULE_ACTION_ORDER: [usize; 2] = [2, 6];

fn trigger_index(trigger: &RuleTrigger) -> u32 {
    match trigger {
        RuleTrigger::ItemCompleted => 0,
        RuleTrigger::ItemDue => 1,
        RuleTrigger::LabelAdded { .. } => 2,
        RuleTrigger::Schedule { .. } => 3,
    }
}

fn action_index(action: &RuleAction) -> usize {
    match action {
        RuleAction::Reschedule { .. } => 0,
        RuleAction::CloneItem { .. } => 1,
        RuleAction::CreateItem { .. } => 2,
        RuleAction::AddLabel { .. } => 3,
        RuleAction::RemoveLabel { .. } => 4,
        RuleAction::Pin => 5,
        RuleAction::Notify { .. } => 6,
    }
}

fn field_block(title: &str, widget: &impl IsA<gtk::Widget>) -> gtk::Box {
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 4);
    box_.append(&label(title, "hint-text"));
    box_.append(widget);
    box_
}

fn parse_optional_u32(raw: &str, field: &str) -> Result<Option<u32>, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    raw.parse::<u32>()
        .map(Some)
        .map_err(|_| format!("{field} must be a whole number of minutes."))
}

fn build_condition_value(drop: &gtk::DropDown, yes_no: bool) -> Option<bool> {
    match drop.selected() {
        1 => Some(yes_no),
        2 => Some(!yes_no),
        _ => None,
    }
}

pub fn present_rule_editor(
    window: &adw::ApplicationWindow,
    sender: &async_channel::Sender<Command>,
    rule: Option<Rule>,
) {
    let is_edit = rule.is_some();
    let write = rule
        .as_ref()
        .map(|rule| RuleWrite {
            name: rule.name.clone(),
            enabled: Some(rule.enabled),
            config: rule.config.clone(),
        })
        .unwrap_or_default();

    let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
    content.set_margin_top(14);
    content.set_margin_bottom(18);
    content.set_margin_start(18);
    content.set_margin_end(18);

    let name_entry = gtk::Entry::new();
    name_entry.set_placeholder_text(Some("e.g. Pin urgent items"));
    name_entry.set_max_length(120);
    name_entry.set_text(&write.name);
    content.append(&field_block("Name", &name_entry));

    let enabled_switch = gtk::Switch::new();
    enabled_switch.set_active(write.enabled.unwrap_or(true));
    let enabled_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    enabled_row.add_css_class("subtle-box");
    let enabled_label = label("Rule is enabled", "note-body");
    enabled_label.set_hexpand(true);
    enabled_row.append(&enabled_label);
    enabled_row.append(&enabled_switch);
    content.append(&enabled_row);

    let trigger_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
    trigger_box.add_css_class("subtle-box");
    trigger_box.append(&label("When", "section-title"));
    let trigger_drop = gtk::DropDown::from_strings(&TRIGGER_LABELS);
    trigger_drop.set_selected(trigger_index(&write.config.trigger));
    trigger_box.append(&field_block("Trigger", &trigger_drop));

    let trigger_label_entry = gtk::Entry::new();
    trigger_label_entry.set_placeholder_text(Some("urgent"));
    trigger_label_entry.set_max_length(32);
    let trigger_label_box = field_block("Label", &trigger_label_entry);
    trigger_label_box.append(&label(
        "Fires when this label is added by a direct edit or a new note.",
        "hint-text",
    ));

    let every_entry = gtk::Entry::new();
    every_entry.set_placeholder_text(Some("15"));
    every_entry.set_input_purpose(gtk::InputPurpose::Digits);
    let schedule_box = field_block("Every (minutes)", &every_entry);
    schedule_box.append(&label(
        "Fires at most once per interval while enabled. 60 = hourly, 1440 = daily.",
        "hint-text",
    ));
    trigger_box.append(&trigger_label_box);
    trigger_box.append(&schedule_box);
    content.append(&trigger_box);

    let condition_section = gtk::Box::new(gtk::Orientation::Vertical, 8);
    condition_section.add_css_class("subtle-box");
    condition_section.append(&label("Only if", "section-title"));
    condition_section.append(&label(
        "All chosen conditions must match. Leave fields unset to match every note.",
        "hint-text",
    ));
    let status_drop = gtk::DropDown::from_strings(&["Any", "Note", "To-do", "Done"]);
    let pinned_drop = gtk::DropDown::from_strings(&["Any", "Yes", "No"]);
    let due_drop = gtk::DropDown::from_strings(&["Any", "Yes", "No"]);
    let reminder_drop = gtk::DropDown::from_strings(&["Any", "Yes", "No"]);
    let cond_label_entry = gtk::Entry::new();
    cond_label_entry.set_placeholder_text(Some("work"));
    cond_label_entry.set_max_length(32);
    let cond_title_entry = gtk::Entry::new();
    cond_title_entry.set_placeholder_text(Some("invoice"));
    cond_title_entry.set_max_length(100);
    let cond_grid = gtk::Grid::new();
    cond_grid.set_column_spacing(10);
    cond_grid.set_row_spacing(8);
    cond_grid.set_hexpand(true);
    cond_grid.attach(&field_block("Status", &status_drop), 0, 0, 1, 1);
    cond_grid.attach(&field_block("Pinned", &pinned_drop), 1, 0, 1, 1);
    cond_grid.attach(&field_block("Has due date", &due_drop), 0, 1, 1, 1);
    cond_grid.attach(&field_block("Has reminder", &reminder_drop), 1, 1, 1, 1);
    cond_grid.attach(&field_block("Has label", &cond_label_entry), 0, 2, 1, 1);
    cond_grid.attach(&field_block("Text contains", &cond_title_entry), 1, 2, 1, 1);
    condition_section.append(&cond_grid);
    content.append(&condition_section);

    let action_section = gtk::Box::new(gtk::Orientation::Vertical, 8);
    action_section.add_css_class("subtle-box");
    action_section.append(&label("Then", "section-title"));
    let action_drop = gtk::DropDown::from_strings(&ACTION_LABELS);
    action_section.append(&field_block("Action", &action_drop));

    let due_minutes_entry = gtk::Entry::new();
    due_minutes_entry.set_placeholder_text(Some("Leave unchanged"));
    let remind_minutes_entry = gtk::Entry::new();
    remind_minutes_entry.set_placeholder_text(Some("Leave unchanged"));
    let clone_title_entry = gtk::Entry::new();
    clone_title_entry.set_placeholder_text(Some("Keep the original title"));
    clone_title_entry.set_max_length(200);

    let create_title_entry = gtk::Entry::new();
    create_title_entry.set_placeholder_text(Some("Weekly review"));
    create_title_entry.set_max_length(200);
    let create_body_view = gtk::TextView::new();
    create_body_view.set_wrap_mode(gtk::WrapMode::WordChar);
    create_body_view.set_top_margin(6);
    create_body_view.set_bottom_margin(6);
    create_body_view.set_left_margin(6);
    create_body_view.set_right_margin(6);
    let create_body_scroll = gtk::ScrolledWindow::new();
    create_body_scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    create_body_scroll.set_min_content_height(72);
    create_body_scroll.set_child(Some(&create_body_view));
    create_body_scroll.add_css_class("subtle-box");
    let create_labels_entry = gtk::Entry::new();
    create_labels_entry.set_placeholder_text(Some("work, review"));
    let create_status_drop = gtk::DropDown::from_strings(&["Automatic", "Note", "To-do", "Done"]);
    let create_pinned_check = gtk::CheckButton::with_label("Pin the new note");

    let label_name_entry = gtk::Entry::new();
    label_name_entry.set_placeholder_text(Some("follow-up"));
    label_name_entry.set_max_length(32);

    let notify_message_view = gtk::TextView::new();
    notify_message_view.set_wrap_mode(gtk::WrapMode::WordChar);
    notify_message_view.set_top_margin(6);
    notify_message_view.set_bottom_margin(6);
    notify_message_view.set_left_margin(6);
    notify_message_view.set_right_margin(6);
    let notify_scroll = gtk::ScrolledWindow::new();
    notify_scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    notify_scroll.set_min_content_height(72);
    notify_scroll.set_child(Some(&notify_message_view));
    notify_scroll.add_css_class("subtle-box");

    // Populate action fields from an existing rule.
    match &write.config.action {
        RuleAction::Reschedule {
            due_in_minutes,
            remind_in_minutes,
        } => {
            if let Some(value) = due_in_minutes {
                due_minutes_entry.set_text(&value.to_string());
            }
            if let Some(value) = remind_in_minutes {
                remind_minutes_entry.set_text(&value.to_string());
            }
        }
        RuleAction::CloneItem {
            title,
            due_in_minutes,
            remind_in_minutes,
        } => {
            if let Some(title) = title {
                clone_title_entry.set_text(title);
            }
            if let Some(value) = due_in_minutes {
                due_minutes_entry.set_text(&value.to_string());
            }
            if let Some(value) = remind_in_minutes {
                remind_minutes_entry.set_text(&value.to_string());
            }
        }
        RuleAction::CreateItem {
            title,
            body,
            labels,
            pinned,
            status,
            due_in_minutes,
            remind_in_minutes,
        } => {
            create_title_entry.set_text(title);
            create_body_view
                .buffer()
                .set_text(body.as_deref().unwrap_or(""));
            if let Some(labels) = labels {
                create_labels_entry.set_text(&labels.join(", "));
            }
            create_pinned_check.set_active(pinned.unwrap_or(false));
            create_status_drop.set_selected(match status {
                Some(ItemStatus::Note) => 1,
                Some(ItemStatus::Todo) => 2,
                Some(ItemStatus::Done) => 3,
                None => 0,
            });
            if let Some(value) = due_in_minutes {
                due_minutes_entry.set_text(&value.to_string());
            }
            if let Some(value) = remind_in_minutes {
                remind_minutes_entry.set_text(&value.to_string());
            }
        }
        RuleAction::AddLabel { label } | RuleAction::RemoveLabel { label } => {
            label_name_entry.set_text(label);
        }
        RuleAction::Pin => {}
        RuleAction::Notify { message } => {
            if let Some(message) = message {
                notify_message_view.buffer().set_text(message);
            }
        }
    }
    match &write.config.trigger {
        RuleTrigger::LabelAdded { label } => trigger_label_entry.set_text(label),
        RuleTrigger::Schedule { every_minutes } => every_entry.set_text(&every_minutes.to_string()),
        _ => {}
    }
    let condition = &write.config.condition;
    status_drop.set_selected(match condition.status {
        Some(ItemStatus::Note) => 1,
        Some(ItemStatus::Todo) => 2,
        Some(ItemStatus::Done) => 3,
        None => 0,
    });
    let yes_no_index = |value: Option<bool>| match value {
        Some(true) => 1,
        Some(false) => 2,
        None => 0,
    };
    pinned_drop.set_selected(yes_no_index(condition.pinned));
    due_drop.set_selected(yes_no_index(condition.has_due));
    reminder_drop.set_selected(yes_no_index(condition.has_reminder));
    if let Some(label_text) = &condition.label {
        cond_label_entry.set_text(label_text);
    }
    if let Some(text) = &condition.title_contains {
        cond_title_entry.set_text(text);
    }

    let reschedule_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let reschedule_grid = gtk::Grid::new();
    reschedule_grid.set_column_spacing(10);
    reschedule_grid.attach(
        &field_block("Due in (minutes)", &due_minutes_entry),
        0,
        0,
        1,
        1,
    );
    reschedule_grid.attach(
        &field_block("Remind in (minutes)", &remind_minutes_entry),
        1,
        0,
        1,
        1,
    );
    reschedule_box.append(&reschedule_grid);
    reschedule_box.append(&label(
        "At least one delay is required. Delays are relative to when the rule fires; blank fields stay unchanged.",
        "hint-text",
    ));
    action_section.append(&reschedule_box);

    let clone_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
    clone_box.append(&field_block("New title (optional)", &clone_title_entry));
    let clone_grid = gtk::Grid::new();
    clone_grid.set_column_spacing(10);
    clone_grid.attach(
        &field_block("Due in (minutes)", &due_minutes_entry),
        0,
        0,
        1,
        1,
    );
    clone_grid.attach(
        &field_block("Remind in (minutes)", &remind_minutes_entry),
        1,
        0,
        1,
        1,
    );
    clone_box.append(&clone_grid);
    clone_box.append(&label(
        "Copies title, body, labels, and checklist (checklist resets to unchecked). The clone starts as an open task when a delay is set, otherwise as a note.",
        "hint-text",
    ));
    action_section.append(&clone_box);

    let create_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
    create_box.append(&field_block("Title", &create_title_entry));
    create_box.append(&field_block("Note (optional)", &create_body_scroll));
    let create_grid = gtk::Grid::new();
    create_grid.set_column_spacing(10);
    create_grid.set_row_spacing(8);
    create_grid.attach(
        &field_block("Labels (optional)", &create_labels_entry),
        0,
        0,
        1,
        1,
    );
    create_grid.attach(&field_block("Status", &create_status_drop), 1, 0, 1, 1);
    create_box.append(&create_grid);
    let create_delay_grid = gtk::Grid::new();
    create_delay_grid.set_column_spacing(10);
    create_delay_grid.attach(
        &field_block("Due in (minutes)", &due_minutes_entry),
        0,
        0,
        1,
        1,
    );
    create_delay_grid.attach(
        &field_block("Remind in (minutes)", &remind_minutes_entry),
        1,
        0,
        1,
        1,
    );
    create_box.append(&create_delay_grid);
    create_box.append(&create_pinned_check);
    create_box.append(&label(
        "Without a delay or explicit status, created notes start as notes. With a delay and Automatic status, they start as tasks.",
        "hint-text",
    ));
    action_section.append(&create_box);

    let label_box = field_block("Label", &label_name_entry);
    action_section.append(&label_box);

    let pin_hint = label("Pins the note that triggered the rule.", "hint-text");
    action_section.append(&pin_hint);

    let notify_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
    notify_box.append(&field_block("Message (optional)", &notify_scroll));
    notify_box.append(&label(
        "Creates an in-app notification. Use {{title}} to insert the note's title (or the rule name for schedule triggers).",
        "hint-text",
    ));
    action_section.append(&notify_box);
    content.append(&action_section);

    let error_label = gtk::Label::new(None);
    error_label.add_css_class("error-box");
    error_label.set_wrap(true);
    error_label.set_visible(false);
    content.append(&error_label);

    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    footer.set_halign(gtk::Align::End);
    footer.set_margin_top(6);
    let cancel = gtk::Button::with_label("Cancel");
    cancel.add_css_class("flat");
    let submit = gtk::Button::with_label(if is_edit { "Save rule" } else { "Add rule" });
    submit.add_css_class("suggested-action");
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
        if is_edit { "Edit rule" } else { "New rule" },
        &outer,
        620,
        Some(780),
    );

    let action_map: Rc<RefCell<Vec<usize>>> =
        Rc::new(RefCell::new(match trigger_index(&write.config.trigger) {
            3 => SCHEDULE_ACTION_ORDER.to_vec(),
            _ => ALL_ACTION_ORDER.to_vec(),
        }));
    if trigger_index(&write.config.trigger) == 3 {
        let selected = match action_index(&write.config.action) {
            2 => 0,
            6 => 1,
            _ => 0,
        };
        let list = gtk::StringList::new(&[ACTION_LABELS[2], ACTION_LABELS[6]]);
        action_drop.set_model(Some(&list));
        action_drop.set_selected(selected as u32);
    } else {
        action_drop.set_selected(action_index(&write.config.action) as u32);
    }

    let update_visible_fields = {
        let trigger_label_box = trigger_label_box.clone();
        let schedule_box = schedule_box.clone();
        let condition_section = condition_section.clone();
        let reschedule_box = reschedule_box.clone();
        let clone_box = clone_box.clone();
        let create_box = create_box.clone();
        let label_box = label_box.clone();
        let pin_hint = pin_hint.clone();
        let notify_box = notify_box.clone();
        let trigger_drop = trigger_drop.clone();
        let action_drop = action_drop.clone();
        let action_map = action_map.clone();
        Rc::new(move || {
            let trigger = trigger_drop.selected();
            trigger_label_box.set_visible(trigger == 2);
            schedule_box.set_visible(trigger == 3);
            condition_section.set_visible(trigger != 3);
            let action_actual = action_map
                .borrow()
                .get(action_drop.selected() as usize)
                .copied()
                .unwrap_or(5);
            reschedule_box.set_visible(action_actual == 0 || action_actual == 1);
            clone_box.set_visible(action_actual == 1);
            create_box.set_visible(action_actual == 2);
            label_box.set_visible(action_actual == 3 || action_actual == 4);
            pin_hint.set_visible(action_actual == 5);
            notify_box.set_visible(action_actual == 6);
        })
    };

    {
        let action_map = action_map.clone();
        let action_drop = action_drop.clone();
        let update_visible_fields = update_visible_fields.clone();
        let trigger_drop = trigger_drop.clone();
        trigger_drop.clone().connect_selected_notify(move |_| {
            let trigger = trigger_drop.selected();
            let order: &[usize] = if trigger == 3 {
                &SCHEDULE_ACTION_ORDER
            } else {
                &ALL_ACTION_ORDER
            };
            *action_map.borrow_mut() = order.to_vec();
            let labels: Vec<&str> = order.iter().map(|index| ACTION_LABELS[*index]).collect();
            let list = gtk::StringList::new(&labels);
            action_drop.set_model(Some(&list));
            action_drop.set_selected(0);
            update_visible_fields();
        });
    }
    {
        let update_visible_fields = update_visible_fields.clone();
        action_drop.connect_selected_notify(move |_| update_visible_fields());
    }
    update_visible_fields();

    {
        let dialog = dialog.clone();
        cancel.connect_clicked(move |_| {
            dialog.close();
        });
    }
    {
        let sender = sender.clone();
        let dialog = dialog.clone();
        let editing_id = rule.as_ref().map(|rule| rule.id.clone());
        let name_entry = name_entry.clone();
        let enabled_switch = enabled_switch.clone();
        let trigger_drop = trigger_drop.clone();
        let trigger_label_entry = trigger_label_entry.clone();
        let every_entry = every_entry.clone();
        let status_drop = status_drop.clone();
        let pinned_drop = pinned_drop.clone();
        let due_drop = due_drop.clone();
        let reminder_drop = reminder_drop.clone();
        let cond_label_entry = cond_label_entry.clone();
        let cond_title_entry = cond_title_entry.clone();
        let action_drop = action_drop.clone();
        let action_map = action_map.clone();
        let due_minutes_entry = due_minutes_entry.clone();
        let remind_minutes_entry = remind_minutes_entry.clone();
        let clone_title_entry = clone_title_entry.clone();
        let create_title_entry = create_title_entry.clone();
        let create_body_view = create_body_view.clone();
        let create_labels_entry = create_labels_entry.clone();
        let create_status_drop = create_status_drop.clone();
        let create_pinned_check = create_pinned_check.clone();
        let label_name_entry = label_name_entry.clone();
        let notify_message_view = notify_message_view.clone();
        let error_label = error_label.clone();
        submit.connect_clicked(move |_| {
            let show_error = |message: &str| {
                error_label.set_text(message);
                error_label.set_visible(true);
            };
            let name = clean_single_line(&name_entry.text());
            if name.is_empty() {
                show_error("Give the rule a name.");
                return;
            }
            if name.chars().count() > 120 {
                show_error("Rule names can be at most 120 characters.");
                return;
            }
            let trigger = match trigger_drop.selected() {
                0 => RuleTrigger::ItemCompleted,
                1 => RuleTrigger::ItemDue,
                2 => {
                    let label_name = clean_single_line(&trigger_label_entry.text());
                    if label_name.is_empty() {
                        show_error("Enter the label that should trigger this rule.");
                        return;
                    }
                    RuleTrigger::LabelAdded { label: label_name }
                }
                _ => {
                    let raw = every_entry.text().trim().to_owned();
                    match raw.parse::<u32>() {
                        Ok(value) if (1..=43_200).contains(&value) => RuleTrigger::Schedule {
                            every_minutes: value,
                        },
                        _ => {
                            show_error("Schedule interval must be between 1 and 43200 minutes.");
                            return;
                        }
                    }
                }
            };
            let condition = if matches!(trigger, RuleTrigger::Schedule { .. }) {
                RuleCondition::default()
            } else {
                RuleCondition {
                    status: match status_drop.selected() {
                        1 => Some(ItemStatus::Note),
                        2 => Some(ItemStatus::Todo),
                        3 => Some(ItemStatus::Done),
                        _ => None,
                    },
                    has_due: build_condition_value(&due_drop, true),
                    has_reminder: build_condition_value(&reminder_drop, true),
                    label: {
                        let value = cond_label_entry.text().trim().to_owned();
                        (!value.is_empty()).then_some(value)
                    },
                    title_contains: {
                        let value = cond_title_entry.text().trim().to_owned();
                        (!value.is_empty()).then_some(value)
                    },
                    pinned: build_condition_value(&pinned_drop, true),
                }
            };
            let action_index_value = action_map
                .borrow()
                .get(action_drop.selected() as usize)
                .copied()
                .unwrap_or(5);
            let due_minutes = match parse_optional_u32(&due_minutes_entry.text(), "Due delay") {
                Ok(value) => value,
                Err(message) => {
                    show_error(&message);
                    return;
                }
            };
            let remind_minutes =
                match parse_optional_u32(&remind_minutes_entry.text(), "Reminder delay") {
                    Ok(value) => value,
                    Err(message) => {
                        show_error(&message);
                        return;
                    }
                };
            let action = match action_index_value {
                0 => {
                    if due_minutes.is_none() && remind_minutes.is_none() {
                        show_error("Reschedule needs a due delay, a reminder delay, or both.");
                        return;
                    }
                    RuleAction::Reschedule {
                        due_in_minutes: due_minutes,
                        remind_in_minutes: remind_minutes,
                    }
                }
                1 => RuleAction::CloneItem {
                    title: {
                        let value = clone_title_entry.text().trim().to_owned();
                        (!value.is_empty()).then_some(value)
                    },
                    due_in_minutes: due_minutes,
                    remind_in_minutes: remind_minutes,
                },
                2 => {
                    let title = clean_single_line(&create_title_entry.text());
                    if title.is_empty() {
                        show_error("Enter a title for the note this rule creates.");
                        return;
                    }
                    let buffer = create_body_view.buffer();
                    let body = buffer
                        .text(&buffer.start_iter(), &buffer.end_iter(), true)
                        .to_string();
                    let body = (!body.trim().is_empty()).then_some(body);
                    let labels_text = create_labels_entry.text();
                    let labels = parse_labels(&labels_text, &[]);
                    if labels.len() > MAX_LABELS {
                        show_error("A note can have at most 20 labels.");
                        return;
                    }
                    let pinned = create_pinned_check.is_active();
                    let status = match create_status_drop.selected() {
                        1 => Some(ItemStatus::Note),
                        2 => Some(ItemStatus::Todo),
                        3 => Some(ItemStatus::Done),
                        _ => None,
                    };
                    RuleAction::CreateItem {
                        title,
                        body,
                        labels: Some(labels),
                        pinned: Some(pinned),
                        status,
                        due_in_minutes: due_minutes,
                        remind_in_minutes: remind_minutes,
                    }
                }
                3 => {
                    let label_name = clean_single_line(&label_name_entry.text());
                    if label_name.is_empty() {
                        show_error("Enter a label for this action.");
                        return;
                    }
                    RuleAction::AddLabel { label: label_name }
                }
                4 => {
                    let label_name = clean_single_line(&label_name_entry.text());
                    if label_name.is_empty() {
                        show_error("Enter a label for this action.");
                        return;
                    }
                    RuleAction::RemoveLabel { label: label_name }
                }
                5 => RuleAction::Pin,
                _ => {
                    let buffer = notify_message_view.buffer();
                    let message = buffer
                        .text(&buffer.start_iter(), &buffer.end_iter(), true)
                        .to_string();
                    RuleAction::Notify {
                        message: (!message.trim().is_empty()).then_some(message),
                    }
                }
            };
            let rule_write = normalize_rule_write(&RuleWrite {
                name,
                enabled: Some(enabled_switch.is_active()),
                config: RuleConfig {
                    trigger,
                    condition,
                    action,
                },
            });
            let mut normalized = rule_write;
            if let Err(error) = normalized.normalize_and_validate() {
                show_error(&error.message);
                return;
            }
            if let Some(id) = &editing_id {
                send_command(
                    &sender,
                    Command::UpdateRule {
                        id: id.clone(),
                        write: normalized,
                    },
                );
            } else {
                send_command(&sender, Command::CreateRule(normalized));
            }
            dialog.close();
        });
    }

    dialog.present(Some(window));
}
