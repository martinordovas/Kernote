//! Notes stream: quick capture, label/archive chips, and Keep-style cards.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use chrono::Utc;
use gtk::prelude::*;
use kernote_core::{ChecklistEntry, Item, ItemStatus, ItemWrite, LabelColor, ReminderWeekday};
use kernote_desktop_core::normalize::{
    clean_single_line, item_write_has_content, local_utc_offset_minutes, new_id,
    next_local_reminder_for_weekdays, normalize_item_write, parse_labels, truncate_chars,
    MAX_CHECKLIST_ENTRIES, MAX_LABELS,
};
use kernote_desktop_core::ClientSnapshot;
use libadwaita as adw;

use super::date_time::DateTimePicker;
use super::item_card::build_item_card;
use super::util::{label, send_command, weekday_order, weekday_short};
use crate::service::Command;

#[derive(Default)]
struct NotesFilter {
    label: Option<String>,
    archived: bool,
}

#[derive(Clone)]
struct QuickCapture {
    root: gtk::Box,
    sender: async_channel::Sender<Command>,
    global_colors: Rc<RefCell<BTreeMap<String, LabelColor>>>,
    body_view: gtk::TextView,
    task_toggle: gtk::ToggleButton,
    reminder_toggle: gtk::ToggleButton,
    reminder_section: gtk::Box,
    reminder_clear: gtk::Button,
    remind_picker: DateTimePicker,
    weekday_buttons: Vec<(ReminderWeekday, gtk::ToggleButton)>,
    checklist_toggle: gtk::ToggleButton,
    checklist_section: gtk::Box,
    checklist_state: Rc<RefCell<Vec<ChecklistEntry>>>,
    checklist_list: gtk::Box,
    new_checklist: gtk::Entry,
    labels_toggle: gtk::ToggleButton,
    labels_section: gtk::Box,
    labels_close: gtk::Button,
    labels_entry: gtk::Entry,
    error_label: gtk::Label,
    save_button: gtk::Button,
}

fn chip_toggle(text: &str, icon_name: Option<&str>) -> gtk::ToggleButton {
    let button = gtk::ToggleButton::new();
    button.add_css_class("chip");
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    if let Some(icon_name) = icon_name {
        let icon = gtk::Image::from_icon_name(icon_name);
        icon.set_pixel_size(16);
        content.append(&icon);
    }
    content.append(&gtk::Label::new(Some(text)));
    button.set_child(Some(&content));
    button.connect_toggled(|button| {
        if button.is_active() {
            button.add_css_class("chip-active");
        } else {
            button.remove_css_class("chip-active");
        }
    });
    button
}

impl QuickCapture {
    fn new(
        sender: &async_channel::Sender<Command>,
        window: &adw::ApplicationWindow,
        global_colors: Rc<RefCell<BTreeMap<String, LabelColor>>>,
    ) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 10);
        root.add_css_class("quick-capture");

        let body_view = gtk::TextView::new();
        body_view.set_wrap_mode(gtk::WrapMode::WordChar);
        body_view.set_accepts_tab(false);
        body_view.set_top_margin(4);
        body_view.set_bottom_margin(4);
        body_view.set_left_margin(2);
        body_view.set_right_margin(2);
        let body_placeholder = gtk::Label::new(Some("Take a note…"));
        body_placeholder.add_css_class("hint-text");
        body_placeholder.set_halign(gtk::Align::Start);
        body_placeholder.set_valign(gtk::Align::Start);
        body_placeholder.set_margin_start(4);
        body_placeholder.set_margin_top(4);
        let body_overlay = gtk::Overlay::new();
        body_overlay.set_child(Some(&body_view));
        body_overlay.add_overlay(&body_placeholder);
        {
            let placeholder = body_placeholder.clone();
            body_view.buffer().connect_changed(move |buffer| {
                placeholder.set_visible(
                    buffer
                        .text(&buffer.start_iter(), &buffer.end_iter(), true)
                        .is_empty(),
                );
            });
        }
        body_overlay.set_size_request(-1, 64);
        root.append(&body_overlay);

        let reminder_section = gtk::Box::new(gtk::Orientation::Vertical, 8);
        reminder_section.add_css_class("subtle-box");
        reminder_section.set_visible(false);
        let reminder_header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let reminder_title = label("Remind me", "note-body");
        reminder_title.set_hexpand(true);
        let reminder_clear = gtk::Button::from_icon_name("window-close-symbolic");
        reminder_clear.add_css_class("flat");
        reminder_header.append(&reminder_title);
        reminder_header.append(&reminder_clear);
        reminder_section.append(&reminder_header);
        let remind_picker = DateTimePicker::new("Pick date and time");
        reminder_section.append(&remind_picker.widget);
        let weekdays_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        weekdays_row.set_halign(gtk::Align::Start);
        let mut weekday_buttons = Vec::new();
        for day in weekday_order() {
            let button = gtk::ToggleButton::with_label(weekday_short(day));
            button.add_css_class("weekday-button");
            weekdays_row.append(&button);
            weekday_buttons.push((day, button));
        }
        reminder_section.append(&weekdays_row);
        let reminder_hint = label(
            "Leave weekdays empty for a one-time reminder, or pick days to repeat weekly.",
            "hint-text",
        );
        reminder_hint.set_wrap(true);
        reminder_section.append(&reminder_hint);
        root.append(&reminder_section);

        let checklist_section = gtk::Box::new(gtk::Orientation::Vertical, 8);
        checklist_section.add_css_class("subtle-box");
        checklist_section.set_visible(false);
        let checklist_list = gtk::Box::new(gtk::Orientation::Vertical, 4);
        checklist_section.append(&checklist_list);
        let new_checklist = gtk::Entry::new();
        new_checklist.set_placeholder_text(Some("Add a checklist item"));
        new_checklist.set_max_length(500);
        let add_checklist = gtk::Button::with_label("Add");
        add_checklist.add_css_class("pill");
        let checklist_add_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        checklist_add_row.append(&new_checklist);
        checklist_add_row.append(&add_checklist);
        checklist_section.append(&checklist_add_row);
        root.append(&checklist_section);

        let labels_section = gtk::Box::new(gtk::Orientation::Vertical, 8);
        labels_section.add_css_class("subtle-box");
        labels_section.set_visible(false);
        let labels_header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let labels_title = label("Labels", "note-body");
        labels_title.set_hexpand(true);
        let labels_close = gtk::Button::from_icon_name("window-close-symbolic");
        labels_close.add_css_class("flat");
        labels_header.append(&labels_title);
        labels_header.append(&labels_close);
        labels_section.append(&labels_header);
        let labels_entry = gtk::Entry::new();
        labels_entry.set_placeholder_text(Some("work, errands"));
        labels_section.append(&labels_entry);
        let labels_hint = label("Separate labels with commas. Up to 20 labels.", "hint-text");
        labels_section.append(&labels_hint);
        root.append(&labels_section);

        let error_label = gtk::Label::new(None);
        error_label.add_css_class("error-box");
        error_label.set_wrap(true);
        error_label.set_visible(false);
        root.append(&error_label);

        let footer = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let task_toggle = chip_toggle("Task", Some("checkbox-checked-symbolic"));
        let reminder_toggle = chip_toggle(
            "Reminder",
            Some("preferences-system-notifications-symbolic"),
        );
        let checklist_toggle = chip_toggle("Checklist", Some("view-list-symbolic"));
        let labels_toggle = chip_toggle("Labels", Some("tag-symbolic"));
        footer.append(&task_toggle);
        footer.append(&reminder_toggle);
        footer.append(&checklist_toggle);
        footer.append(&labels_toggle);
        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        footer.append(&spacer);
        let save_button = gtk::Button::with_label("Save");
        save_button.add_css_class("suggested-action");
        footer.append(&save_button);
        root.append(&footer);

        let capture = Self {
            root,
            sender: sender.clone(),
            global_colors,
            body_view,
            task_toggle,
            reminder_toggle,
            reminder_section,
            reminder_clear,
            remind_picker,
            weekday_buttons,
            checklist_toggle,
            checklist_section,
            checklist_state: Rc::new(RefCell::new(Vec::new())),
            checklist_list,
            new_checklist,
            labels_toggle,
            labels_section,
            labels_close,
            labels_entry,
            error_label,
            save_button,
        };

        // Section toggles.
        {
            let capture = capture.clone();
            capture.reminder_toggle.connect_toggled(move |button| {
                let active = button.is_active();
                capture.reminder_section.set_visible(active);
                if !active {
                    capture.remind_picker.set_value(None);
                    for (_, weekday) in &capture.weekday_buttons {
                        weekday.set_active(false);
                    }
                }
            });
        }
        {
            let capture = capture.clone();
            capture.checklist_toggle.connect_toggled(move |button| {
                capture.checklist_section.set_visible(button.is_active());
            });
        }
        {
            let capture = capture.clone();
            capture
                .labels_toggle
                .clone()
                .connect_toggled(move |button| {
                    let active = button.is_active();
                    capture.labels_section.set_visible(active);
                    if !active {
                        capture.labels_entry.set_text("");
                    }
                });
        }
        {
            let capture = capture.clone();
            capture.labels_close.clone().connect_clicked(move |_| {
                capture.labels_toggle.set_active(false);
            });
        }
        {
            let capture = capture.clone();
            capture.reminder_clear.clone().connect_clicked(move |_| {
                capture.remind_picker.set_value(None);
                for (_, weekday) in &capture.weekday_buttons {
                    weekday.set_active(false);
                }
            });
        }
        // Weekday toggles pick a default reminder when empty.
        for (_, button) in &capture.weekday_buttons {
            let capture = capture.clone();
            button.connect_toggled(move |_| {
                let selected: Vec<ReminderWeekday> = weekday_order()
                    .into_iter()
                    .filter(|day| {
                        capture
                            .weekday_buttons
                            .iter()
                            .any(|(candidate, button)| candidate == day && button.is_active())
                    })
                    .collect();
                if !selected.is_empty() && capture.remind_picker.value().is_none() {
                    capture
                        .remind_picker
                        .set_value(Some(next_local_reminder_for_weekdays(
                            &selected,
                            Utc::now(),
                        )));
                }
            });
        }

        // Checklist add.
        {
            let capture_add = capture.clone();
            let add = Rc::new(move || {
                let text =
                    truncate_chars(&clean_single_line(&capture_add.new_checklist.text()), 500);
                if text.is_empty() {
                    return;
                }
                if capture_add.checklist_state.borrow().len() >= MAX_CHECKLIST_ENTRIES {
                    capture_add
                        .error_label
                        .set_text("A checklist can have at most 100 items.");
                    capture_add.error_label.set_visible(true);
                    return;
                }
                let entry = ChecklistEntry {
                    id: new_id(),
                    text: text.clone(),
                    done: false,
                };
                capture_add.checklist_state.borrow_mut().push(entry);
                capture_add.render_checklist();
                capture_add.new_checklist.set_text("");
                capture_add.error_label.set_visible(false);
                capture_add.update_save_sensitivity();
            });
            let add_click = add.clone();
            add_checklist.connect_clicked(move |_| add_click());
            capture.new_checklist.connect_activate(move |_| add());
        }

        // Save sensitivity.
        {
            let capture = capture.clone();
            capture.body_view.buffer().connect_changed(move |_| {
                capture.update_save_sensitivity();
            });
        }
        {
            let capture = capture.clone();
            capture.new_checklist.clone().connect_changed(move |_| {
                capture.update_save_sensitivity();
            });
        }

        // Ctrl/Cmd+Enter saves from the note body.
        {
            let capture_key = capture.clone();
            let controller = gtk::EventControllerKey::new();
            controller.set_propagation_phase(gtk::PropagationPhase::Capture);
            controller.connect_key_pressed(move |_, key, _, state| {
                if (state.contains(gtk::gdk::ModifierType::CONTROL_MASK)
                    || state.contains(gtk::gdk::ModifierType::META_MASK))
                    && (key == gtk::gdk::Key::Return || key == gtk::gdk::Key::KP_Enter)
                {
                    capture_key.save();
                    gtk::glib::Propagation::Stop
                } else {
                    gtk::glib::Propagation::Proceed
                }
            });
            capture.body_view.add_controller(controller);
        }
        // Save button.
        {
            let capture = capture.clone();
            capture
                .save_button
                .clone()
                .connect_clicked(move |_| capture.save());
        }
        let _ = window;
        capture.update_save_sensitivity();
        capture
    }

    fn render_checklist(&self) {
        while let Some(child) = self.checklist_list.first_child() {
            self.checklist_list.remove(&child);
        }
        for entry in self.checklist_state.borrow().clone() {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let bullet = label("•", "hint-text");
            let text = label(&entry.text, "note-body");
            text.set_hexpand(true);
            text.set_wrap(true);
            let remove = gtk::Button::from_icon_name("window-close-symbolic");
            remove.add_css_class("flat");
            let id = entry.id.clone();
            let capture = self.clone();
            remove.connect_clicked(move |_| {
                capture
                    .checklist_state
                    .borrow_mut()
                    .retain(|entry| entry.id != id);
                capture.render_checklist();
                capture.update_save_sensitivity();
            });
            row.append(&bullet);
            row.append(&text);
            row.append(&remove);
            self.checklist_list.append(&row);
        }
    }

    fn has_body(&self) -> bool {
        let buffer = self.body_view.buffer();
        !buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), true)
            .trim()
            .is_empty()
    }

    fn update_save_sensitivity(&self) {
        let can_save = self.has_body()
            || !self.checklist_state.borrow().is_empty()
            || (self.checklist_toggle.is_active() && !self.new_checklist.text().trim().is_empty());
        self.save_button.set_sensitive(can_save);
    }

    fn save(&self) {
        let mut checklist = self.checklist_state.borrow().clone();
        if self.checklist_toggle.is_active() {
            let pending = truncate_chars(&clean_single_line(&self.new_checklist.text()), 500);
            if !pending.is_empty() {
                if checklist.len() >= MAX_CHECKLIST_ENTRIES {
                    self.error_label
                        .set_text("A checklist can have at most 100 items.");
                    self.error_label.set_visible(true);
                    return;
                }
                checklist.push(ChecklistEntry {
                    id: new_id(),
                    text: pending,
                    done: false,
                });
            }
        }
        let labels = if self.labels_toggle.is_active() {
            parse_labels(&self.labels_entry.text(), &[])
        } else {
            Vec::new()
        };
        if labels.len() > MAX_LABELS {
            self.error_label
                .set_text("An item can have at most 20 labels.");
            self.error_label.set_visible(true);
            return;
        }
        let mut colors = BTreeMap::new();
        {
            let global = self.global_colors.borrow();
            for label_name in &labels {
                let key = label_name.to_lowercase();
                if let Some(color) = global.get(&key) {
                    colors.insert(key, *color);
                }
            }
        }
        let remind_at = if self.reminder_toggle.is_active() {
            self.remind_picker.value()
        } else {
            None
        };
        let weekdays: Vec<ReminderWeekday> = if remind_at.is_some() {
            weekday_order()
                .into_iter()
                .filter(|day| {
                    self.weekday_buttons
                        .iter()
                        .any(|(candidate, button)| candidate == day && button.is_active())
                })
                .collect()
        } else {
            Vec::new()
        };
        let offset = remind_at.map(local_utc_offset_minutes);
        let body = {
            let buffer = self.body_view.buffer();
            buffer
                .text(&buffer.start_iter(), &buffer.end_iter(), true)
                .to_string()
        };
        let write = ItemWrite {
            title: None,
            body: (!body.trim().is_empty()).then_some(body),
            status: Some(if self.task_toggle.is_active() {
                ItemStatus::Todo
            } else {
                ItemStatus::Note
            }),
            pinned: Some(false),
            archived: Some(false),
            labels: Some(labels),
            label_colors: Some(colors),
            checklist: Some(checklist),
            due_at: None,
            remind_at,
            remind_weekdays: Some(weekdays),
            remind_utc_offset_minutes: offset,
            recurrence: Some(kernote_core::Recurrence::None),
        };
        let normalized = normalize_item_write(&write);
        if !item_write_has_content(&normalized) {
            self.error_label
                .set_text("Write a note or add a checklist item first.");
            self.error_label.set_visible(true);
            return;
        }
        send_command(&self.sender, Command::CreateItem(normalized));
        self.reset();
    }

    fn reset(&self) {
        self.body_view.buffer().set_text("");
        self.task_toggle.set_active(false);
        self.reminder_toggle.set_active(false);
        self.checklist_toggle.set_active(false);
        self.labels_toggle.set_active(false);
        self.remind_picker.set_value(None);
        for (_, button) in &self.weekday_buttons {
            button.set_active(false);
        }
        self.checklist_state.borrow_mut().clear();
        self.render_checklist();
        self.new_checklist.set_text("");
        self.labels_entry.set_text("");
        self.error_label.set_visible(false);
        self.update_save_sensitivity();
        self.body_view.grab_focus();
    }
}

struct NotesState {
    window: adw::ApplicationWindow,
    sender: async_channel::Sender<Command>,
    search: Rc<RefCell<String>>,
    filter: RefCell<NotesFilter>,
    snapshot: RefCell<ClientSnapshot>,
    filters_flow: gtk::FlowBox,
    items_area: gtk::Box,
    completed_open: Cell<bool>,
    initialized: Cell<bool>,
    label_colors: Rc<RefCell<BTreeMap<String, LabelColor>>>,
}

pub struct NotesPage {
    pub root: gtk::ScrolledWindow,
    state: Rc<NotesState>,
}

impl NotesPage {
    pub fn new(
        window: &adw::ApplicationWindow,
        sender: &async_channel::Sender<Command>,
        search: Rc<RefCell<String>>,
    ) -> Self {
        let label_colors: Rc<RefCell<BTreeMap<String, LabelColor>>> =
            Rc::new(RefCell::new(BTreeMap::new()));
        let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
        content.set_margin_top(16);
        content.set_margin_bottom(24);
        content.set_margin_start(16);
        content.set_margin_end(16);

        let quick = QuickCapture::new(sender, window, label_colors.clone());
        content.append(&quick.root);

        let filters_flow = gtk::FlowBox::new();
        filters_flow.set_selection_mode(gtk::SelectionMode::None);
        filters_flow.set_homogeneous(false);
        filters_flow.set_max_children_per_line(40);
        filters_flow.set_min_children_per_line(1);
        filters_flow.set_column_spacing(6);
        filters_flow.set_row_spacing(6);
        content.append(&filters_flow);

        let items_area = gtk::Box::new(gtk::Orientation::Vertical, 12);
        content.append(&items_area);

        let clamp = adw::Clamp::new();
        clamp.set_maximum_size(1120);
        clamp.set_tightening_threshold(900);
        clamp.set_child(Some(&content));

        let scroll = gtk::ScrolledWindow::new();
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.set_child(Some(&clamp));

        let state = Rc::new(NotesState {
            window: window.clone(),
            sender: sender.clone(),
            search,
            filter: RefCell::new(NotesFilter::default()),
            snapshot: RefCell::new(ClientSnapshot::default()),
            filters_flow,
            items_area,
            completed_open: Cell::new(false),
            initialized: Cell::new(false),
            label_colors,
        });
        Self {
            root: scroll,
            state,
        }
    }

    pub fn refresh(&self, snapshot: &ClientSnapshot) {
        let changed = !self.state.initialized.get() || {
            let previous = self.state.snapshot.borrow();
            previous.items != snapshot.items || previous.label_colors != snapshot.label_colors
        };
        *self.state.snapshot.borrow_mut() = snapshot.clone();
        *self.state.label_colors.borrow_mut() = snapshot.label_colors.clone();
        self.state.initialized.set(true);
        if changed {
            rebuild(self.state.clone());
        }
    }

    pub fn refresh_from_cached(&self) {
        rebuild(self.state.clone());
    }

    pub fn set_label(&self, label_name: Option<String>) {
        let mut filter = self.state.filter.borrow_mut();
        filter.label = label_name;
        filter.archived = false;
        drop(filter);
        rebuild(self.state.clone());
    }
}

fn chip_button(label_text: &str, count: Option<usize>, active: bool) -> gtk::Button {
    let button = gtk::Button::new();
    button.add_css_class("chip");
    if active {
        button.add_css_class("chip-active");
    }
    let box_ = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    box_.append(&gtk::Label::new(Some(label_text)));
    if let Some(count) = count {
        let count_label = gtk::Label::new(Some(&count.to_string()));
        count_label.add_css_class("chip-count");
        box_.append(&count_label);
    }
    button.set_child(Some(&box_));
    button
}

fn rebuild(state: Rc<NotesState>) {
    let snapshot = state.snapshot.borrow().clone();
    let query = state.search.borrow().trim().to_lowercase();
    let filter_label = state.filter.borrow().label.clone();
    let archived_mode = state.filter.borrow().archived;

    // Filter chips.
    while let Some(child) = state.filters_flow.first_child() {
        state.filters_flow.remove(&child);
    }
    let non_archived: Vec<&Item> = snapshot
        .items
        .iter()
        .filter(|item| !item.archived)
        .collect();
    let active_count = non_archived
        .iter()
        .filter(|item| item.status != ItemStatus::Done)
        .count();
    let archived_count = snapshot.items.iter().filter(|item| item.archived).count();

    let all_chip = chip_button(
        "All",
        Some(active_count),
        filter_label.is_none() && !archived_mode,
    );
    {
        let state = state.clone();
        all_chip.connect_clicked(move |_| {
            *state.filter.borrow_mut() = NotesFilter::default();
            rebuild(state.clone());
        });
    }
    state.filters_flow.insert(&all_chip, -1);

    let mut label_counts: BTreeMap<String, (String, usize)> = BTreeMap::new();
    for item in &snapshot.items {
        if item.archived {
            continue;
        }
        for label_name in &item.labels {
            let key = label_name.to_lowercase();
            let entry = label_counts
                .entry(key)
                .or_insert_with(|| (label_name.clone(), 0));
            entry.1 += 1;
        }
    }
    let mut labels_sorted: Vec<(String, String, usize)> = label_counts
        .into_iter()
        .map(|(key, (name, count))| (key, name, count))
        .collect();
    labels_sorted.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
    });
    for (key, name, count) in labels_sorted {
        let active = filter_label
            .as_deref()
            .is_some_and(|selected| selected.to_lowercase() == key);
        let chip = chip_button(&format!("#{name}"), Some(count), active && !archived_mode);
        let selected_name = name.clone();
        let state_click = state.clone();
        let key_click = key.clone();
        chip.connect_clicked(move |_| {
            let mut filter = state_click.filter.borrow_mut();
            if filter.label.as_deref().map(str::to_lowercase) == Some(key_click.clone())
                && !filter.archived
            {
                filter.label = None;
            } else {
                filter.label = Some(selected_name.clone());
                filter.archived = false;
            }
            drop(filter);
            rebuild(state_click.clone());
        });
        state.filters_flow.insert(&chip, -1);
    }
    if archived_count > 0 || archived_mode {
        let chip = chip_button("Archived", Some(archived_count), archived_mode);
        let state_click = state.clone();
        chip.connect_clicked(move |_| {
            let mut filter = state_click.filter.borrow_mut();
            filter.archived = !filter.archived;
            filter.label = None;
            drop(filter);
            rebuild(state_click.clone());
        });
        state.filters_flow.insert(&chip, -1);
    }

    // Filtered items.
    let filtered: Vec<Item> = snapshot
        .items
        .iter()
        .filter(|item| item.archived == archived_mode)
        .filter(|item| {
            filter_label.as_deref().map_or(true, |wanted| {
                let wanted = wanted.to_lowercase();
                item.labels
                    .iter()
                    .any(|label_name| label_name.to_lowercase() == wanted)
            })
        })
        .filter(|item| {
            if query.is_empty() {
                return true;
            }
            let mut haystack = String::new();
            if let Some(title) = &item.title {
                haystack.push_str(title);
                haystack.push('\n');
            }
            if let Some(body) = &item.body {
                haystack.push_str(body);
                haystack.push('\n');
            }
            haystack.push_str(&item.labels.join("\n"));
            haystack.push('\n');
            for entry in &item.checklist {
                haystack.push_str(&entry.text);
                haystack.push('\n');
            }
            haystack.to_lowercase().contains(&query)
        })
        .cloned()
        .collect();

    let mut open_items: Vec<Item> = filtered
        .iter()
        .filter(|item| archived_mode || item.status != ItemStatus::Done)
        .cloned()
        .collect();
    open_items.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| b.updated_at.cmp(&a.updated_at))
            .then_with(|| a.id.cmp(&b.id))
    });
    let mut completed_items: Vec<Item> = if archived_mode {
        Vec::new()
    } else {
        filtered
            .iter()
            .filter(|item| item.status == ItemStatus::Done)
            .cloned()
            .collect()
    };
    completed_items.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| a.id.cmp(&b.id))
    });

    while let Some(child) = state.items_area.first_child() {
        state.items_area.remove(&child);
    }

    if !open_items.is_empty() {
        let flow = gtk::FlowBox::new();
        flow.set_selection_mode(gtk::SelectionMode::None);
        flow.set_homogeneous(false);
        flow.set_max_children_per_line(3);
        flow.set_min_children_per_line(1);
        flow.set_column_spacing(12);
        flow.set_row_spacing(12);
        flow.set_valign(gtk::Align::Start);
        for item in &open_items {
            let card = build_item_card(item, &snapshot, &state.window, &state.sender, true);
            flow.insert(&card, -1);
        }
        state.items_area.append(&flow);
    }

    if !completed_items.is_empty() {
        let expander = gtk::Expander::new(Some(&format!("Completed ({})", completed_items.len())));
        expander.set_expanded(state.completed_open.get());
        let flow = gtk::FlowBox::new();
        flow.set_selection_mode(gtk::SelectionMode::None);
        flow.set_homogeneous(false);
        flow.set_max_children_per_line(3);
        flow.set_min_children_per_line(1);
        flow.set_column_spacing(12);
        flow.set_row_spacing(12);
        for item in &completed_items {
            let card = build_item_card(item, &snapshot, &state.window, &state.sender, true);
            flow.insert(&card, -1);
        }
        expander.set_child(Some(&flow));
        {
            let completed_open = state.completed_open.clone();
            expander.connect_expanded_notify(move |expander| {
                completed_open.set(expander.is_expanded());
            });
        }
        state.items_area.append(&expander);
    }

    if open_items.is_empty() && completed_items.is_empty() {
        let empty = gtk::Box::new(gtk::Orientation::Vertical, 8);
        empty.add_css_class("subtle-box");
        empty.set_halign(gtk::Align::Center);
        empty.set_margin_top(28);
        empty.set_margin_bottom(28);
        empty.set_margin_start(32);
        empty.set_margin_end(32);
        let icon = gtk::Image::from_icon_name("x-office-document-symbolic");
        icon.set_pixel_size(36);
        icon.set_halign(gtk::Align::Center);
        empty.append(&icon);
        let has_filter = filter_label.is_some() || !query.is_empty();
        let (title, body) = if archived_mode && !has_filter {
            ("Archive is empty", "Notes you archive are kept here.")
        } else if has_filter {
            (
                "No matching notes",
                "Try a different search, label, or archive view.",
            )
        } else {
            (
                "Nothing here yet",
                "Capture a thought, task, or reminder above.",
            )
        };
        let title_label = label(title, "section-title");
        title_label.set_halign(gtk::Align::Center);
        let body_label = label(body, "hint-text");
        body_label.set_halign(gtk::Align::Center);
        body_label.set_justify(gtk::Justification::Center);
        body_label.set_wrap(true);
        body_label.set_max_width_chars(46);
        empty.append(&title_label);
        empty.append(&body_label);
        if archived_mode || has_filter {
            let clear = gtk::Button::with_label("Clear filters");
            clear.add_css_class("pill");
            clear.set_halign(gtk::Align::Center);
            let state = state.clone();
            clear.connect_clicked(move |_| {
                *state.filter.borrow_mut() = NotesFilter::default();
                state.search.borrow_mut().clear();
                rebuild(state.clone());
            });
            empty.append(&clear);
        }
        state.items_area.append(&empty);
    }
}
