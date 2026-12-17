//! Client-side normalization mirrors the web optimistic store and the server
//! validation so offline items look the same before and after sync.

use std::collections::BTreeMap;

use chrono::{DateTime, Local, Timelike, Utc};
use kernote_core::{
    align_reminder_weekday, ChecklistEntry, Item, ItemStatus, ItemWrite, LabelColor, Recurrence,
    ReminderWeekday, Rule, RuleAction, RuleWrite, ThemePreference, UserSettings, MAX_BODY_CHARS,
    MAX_CHECKLIST_TEXT_CHARS, MAX_LABEL_CHARS, MAX_TITLE_CHARS,
};
pub use kernote_core::{new_id, MAX_CHECKLIST_ENTRIES, MAX_LABELS};

pub fn clean_single_line(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn clean_body(raw: &str) -> String {
    raw.replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim()
        .to_owned()
}

pub fn truncate_chars(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}

pub fn clean_label(raw: &str) -> String {
    let mut value = raw.trim();
    while let Some(stripped) = value.strip_prefix('#') {
        value = stripped.trim_start();
    }
    truncate_chars(&clean_single_line(value), MAX_LABEL_CHARS)
}

pub fn sort_labels(labels: &mut [String]) {
    labels.sort_by_key(|label| label.to_lowercase());
}

/// Parse a comma-separated label input into normalized, unique, sorted labels.
pub fn parse_labels(raw: &str, existing: &[String]) -> Vec<String> {
    let mut seen: std::collections::HashSet<String> =
        existing.iter().map(|label| label.to_lowercase()).collect();
    let mut result = existing.to_vec();
    for piece in raw.split(',') {
        let label = clean_label(piece);
        if label.is_empty() || !seen.insert(label.to_lowercase()) {
            continue;
        }
        result.push(label);
    }
    sort_labels(&mut result);
    result
}

pub fn normalize_label_colors(
    colors: Option<&BTreeMap<String, LabelColor>>,
    labels: &[String],
) -> BTreeMap<String, LabelColor> {
    let valid: std::collections::HashSet<String> =
        labels.iter().map(|label| label.to_lowercase()).collect();
    let mut result = BTreeMap::new();
    if let Some(colors) = colors {
        for (raw_key, color) in colors {
            let key = clean_label(raw_key).to_lowercase();
            if !key.is_empty() && valid.contains(&key) {
                result.insert(key, *color);
            }
        }
    }
    result
}

pub fn local_utc_offset_minutes(at: DateTime<Utc>) -> i32 {
    at.with_timezone(&Local).offset().local_minus_utc() / 60
}

pub fn sort_reminder_weekdays(weekdays: &mut Vec<ReminderWeekday>) {
    weekdays.sort();
    weekdays.dedup();
    weekdays.truncate(7);
}

fn normalize_checklist(entries: Option<Vec<ChecklistEntry>>) -> Vec<ChecklistEntry> {
    entries
        .unwrap_or_default()
        .into_iter()
        .map(|entry| {
            let id = if entry.id.trim().is_empty() {
                new_id()
            } else {
                truncate_chars(entry.id.trim(), 64)
            };
            ChecklistEntry {
                id,
                text: truncate_chars(&clean_single_line(&entry.text), MAX_CHECKLIST_TEXT_CHARS),
                done: entry.done,
            }
        })
        .filter(|entry| !entry.text.is_empty())
        .take(MAX_CHECKLIST_ENTRIES)
        .collect()
}

/// Normalize an item write locally, matching `normalizeItemWrite` in the web
/// client (including promoting dated notes to tasks and clearing invalid
/// recurrences/weekday reminders).
pub fn normalize_item_write(write: &ItemWrite) -> ItemWrite {
    let title = write
        .title
        .as_deref()
        .map(|value| truncate_chars(&clean_single_line(value), MAX_TITLE_CHARS))
        .filter(|value| !value.is_empty());
    let body = write
        .body
        .as_deref()
        .map(|value| truncate_chars(&clean_body(value), MAX_BODY_CHARS))
        .filter(|value| !value.is_empty());

    let mut labels = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for raw in write.labels.clone().unwrap_or_default() {
        let label = clean_label(&raw);
        if label.is_empty() || !seen.insert(label.to_lowercase()) {
            continue;
        }
        labels.push(label);
    }
    sort_labels(&mut labels);
    labels.truncate(MAX_LABELS);
    let label_colors = normalize_label_colors(write.label_colors.as_ref(), &labels);

    let checklist = normalize_checklist(write.checklist.clone());

    let due_at = write.due_at;
    let mut remind_at = write.remind_at;
    let mut weekdays = write.remind_weekdays.clone().unwrap_or_default();
    sort_reminder_weekdays(&mut weekdays);
    let mut remind_utc_offset_minutes = None;
    if !weekdays.is_empty() {
        if let Some(remind) = remind_at {
            let offset = write
                .remind_utc_offset_minutes
                .unwrap_or_else(|| local_utc_offset_minutes(remind));
            remind_at = Some(align_reminder_weekday(remind, &weekdays, offset));
            remind_utc_offset_minutes = Some(offset);
        } else {
            weekdays.clear();
        }
    }

    let mut status = write.status.unwrap_or_default();
    if status == ItemStatus::Note && (due_at.is_some() || remind_at.is_some()) {
        status = ItemStatus::Todo;
    }
    let mut recurrence = write.recurrence.unwrap_or_default();
    if due_at.is_none() && remind_at.is_none() {
        recurrence = Recurrence::None;
    }

    ItemWrite {
        title,
        body,
        status: Some(status),
        pinned: Some(write.pinned.unwrap_or(false)),
        archived: Some(write.archived.unwrap_or(false)),
        labels: Some(labels),
        label_colors: Some(label_colors),
        checklist: Some(checklist),
        due_at,
        remind_at,
        remind_weekdays: Some(weekdays),
        remind_utc_offset_minutes,
        recurrence: Some(recurrence),
    }
}

pub fn item_write_has_content(write: &ItemWrite) -> bool {
    write
        .title
        .as_deref()
        .is_some_and(|title| !title.trim().is_empty())
        || write
            .body
            .as_deref()
            .is_some_and(|body| !body.trim().is_empty())
        || write
            .checklist
            .as_ref()
            .is_some_and(|entries| entries.iter().any(|entry| !entry.text.trim().is_empty()))
}

pub fn write_from_item(item: &Item) -> ItemWrite {
    ItemWrite {
        title: item.title.clone(),
        body: item.body.clone(),
        status: Some(item.status),
        pinned: Some(item.pinned),
        archived: Some(item.archived),
        labels: Some(item.labels.clone()),
        label_colors: Some(item.label_colors.clone()),
        checklist: Some(item.checklist.clone()),
        due_at: item.due_at,
        remind_at: item.remind_at,
        remind_weekdays: Some(item.remind_weekdays.clone()),
        remind_utc_offset_minutes: item.remind_utc_offset_minutes,
        recurrence: Some(item.recurrence),
    }
}

pub fn optimistic_item_from_write(
    id: &str,
    normalized: &ItemWrite,
    existing: Option<&Item>,
    now: DateTime<Utc>,
) -> Item {
    Item {
        id: id.to_owned(),
        kind: Default::default(),
        title: normalized.title.clone(),
        body: normalized.body.clone(),
        status: normalized.status.unwrap_or_default(),
        pinned: normalized.pinned.unwrap_or(false),
        archived: normalized.archived.unwrap_or(false),
        labels: normalized.labels.clone().unwrap_or_default(),
        label_colors: normalized.label_colors.clone().unwrap_or_default(),
        checklist: normalized.checklist.clone().unwrap_or_default(),
        due_at: normalized.due_at,
        remind_at: normalized.remind_at,
        remind_weekdays: normalized.remind_weekdays.clone().unwrap_or_default(),
        remind_utc_offset_minutes: normalized.remind_utc_offset_minutes,
        recurrence: normalized.recurrence.unwrap_or_default(),
        version: existing.map(|item| item.version).unwrap_or(0),
        created_at: existing.map(|item| item.created_at).unwrap_or(now),
        updated_at: now,
        deleted_at: existing.and_then(|item| item.deleted_at),
    }
}

pub fn write_from_rule(rule: &Rule) -> RuleWrite {
    RuleWrite {
        name: rule.name.clone(),
        enabled: Some(rule.enabled),
        config: rule.config.clone(),
    }
}

pub fn normalize_rule_write(write: &RuleWrite) -> RuleWrite {
    RuleWrite {
        name: clean_single_line(&write.name),
        enabled: Some(write.enabled.unwrap_or(true)),
        config: write.config.clone(),
    }
}

pub fn optimistic_rule_from_write(
    id: &str,
    normalized: &RuleWrite,
    existing: Option<&Rule>,
    now: DateTime<Utc>,
) -> Rule {
    Rule {
        id: id.to_owned(),
        name: normalized.name.clone(),
        enabled: normalized.enabled.unwrap_or(true),
        config: normalized.config.clone(),
        version: existing.map(|rule| rule.version).unwrap_or(0),
        created_at: existing.map(|rule| rule.created_at).unwrap_or(now),
        updated_at: now,
        deleted_at: existing.and_then(|rule| rule.deleted_at),
    }
}

pub fn has_schedule(item: &Item) -> bool {
    item.due_at.is_some() || item.remind_at.is_some()
}

pub fn is_done(item: &Item) -> bool {
    item.status == ItemStatus::Done
}

pub fn item_schedule_anchor(item: &Item) -> Option<DateTime<Utc>> {
    item.due_at.or(item.remind_at)
}

pub fn is_overdue(item: &Item, now: DateTime<Utc>) -> bool {
    if item.status == ItemStatus::Done || item.archived || item.deleted_at.is_some() {
        return false;
    }
    item_schedule_anchor(item).is_some_and(|anchor| anchor < now)
}

pub fn action_requires_source(action: &RuleAction) -> bool {
    !matches!(
        action,
        RuleAction::CreateItem { .. } | RuleAction::Notify { .. }
    )
}

/// Derive the latest label color per lowercase label from non-deleted items.
pub fn derive_label_colors(items: &[Item]) -> BTreeMap<String, LabelColor> {
    let mut sorted: Vec<&Item> = items
        .iter()
        .filter(|item| item.deleted_at.is_none())
        .collect();
    sorted.sort_by(|a, b| {
        a.updated_at
            .cmp(&b.updated_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    let mut colors = BTreeMap::new();
    for item in sorted {
        for label in &item.labels {
            let key = label.to_lowercase();
            if let Some(color) = item.label_colors.get(&key) {
                colors.insert(key, *color);
            }
        }
    }
    colors
}

/// Build account settings from local preferences or an existing settings value.
pub fn settings_from_preferences(
    theme: ThemePreference,
    accent: kernote_core::AccentColor,
    existing: Option<&UserSettings>,
    now: DateTime<Utc>,
) -> UserSettings {
    UserSettings {
        theme,
        accent,
        version: existing.map(|settings| settings.version).unwrap_or(0),
        updated_at: now,
    }
}

/// Next local time for a repeating weekday reminder, rounded up to 5 minutes.
pub fn next_local_reminder_for_weekdays(
    weekdays: &[ReminderWeekday],
    from: DateTime<Utc>,
) -> DateTime<Utc> {
    let offset = local_utc_offset_minutes(from);
    let local = from.with_timezone(&Local);
    let mut minutes = local.minute();
    if local.second() > 0 || local.nanosecond() > 0 {
        minutes += 1;
    }
    let rounded_minutes = minutes.div_ceil(5) * 5;
    let base_local = local.date_naive().and_hms_opt(local.hour(), 0, 0).unwrap()
        + chrono::Duration::minutes(i64::from(rounded_minutes));
    let base_utc = DateTime::<Utc>::from_naive_utc_and_offset(base_local, Utc)
        - chrono::Duration::minutes(i64::from(offset));
    align_reminder_weekday(base_utc, weekdays, offset)
}
