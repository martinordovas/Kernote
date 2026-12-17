//! Validation and normalization shared by REST and sync entry points.
//!
//! Validation returns normalized values (trimmed strings, deduplicated and
//! sorted labels, checklist ids, etc.) so persistence and rule matching do not
//! each need their own cleanup logic.

use std::collections::{BTreeMap, HashSet};
use std::fmt;

use uuid::Uuid;

use crate::models::{
    ChecklistEntry, ItemWrite, LabelColor, RuleAction, RuleCondition, RuleConfig, RuleTrigger,
    RuleWrite, UserSettingsWrite,
};
use crate::rules::align_reminder_weekday;

pub const MAX_TITLE_CHARS: usize = 200;
pub const MAX_BODY_CHARS: usize = 20_000;
pub const MAX_LABELS: usize = 20;
pub const MAX_LABEL_CHARS: usize = 32;
pub const MAX_CHECKLIST_ENTRIES: usize = 100;
pub const MAX_CHECKLIST_TEXT_CHARS: usize = 500;
pub const MAX_CHECKLIST_ID_CHARS: usize = 64;
pub const MAX_RULE_NAME_CHARS: usize = 120;
pub const MAX_RULE_MESSAGE_CHARS: usize = 500;
pub const MAX_CONDITION_TEXT_CHARS: usize = 100;
pub const MIN_DELAY_MINUTES: u32 = 1;
/// Five years. Keeps `now + delay` safely inside chrono's range and JSON
/// timestamps within a sane window.
pub const MAX_DELAY_MINUTES: u32 = 5 * 365 * 24 * 60;
pub const MAX_SCHEDULE_MINUTES: u32 = 30 * 24 * 60;
pub const MAX_SYNC_MUTATIONS: usize = 500;
/// Maximum accepted `POST /api/sync` request body size (16 MiB). Clients
/// batch outbox pushes well below this by mutation count and byte size.
pub const MAX_SYNC_REQUEST_BYTES: usize = 16 * 1024 * 1024;
pub const MIN_PASSWORD_CHARS: usize = 8;
pub const MAX_PASSWORD_CHARS: usize = 128;
pub const MAX_USER_NAME_CHARS: usize = 80;
pub const MAX_EMAIL_CHARS: usize = 254;

/// A single validation failure. The API exposes the message directly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationError {
    pub message: String,
}

impl ValidationError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ValidationError {}

/// Generate a new UUID v4 identifier.
pub fn new_id() -> String {
    Uuid::new_v4().to_string()
}

/// Validate and canonicalize an entity identifier (UUID, lowercase hyphenated).
pub fn validate_uuid(raw: &str) -> Result<String, ValidationError> {
    Uuid::parse_str(raw.trim())
        .map(|id| id.hyphenated().to_string())
        .map_err(|_| ValidationError::new("id must be a valid UUID"))
}

fn non_empty_chars(value: &str, field: &str, max: usize) -> Result<String, ValidationError> {
    if value.is_empty() {
        return Err(ValidationError::new(format!("{field} cannot be empty")));
    }
    if value.chars().count() > max {
        return Err(ValidationError::new(format!(
            "{field} cannot be longer than {max} characters"
        )));
    }
    Ok(value.to_owned())
}

fn single_line(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn normalize_title(title: Option<String>) -> Result<Option<String>, ValidationError> {
    let Some(raw) = title else {
        return Ok(None);
    };
    let cleaned = single_line(&raw);
    if cleaned.is_empty() {
        return Ok(None);
    }
    non_empty_chars(&cleaned, "title", MAX_TITLE_CHARS).map(Some)
}

pub fn normalize_body(body: Option<String>) -> Result<Option<String>, ValidationError> {
    let Some(raw) = body else {
        return Ok(None);
    };
    let cleaned = raw.replace("\r\n", "\n").replace('\r', "\n");
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        return Ok(None);
    }
    non_empty_chars(cleaned, "body", MAX_BODY_CHARS).map(Some)
}

/// Normalize one label: trim, drop leading `#`, collapse whitespace, bound
/// length. Stored labels do not include the `#` prefix.
pub fn normalize_label(raw: &str) -> Result<String, ValidationError> {
    let mut value = raw.trim();
    while let Some(stripped) = value.strip_prefix('#') {
        value = stripped.trim_start();
    }
    let cleaned = single_line(value);
    if cleaned.chars().any(char::is_control) {
        return Err(ValidationError::new(
            "label cannot contain control characters",
        ));
    }
    non_empty_chars(&cleaned, "label", MAX_LABEL_CHARS)
}

fn normalize_labels(labels: Vec<String>) -> Result<Vec<String>, ValidationError> {
    let mut seen = HashSet::new();
    let mut normalized = Vec::new();
    for raw in labels {
        let label = normalize_label(&raw)?;
        if seen.insert(label.to_lowercase()) {
            normalized.push(label);
        }
    }
    if normalized.len() > MAX_LABELS {
        return Err(ValidationError::new(format!(
            "an item cannot have more than {MAX_LABELS} labels"
        )));
    }
    normalized.sort_by_key(|label| label.to_lowercase());
    Ok(normalized)
}

fn normalize_label_colors(
    colors: BTreeMap<String, LabelColor>,
    labels: &[String],
) -> Result<BTreeMap<String, LabelColor>, ValidationError> {
    if colors.len() > MAX_LABELS {
        return Err(ValidationError::new(format!(
            "an item cannot have more than {MAX_LABELS} label colors"
        )));
    }
    let valid: HashSet<String> = labels.iter().map(|label| label.to_lowercase()).collect();
    let mut normalized = BTreeMap::new();
    for (raw_key, color) in colors {
        let key = normalize_label(&raw_key)?.to_lowercase();
        if valid.contains(&key) {
            normalized.insert(key, color);
        }
    }
    Ok(normalized)
}

fn normalize_checklist(
    checklist: Vec<ChecklistEntry>,
) -> Result<Vec<ChecklistEntry>, ValidationError> {
    if checklist.len() > MAX_CHECKLIST_ENTRIES {
        return Err(ValidationError::new(format!(
            "checklist cannot have more than {MAX_CHECKLIST_ENTRIES} entries"
        )));
    }
    let mut seen_ids = HashSet::new();
    let mut normalized = Vec::with_capacity(checklist.len());
    for entry in checklist {
        let id = entry.id.trim().to_owned();
        if id.is_empty() || id.chars().count() > MAX_CHECKLIST_ID_CHARS {
            return Err(ValidationError::new(format!(
                "checklist entry id must be 1-{MAX_CHECKLIST_ID_CHARS} characters"
            )));
        }
        if !seen_ids.insert(id.clone()) {
            return Err(ValidationError::new(
                "checklist entry ids must be unique within an item",
            ));
        }
        let text = single_line(&entry.text);
        non_empty_chars(&text, "checklist text", MAX_CHECKLIST_TEXT_CHARS)?;
        normalized.push(ChecklistEntry {
            id,
            text,
            done: entry.done,
        });
    }
    Ok(normalized)
}

fn validate_delay(field: &str, value: u32) -> Result<(), ValidationError> {
    if !(MIN_DELAY_MINUTES..=MAX_DELAY_MINUTES).contains(&value) {
        return Err(ValidationError::new(format!(
            "{field} must be between {MIN_DELAY_MINUTES} and {MAX_DELAY_MINUTES} minutes"
        )));
    }
    Ok(())
}

impl ItemWrite {
    /// Normalize fields in place and validate all bounds. After this succeeds,
    /// previously optional defaulted fields are `Some(...)`.
    pub fn normalize_and_validate(&mut self) -> Result<(), ValidationError> {
        self.title = normalize_title(self.title.take())?;
        self.body = normalize_body(self.body.take())?;
        self.status = Some(self.status.unwrap_or_default());
        self.pinned = Some(self.pinned.unwrap_or(false));
        self.archived = Some(self.archived.unwrap_or(false));
        let labels = normalize_labels(self.labels.take().unwrap_or_default())?;
        self.label_colors = Some(normalize_label_colors(
            self.label_colors.take().unwrap_or_default(),
            &labels,
        )?);
        self.labels = Some(labels);
        self.checklist = Some(normalize_checklist(
            self.checklist.take().unwrap_or_default(),
        )?);
        self.recurrence = Some(self.recurrence.unwrap_or_default());

        let mut weekdays = self.remind_weekdays.take().unwrap_or_default();
        weekdays.sort();
        weekdays.dedup();
        if weekdays.len() > 7 {
            return Err(ValidationError::new(
                "remind_weekdays cannot contain more than 7 entries",
            ));
        }
        if !weekdays.is_empty() && self.remind_at.is_none() {
            return Err(ValidationError::new(
                "remind_weekdays requires a reminder timestamp",
            ));
        }
        if let Some(offset) = self.remind_utc_offset_minutes {
            if !(-840..=840).contains(&offset) {
                return Err(ValidationError::new(
                    "remind_utc_offset_minutes must be between -840 and 840",
                ));
            }
        }
        if weekdays.is_empty() {
            self.remind_weekdays = Some(Vec::new());
            self.remind_utc_offset_minutes = None;
        } else {
            let offset = self.remind_utc_offset_minutes.unwrap_or(0);
            let remind_at = self
                .remind_at
                .expect("weekdays require a reminder timestamp");
            self.remind_at = Some(align_reminder_weekday(remind_at, &weekdays, offset));
            self.remind_weekdays = Some(weekdays);
            self.remind_utc_offset_minutes = Some(offset);
        }

        let checklist_empty = self.checklist.as_ref().map_or(true, Vec::is_empty);
        if self.title.is_none() && self.body.is_none() && checklist_empty {
            return Err(ValidationError::new(
                "an item needs a title, body, or at least one checklist entry",
            ));
        }

        if self.recurrence != Some(crate::models::Recurrence::None)
            && self.due_at.is_none()
            && self.remind_at.is_none()
        {
            return Err(ValidationError::new(
                "recurrence requires a due date or a reminder",
            ));
        }
        Ok(())
    }
}

impl UserSettingsWrite {
    /// Fill omitted fields with their defaults. Enum deserialization already
    /// rejects unknown theme/accent values.
    pub fn normalize_and_validate(&mut self) -> Result<(), ValidationError> {
        self.theme = Some(self.theme.unwrap_or_default());
        self.accent = Some(self.accent.unwrap_or_default());
        Ok(())
    }
}

fn validate_condition(condition: &mut RuleCondition) -> Result<(), ValidationError> {
    if let Some(label) = condition.label.take() {
        condition.label = Some(normalize_label(&label)?);
    }
    if let Some(text) = condition.title_contains.take() {
        let cleaned = single_line(&text);
        condition.title_contains = Some(non_empty_chars(
            &cleaned,
            "condition.title_contains",
            MAX_CONDITION_TEXT_CHARS,
        )?);
    }
    Ok(())
}

impl RuleCondition {
    pub fn is_empty(&self) -> bool {
        self.status.is_none()
            && self.has_due.is_none()
            && self.has_reminder.is_none()
            && self.label.is_none()
            && self.title_contains.is_none()
            && self.pinned.is_none()
    }
}

fn validate_message(message: Option<String>) -> Result<Option<String>, ValidationError> {
    let Some(raw) = message else {
        return Ok(None);
    };
    let cleaned = raw.replace("\r\n", "\n").replace('\r', "\n");
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        return Ok(None);
    }
    non_empty_chars(cleaned, "action.message", MAX_RULE_MESSAGE_CHARS).map(Some)
}

impl RuleConfig {
    /// Normalize and validate a rule configuration, enforcing trigger/action
    /// compatibility and bounds. See `docs/sync-and-rules.md` for semantics.
    pub fn normalize_and_validate(&mut self) -> Result<(), ValidationError> {
        match &mut self.trigger {
            RuleTrigger::ItemCompleted | RuleTrigger::ItemDue => {}
            RuleTrigger::LabelAdded { label } => {
                *label = normalize_label(label)?;
            }
            RuleTrigger::Schedule { every_minutes } => {
                if !(1..=MAX_SCHEDULE_MINUTES).contains(every_minutes) {
                    return Err(ValidationError::new(format!(
                        "schedule.every_minutes must be between 1 and {MAX_SCHEDULE_MINUTES}"
                    )));
                }
            }
        }
        let schedule_trigger = matches!(self.trigger, RuleTrigger::Schedule { .. });

        validate_condition(&mut self.condition)?;
        if schedule_trigger && !self.condition.is_empty() {
            return Err(ValidationError::new(
                "schedule triggers do not evaluate conditions; leave condition empty",
            ));
        }

        let source_required = !matches!(
            self.action,
            RuleAction::CreateItem { .. } | RuleAction::Notify { .. }
        );
        if schedule_trigger && source_required {
            return Err(ValidationError::new(
                "schedule triggers only support create_item and notify actions",
            ));
        }

        match &mut self.action {
            RuleAction::Reschedule {
                due_in_minutes,
                remind_in_minutes,
            } => {
                if due_in_minutes.is_none() && remind_in_minutes.is_none() {
                    return Err(ValidationError::new(
                        "reschedule needs due_in_minutes or remind_in_minutes",
                    ));
                }
                if let Some(value) = due_in_minutes {
                    validate_delay("due_in_minutes", *value)?;
                }
                if let Some(value) = remind_in_minutes {
                    validate_delay("remind_in_minutes", *value)?;
                }
            }
            RuleAction::CloneItem {
                title,
                due_in_minutes,
                remind_in_minutes,
            } => {
                *title = normalize_title(title.take())?;
                if let Some(value) = due_in_minutes {
                    validate_delay("due_in_minutes", *value)?;
                }
                if let Some(value) = remind_in_minutes {
                    validate_delay("remind_in_minutes", *value)?;
                }
            }
            RuleAction::CreateItem {
                title,
                body,
                labels,
                status: _,
                due_in_minutes,
                remind_in_minutes,
                pinned: _,
            } => {
                let normalized_title = normalize_title(Some(title.clone()))?
                    .ok_or_else(|| ValidationError::new("action.title cannot be empty"))?;
                *title = normalized_title;
                *body = normalize_body(body.take())?;
                *labels = Some(normalize_labels(labels.take().unwrap_or_default())?);
                if let Some(value) = due_in_minutes {
                    validate_delay("due_in_minutes", *value)?;
                }
                if let Some(value) = remind_in_minutes {
                    validate_delay("remind_in_minutes", *value)?;
                }
            }
            RuleAction::AddLabel { label } | RuleAction::RemoveLabel { label } => {
                *label = normalize_label(label)?;
            }
            RuleAction::Pin => {}
            RuleAction::Notify { message } => {
                *message = validate_message(message.take())?;
            }
        }
        Ok(())
    }
}

impl RuleWrite {
    /// Normalize fields in place and validate name, enabled default, and config.
    pub fn normalize_and_validate(&mut self) -> Result<(), ValidationError> {
        let cleaned = single_line(&self.name);
        self.name = non_empty_chars(&cleaned, "name", MAX_RULE_NAME_CHARS)?;
        self.enabled = Some(self.enabled.unwrap_or(true));
        self.config.normalize_and_validate()
    }
}

/// Normalize an email address (trim + lowercase) and validate a pragmatic
/// local-part/domain shape. Uniqueness is enforced by the database.
pub fn normalize_email(raw: &str) -> Result<String, ValidationError> {
    let email = raw.trim().to_lowercase();
    if email.is_empty() {
        return Err(ValidationError::new("email cannot be empty"));
    }
    if email.chars().count() > MAX_EMAIL_CHARS {
        return Err(ValidationError::new(format!(
            "email cannot be longer than {MAX_EMAIL_CHARS} characters"
        )));
    }
    if email.chars().any(char::is_whitespace) {
        return Err(ValidationError::new("email cannot contain whitespace"));
    }
    let Some((local, domain)) = email.split_once('@') else {
        return Err(ValidationError::new("email must contain @"));
    };
    if local.is_empty() || local.chars().count() > 64 {
        return Err(ValidationError::new("email local part is invalid"));
    }
    if domain.is_empty()
        || !domain.contains('.')
        || domain.starts_with('.')
        || domain.ends_with('.')
        || domain.contains("..")
        || domain.contains('@')
    {
        return Err(ValidationError::new("email domain is invalid"));
    }
    Ok(email)
}

/// Validate a password without trimming it. Passwords are never normalized.
pub fn validate_password(raw: &str) -> Result<(), ValidationError> {
    let len = raw.chars().count();
    if len < MIN_PASSWORD_CHARS {
        return Err(ValidationError::new(format!(
            "password must be at least {MIN_PASSWORD_CHARS} characters"
        )));
    }
    if len > MAX_PASSWORD_CHARS {
        return Err(ValidationError::new(format!(
            "password cannot be longer than {MAX_PASSWORD_CHARS} characters"
        )));
    }
    Ok(())
}

/// Normalize an optional display name. Empty/whitespace-only becomes `None`.
pub fn normalize_user_name(name: Option<String>) -> Result<Option<String>, ValidationError> {
    let Some(raw) = name else {
        return Ok(None);
    };
    let cleaned = single_line(&raw);
    if cleaned.is_empty() {
        return Ok(None);
    }
    non_empty_chars(&cleaned, "name", MAX_USER_NAME_CHARS).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ItemStatus, Recurrence};

    fn item_with_body(body: &str) -> ItemWrite {
        ItemWrite {
            body: Some(body.into()),
            ..ItemWrite::default()
        }
    }

    #[test]
    fn item_defaults_and_trimming() {
        let mut write = item_with_body("  hello\r\nworld  ");
        write.title = Some("  My   title \n ".into());
        write.labels = Some(vec![" Work ".into(), "#work".into(), "home".into()]);
        write.normalize_and_validate().unwrap();
        assert_eq!(write.title.as_deref(), Some("My title"));
        assert_eq!(write.body.as_deref(), Some("hello\nworld"));
        assert_eq!(write.status, Some(ItemStatus::Note));
        assert_eq!(write.pinned, Some(false));
        assert_eq!(write.labels, Some(vec!["home".into(), "Work".into()]));
        assert_eq!(write.recurrence, Some(Recurrence::None));
    }

    #[test]
    fn label_colors_are_pruned_and_keyed_by_lowercase_label() {
        let mut write = item_with_body("colored");
        write.labels = Some(vec!["Work".into(), "Home".into()]);
        let mut colors = BTreeMap::new();
        colors.insert("WORK".into(), LabelColor::Blue);
        colors.insert("missing".into(), LabelColor::Red);
        write.label_colors = Some(colors);
        write.normalize_and_validate().unwrap();
        let normalized = write.label_colors.unwrap();
        assert_eq!(normalized.len(), 1);
        assert_eq!(normalized.get("work"), Some(&LabelColor::Blue));
    }

    #[test]
    fn weekday_reminders_require_reminder_and_align_to_selected_day() {
        use crate::models::ReminderWeekday;
        use chrono::{TimeZone, Utc};

        let mut write = item_with_body("standup");
        write.remind_weekdays = Some(vec![ReminderWeekday::Mon]);
        assert!(write.normalize_and_validate().is_err());

        let mut write = item_with_body("standup");
        write.remind_at = Some(Utc.with_ymd_and_hms(2026, 12, 16, 8, 30, 0).unwrap());
        write.remind_weekdays = Some(vec![ReminderWeekday::Fri, ReminderWeekday::Mon]);
        write.remind_utc_offset_minutes = Some(60);
        write.normalize_and_validate().unwrap();
        assert_eq!(
            write.remind_weekdays,
            Some(vec![ReminderWeekday::Mon, ReminderWeekday::Fri])
        );
        assert_eq!(write.remind_utc_offset_minutes, Some(60));
        assert_eq!(
            write.remind_at,
            Some(Utc.with_ymd_and_hms(2026, 12, 18, 8, 30, 0).unwrap())
        );
    }

    #[test]
    fn item_requires_content() {
        let mut write = ItemWrite::default();
        let error = write.normalize_and_validate().unwrap_err();
        assert!(error.message.contains("needs a title"));
    }

    #[test]
    fn recurrence_requires_a_date() {
        let mut write = item_with_body("water plants");
        write.recurrence = Some(Recurrence::Weekly);
        let error = write.normalize_and_validate().unwrap_err();
        assert!(error.message.contains("recurrence requires"));
    }

    #[test]
    fn checklist_rejects_duplicate_ids_and_empty_text() {
        let mut write = item_with_body("x");
        write.checklist = Some(vec![
            ChecklistEntry {
                id: "a".into(),
                text: "one".into(),
                done: false,
            },
            ChecklistEntry {
                id: "a".into(),
                text: "two".into(),
                done: false,
            },
        ]);
        assert!(write.normalize_and_validate().is_err());

        write.checklist = Some(vec![ChecklistEntry {
            id: "a".into(),
            text: "   ".into(),
            done: false,
        }]);
        assert!(write.normalize_and_validate().is_err());
    }

    #[test]
    fn schedule_rules_only_allow_sourceless_actions() {
        let mut config = RuleConfig {
            trigger: RuleTrigger::Schedule { every_minutes: 15 },
            condition: RuleCondition::default(),
            action: RuleAction::Pin,
        };
        assert!(config.normalize_and_validate().is_err());

        config.action = RuleAction::CreateItem {
            title: "Daily review".into(),
            body: None,
            labels: None,
            pinned: None,
            status: None,
            due_in_minutes: Some(60),
            remind_in_minutes: None,
        };
        config.normalize_and_validate().unwrap();
    }

    #[test]
    fn schedule_rules_reject_conditions() {
        let mut config = RuleConfig {
            trigger: RuleTrigger::Schedule { every_minutes: 15 },
            condition: RuleCondition {
                pinned: Some(true),
                ..RuleCondition::default()
            },
            action: RuleAction::Notify { message: None },
        };
        let error = config.normalize_and_validate().unwrap_err();
        assert!(error.message.contains("do not evaluate conditions"));
    }

    #[test]
    fn auth_inputs_are_normalized_and_validated() {
        assert_eq!(
            normalize_email("  Ada@Example.COM ").unwrap(),
            "ada@example.com"
        );
        assert!(normalize_email("not-an-email").is_err());
        assert!(normalize_email("a@b").is_err());
        assert!(validate_password("short").is_err());
        assert!(validate_password("longenough").is_ok());
        assert_eq!(
            normalize_user_name(Some("  Ada   Lovelace ".into())).unwrap(),
            Some("Ada Lovelace".into())
        );
        assert_eq!(normalize_user_name(Some("   ".into())).unwrap(), None);
    }

    #[test]
    fn reschedule_needs_at_least_one_delay() {
        let mut config = RuleConfig {
            trigger: RuleTrigger::ItemCompleted,
            condition: RuleCondition::default(),
            action: RuleAction::Reschedule {
                due_in_minutes: None,
                remind_in_minutes: None,
            },
        };
        assert!(config.normalize_and_validate().is_err());
    }
}
