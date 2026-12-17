//! Formatting and small helpers shared by the native views.

use chrono::{DateTime, Datelike, Local, Timelike, Utc};
use gtk::prelude::*;
use kernote_core::{
    Item, ItemStatus, LabelColor, Recurrence, ReminderWeekday, RuleAction, RuleCondition,
    RuleConfig, RuleTrigger, ThemePreference, UserPublic,
};

use crate::service::Command;

pub type RefreshHolder = std::rc::Rc<std::cell::RefCell<Option<std::rc::Rc<dyn Fn()>>>>;

pub fn send_command(sender: &async_channel::Sender<Command>, command: Command) {
    let _ = sender.send_blocking(command);
}

pub fn label(text: &str, css_class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    if !css_class.is_empty() {
        label.add_css_class(css_class);
    }
    label
}

pub fn page_heading(title: &str, subtitle: Option<&str>) -> gtk::Box {
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 4);
    box_.append(&label(title, "page-title"));
    if let Some(subtitle) = subtitle {
        let subtitle_label = label(subtitle, "page-subtitle");
        subtitle_label.set_wrap(true);
        box_.append(&subtitle_label);
    }
    box_
}

pub fn item_title(item: &Item) -> String {
    item.title
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            item.body
                .as_deref()
                .and_then(|body| body.lines().next())
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "Untitled item".into())
}

pub fn status_label(status: ItemStatus) -> &'static str {
    match status {
        ItemStatus::Note => "Note",
        ItemStatus::Todo => "To-do",
        ItemStatus::Done => "Done",
    }
}

pub fn recurrence_label(recurrence: Recurrence) -> &'static str {
    match recurrence {
        Recurrence::None => "",
        Recurrence::Daily => "Daily",
        Recurrence::Weekly => "Weekly",
        Recurrence::Monthly => "Monthly",
    }
}

pub fn theme_label(theme: ThemePreference) -> &'static str {
    match theme {
        ThemePreference::System => "System",
        ThemePreference::Light => "Light",
        ThemePreference::Dark => "Dark",
    }
}

pub fn accent_label(accent: kernote_core::AccentColor) -> &'static str {
    match accent {
        kernote_core::AccentColor::Emerald => "Emerald",
        kernote_core::AccentColor::Blue => "Ocean",
        kernote_core::AccentColor::Violet => "Violet",
        kernote_core::AccentColor::Rose => "Rose",
        kernote_core::AccentColor::Amber => "Amber",
    }
}

pub fn month_abbr(month: u32) -> &'static str {
    match month {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        _ => "Dec",
    }
}

pub fn format_compact_datetime(value: Option<DateTime<Utc>>) -> String {
    let Some(value) = value else {
        return String::new();
    };
    let local = value.with_timezone(&Local);
    let now = Local::now();
    let clock = format!("{:02}:{:02}", local.hour(), local.minute());
    let today = now.date_naive();
    let date = local.date_naive();
    if date == today {
        return format!("Today {clock}");
    }
    if date == today + chrono::Duration::days(1) {
        return format!("Tomorrow {clock}");
    }
    if date == today - chrono::Duration::days(1) {
        return format!("Yesterday {clock}");
    }
    if local.year() == now.year() {
        format!("{} {}, {clock}", month_abbr(local.month()), local.day())
    } else {
        format!(
            "{} {}, {} {clock}",
            month_abbr(local.month()),
            local.day(),
            local.year()
        )
    }
}

pub fn weekday_short(day: ReminderWeekday) -> &'static str {
    match day {
        ReminderWeekday::Mon => "Mon",
        ReminderWeekday::Tue => "Tue",
        ReminderWeekday::Wed => "Wed",
        ReminderWeekday::Thu => "Thu",
        ReminderWeekday::Fri => "Fri",
        ReminderWeekday::Sat => "Sat",
        ReminderWeekday::Sun => "Sun",
    }
}

pub fn weekday_order() -> [ReminderWeekday; 7] {
    [
        ReminderWeekday::Mon,
        ReminderWeekday::Tue,
        ReminderWeekday::Wed,
        ReminderWeekday::Thu,
        ReminderWeekday::Fri,
        ReminderWeekday::Sat,
        ReminderWeekday::Sun,
    ]
}

pub fn format_weekday_list(days: &[ReminderWeekday]) -> String {
    if days.is_empty() {
        return String::new();
    }
    if days.len() == 7 {
        return "Every day".into();
    }
    let mut ordered: Vec<ReminderWeekday> = weekday_order()
        .into_iter()
        .filter(|day| days.contains(day))
        .collect();
    ordered.sort_by_key(|day| {
        weekday_order()
            .iter()
            .position(|candidate| candidate == day)
            .unwrap_or(0)
    });
    ordered
        .into_iter()
        .map(weekday_short)
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn format_delay(minutes: u32) -> String {
    if minutes % 1440 == 0 {
        let days = minutes / 1440;
        return if days == 1 {
            "1 day".into()
        } else {
            format!("{days} days")
        };
    }
    if minutes % 60 == 0 {
        let hours = minutes / 60;
        return if hours == 1 {
            "1 hour".into()
        } else {
            format!("{hours} hours")
        };
    }
    if minutes == 1 {
        "1 minute".into()
    } else {
        format!("{minutes} minutes")
    }
}

pub fn label_color_class(color: Option<LabelColor>) -> &'static str {
    match color {
        Some(LabelColor::Red) => "label-red",
        Some(LabelColor::Orange) => "label-orange",
        Some(LabelColor::Amber) => "label-amber",
        Some(LabelColor::Green) => "label-green",
        Some(LabelColor::Teal) => "label-teal",
        Some(LabelColor::Blue) => "label-blue",
        Some(LabelColor::Violet) => "label-violet",
        Some(LabelColor::Rose) => "label-rose",
        None => "",
    }
}

pub fn label_color_name(color: LabelColor) -> &'static str {
    match color {
        LabelColor::Red => "Red",
        LabelColor::Orange => "Orange",
        LabelColor::Amber => "Amber",
        LabelColor::Green => "Green",
        LabelColor::Teal => "Teal",
        LabelColor::Blue => "Blue",
        LabelColor::Violet => "Violet",
        LabelColor::Rose => "Rose",
    }
}

pub fn avatar_initials(user: &UserPublic) -> String {
    let source = user
        .name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(&user.email)
        .trim();
    let parts: Vec<&str> = source
        .split_whitespace()
        .filter(|part| !part.is_empty())
        .collect();
    let letters = if parts.len() > 1 {
        format!(
            "{}{}",
            parts[0].chars().next().unwrap_or(' '),
            parts[1].chars().next().unwrap_or(' ')
        )
    } else {
        source.chars().take(2).collect()
    };
    letters.to_uppercase()
}

pub fn rule_trigger_summary(trigger: &RuleTrigger) -> String {
    match trigger {
        RuleTrigger::ItemCompleted => "an item is completed".into(),
        RuleTrigger::ItemDue => "an item becomes due".into(),
        RuleTrigger::LabelAdded { label } => format!("label #{label} is added"),
        RuleTrigger::Schedule { every_minutes } => {
            if *every_minutes == 60 {
                "every hour".into()
            } else if *every_minutes == 1440 {
                "every day".into()
            } else {
                format!("every {}", format_delay(*every_minutes))
            }
        }
    }
}

pub fn rule_condition_summary(condition: &RuleCondition) -> Vec<String> {
    let mut parts = Vec::new();
    if let Some(status) = condition.status {
        parts.push(format!("status is {}", status_label(status)));
    }
    if condition.has_due == Some(true) {
        parts.push("has a due date".into());
    } else if condition.has_due == Some(false) {
        parts.push("has no due date".into());
    }
    if condition.has_reminder == Some(true) {
        parts.push("has a reminder".into());
    } else if condition.has_reminder == Some(false) {
        parts.push("has no reminder".into());
    }
    if condition.pinned == Some(true) {
        parts.push("is pinned".into());
    } else if condition.pinned == Some(false) {
        parts.push("is not pinned".into());
    }
    if let Some(label) = &condition.label {
        parts.push(format!("has label #{label}"));
    }
    if let Some(text) = &condition.title_contains {
        parts.push(format!("text contains “{text}”"));
    }
    parts
}

fn delay_parts(due: Option<u32>, remind: Option<u32>) -> Vec<String> {
    let mut parts = Vec::new();
    if let Some(minutes) = due {
        parts.push(format!("due in {}", format_delay(minutes)));
    }
    if let Some(minutes) = remind {
        parts.push(format!("remind in {}", format_delay(minutes)));
    }
    parts
}

pub fn rule_action_summary(action: &RuleAction) -> String {
    match action {
        RuleAction::Reschedule {
            due_in_minutes,
            remind_in_minutes,
        } => format!(
            "reschedule {}",
            delay_parts(*due_in_minutes, *remind_in_minutes).join(" and ")
        ),
        RuleAction::CloneItem {
            title,
            due_in_minutes,
            remind_in_minutes,
        } => {
            let mut parts = Vec::new();
            if let Some(title) = title {
                parts.push(format!("as “{title}”"));
            }
            parts.extend(delay_parts(*due_in_minutes, *remind_in_minutes));
            if parts.is_empty() {
                "clone the item".into()
            } else {
                format!("clone the item {}", parts.join(", "))
            }
        }
        RuleAction::CreateItem {
            title,
            due_in_minutes,
            remind_in_minutes,
            ..
        } => {
            let parts = delay_parts(*due_in_minutes, *remind_in_minutes);
            if parts.is_empty() {
                format!("create “{title}”")
            } else {
                format!("create “{title}” ({})", parts.join(", "))
            }
        }
        RuleAction::AddLabel { label } => format!("add label #{label}"),
        RuleAction::RemoveLabel { label } => format!("remove label #{label}"),
        RuleAction::Pin => "pin the item".into(),
        RuleAction::Notify { message } => match message {
            Some(message) if !message.trim().is_empty() => format!("notify “{message}”"),
            _ => "send a notification".into(),
        },
    }
}

pub fn rule_config_summary(config: &RuleConfig) -> (String, Option<String>, String) {
    let when = rule_trigger_summary(&config.trigger);
    let conditions = rule_condition_summary(&config.condition);
    let if_part = if conditions.is_empty() {
        None
    } else {
        Some(conditions.join(" and "))
    };
    (when, if_part, rule_action_summary(&config.action))
}
