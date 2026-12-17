import type {
  ChecklistEntry,
  Item,
  ItemStatus,
  ItemWrite,
  LabelColor,
  Recurrence,
  ReminderWeekday,
  Rule,
  RuleAction,
  RuleWrite,
} from './api.models';

export const MAX_LABEL_LENGTH = 32;
export const MAX_LABELS = 20;
export const MAX_CHECKLIST_ENTRIES = 100;
export const MAX_TITLE_LENGTH = 200;
export const MAX_BODY_LENGTH = 20_000;

export const LABEL_COLORS: readonly LabelColor[] = [
  'red',
  'orange',
  'amber',
  'green',
  'teal',
  'blue',
  'violet',
  'rose',
];

/** Display order for weekday pickers (Monday first). */
export const REMINDER_WEEKDAYS: readonly ReminderWeekday[] = [
  'mon',
  'tue',
  'wed',
  'thu',
  'fri',
  'sat',
  'sun',
];

const WEEKDAY_CANONICAL_ORDER: readonly ReminderWeekday[] = [
  'sun',
  'mon',
  'tue',
  'wed',
  'thu',
  'fri',
  'sat',
];

const WEEKDAY_JS_INDEX: Record<ReminderWeekday, number> = {
  sun: 0,
  mon: 1,
  tue: 2,
  wed: 3,
  thu: 4,
  fri: 5,
  sat: 6,
};

/** UUID v4 helper that also works in non-secure test environments. */
export function newId(): string {
  if (typeof globalThis.crypto?.randomUUID === 'function') {
    return globalThis.crypto.randomUUID();
  }
  return 'xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx'.replace(/[xy]/g, (char) => {
    const random = (Math.random() * 16) | 0;
    const value = char === 'x' ? random : (random & 0x3) | 0x8;
    return value.toString(16);
  });
}

/**
 * Replace unpaired UTF-16 surrogates with U+FFFD so every JavaScript string
 * serializes to JSON syntax that strict parsers (serde_json) accept.
 */
export function wellFormedText(value: string): string {
  let output = '';
  let lastIndex = 0;
  for (let index = 0; index < value.length; index += 1) {
    const code = value.charCodeAt(index);
    if (code >= 0xd800 && code <= 0xdbff) {
      const next = index + 1 < value.length ? value.charCodeAt(index + 1) : 0;
      if (next >= 0xdc00 && next <= 0xdfff) {
        index += 1;
        continue;
      }
      output += `${value.slice(lastIndex, index)}\uFFFD`;
      lastIndex = index + 1;
    } else if (code >= 0xdc00 && code <= 0xdfff) {
      output += `${value.slice(lastIndex, index)}\uFFFD`;
      lastIndex = index + 1;
    }
  }
  return lastIndex === 0 ? value : output + value.slice(lastIndex);
}

/** Count Unicode code points the way Rust's `str::chars().count()` does. */
export function codePointLength(value: string): number {
  return Array.from(wellFormedText(value)).length;
}

/**
 * Truncate to `max` Unicode code points (not UTF-16 code units), never
 * splitting a surrogate pair, and ensure the result is well formed.
 */
export function truncateChars(value: string, max: number): string {
  const cleaned = wellFormedText(value);
  if (cleaned.length <= max) return cleaned;
  const chars = Array.from(cleaned);
  if (chars.length <= max) return cleaned;
  return chars.slice(0, max).join('');
}

/** Recursively normalize all strings in a persisted JSON-like value. */
export function sanitizeWellFormedDeep<T>(value: T): T {
  if (typeof value === 'string') return wellFormedText(value) as T;
  if (Array.isArray(value)) {
    return value.map((entry) => sanitizeWellFormedDeep(entry)) as T;
  }
  if (value && typeof value === 'object') {
    const result: Record<string, unknown> = {};
    for (const [key, entry] of Object.entries(value)) {
      result[key] = sanitizeWellFormedDeep(entry);
    }
    return result as T;
  }
  return value;
}

export function cleanLabel(raw: string): string {
  return truncateChars(cleanSingleLine(raw).replace(/^#+/, '').trim(), MAX_LABEL_LENGTH);
}

/** Parse a comma-separated label input into normalized, unique, sorted labels. */
export function parseLabels(raw: string, existing: string[] = []): string[] {
  const seen = new Set(existing.map((label) => label.toLowerCase()));
  const result = [...existing];
  for (const piece of raw.split(',')) {
    const label = cleanLabel(piece);
    if (!label || seen.has(label.toLowerCase())) continue;
    seen.add(label.toLowerCase());
    result.push(label);
  }
  return sortLabels(result);
}

export function sortLabels(labels: string[]): string[] {
  return [...labels].sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase()));
}

export function normalizeLabelColors(
  colors: Record<string, LabelColor> | null | undefined,
  labels: string[],
): Record<string, LabelColor> {
  const result: Record<string, LabelColor> = {};
  if (!colors) return result;
  const validLabels = new Set(labels.map((label) => label.toLowerCase()));
  for (const [rawKey, color] of Object.entries(colors)) {
    const key = cleanLabel(rawKey).toLowerCase();
    if (!key || !validLabels.has(key) || !LABEL_COLORS.includes(color)) continue;
    result[key] = color;
  }
  return result;
}

export function localUtcOffsetMinutes(date: Date): number {
  // JS getTimezoneOffset is minutes UTC - local; store local = UTC + offset.
  return -date.getTimezoneOffset();
}

export function reminderWeekdayFor(iso: string, offsetMinutes: number): ReminderWeekday {
  const shifted = new Date(new Date(iso).getTime() + offsetMinutes * 60_000);
  return WEEKDAY_CANONICAL_ORDER[shifted.getUTCDay()];
}

/** JS UTC day index (0 = Sunday) for a reminder weekday. */
export function reminderWeekdayJsIndex(weekday: ReminderWeekday): number {
  return WEEKDAY_JS_INDEX[weekday];
}

export function sortReminderWeekdays(weekdays: ReminderWeekday[]): ReminderWeekday[] {
  return [...new Set(weekdays)].sort(
    (a, b) => WEEKDAY_CANONICAL_ORDER.indexOf(a) - WEEKDAY_CANONICAL_ORDER.indexOf(b),
  );
}

/** Earliest timestamp on or after `iso` whose local weekday is selected. */
export function alignReminderWeekday(
  iso: string,
  weekdays: ReminderWeekday[],
  offsetMinutes: number,
): string {
  if (weekdays.length === 0) return iso;
  const start = new Date(iso);
  if (Number.isNaN(start.getTime())) return iso;
  const days = new Set(weekdays);
  if (days.has(reminderWeekdayFor(iso, offsetMinutes))) return start.toISOString();
  for (let day = 1; day <= 7; day += 1) {
    const candidate = new Date(start.getTime() + day * 86_400_000).toISOString();
    if (days.has(reminderWeekdayFor(candidate, offsetMinutes))) return candidate;
  }
  return start.toISOString();
}

/** Create a local input value for the next selected weekday at a given time. */
export function nextLocalReminderForWeekdays(
  weekdays: ReminderWeekday[],
  from = new Date(),
): string {
  const base = new Date(from);
  base.setSeconds(0, 0);
  const rounded = new Date(base.getTime());
  if (rounded.getMinutes() === 0) {
    rounded.setMinutes(0);
  } else {
    rounded.setMinutes(Math.ceil(rounded.getMinutes() / 5) * 5);
  }
  const local = toLocalInput(rounded.toISOString());
  if (weekdays.length === 0) return local;
  const aligned = alignReminderWeekday(local, weekdays, localUtcOffsetMinutes(rounded));
  return toLocalInput(aligned);
}

export function cleanSingleLine(raw: string): string {
  return wellFormedText(raw).split(/\s+/).filter(Boolean).join(' ');
}

export function cleanBody(raw: string): string {
  return wellFormedText(raw).replace(/\r\n/g, '\n').replace(/\r/g, '\n').trim();
}

export function normalizeChecklist(entries: ChecklistEntry[]): ChecklistEntry[] {
  return entries
    .map((entry) => ({
      id: entry.id || newId(),
      text: truncateChars(cleanSingleLine(entry.text), 500),
      done: Boolean(entry.done),
    }))
    .filter((entry) => entry.text.length > 0)
    .slice(0, MAX_CHECKLIST_ENTRIES);
}

/**
 * Normalize a write payload locally so optimistic items look like what the
 * server will persist. Mirrors `crates/core/src/validation.rs`.
 */
export function normalizeItemWrite(write: ItemWrite): ItemWrite {
  const title = write.title ? truncateChars(cleanSingleLine(write.title), MAX_TITLE_LENGTH) : '';
  const body = write.body ? truncateChars(cleanBody(write.body), MAX_BODY_LENGTH) : '';
  // Preserve the first spelling of case-insensitively duplicated labels, then
  // sort like the server validation does.
  const seenLabels = new Set<string>();
  const uniqueLabels: string[] = [];
  for (const rawLabel of write.labels ?? []) {
    const label = cleanLabel(rawLabel);
    if (!label) continue;
    const key = label.toLowerCase();
    if (seenLabels.has(key)) continue;
    seenLabels.add(key);
    uniqueLabels.push(label);
  }
  const labels = sortLabels(uniqueLabels).slice(0, MAX_LABELS);
  const label_colors = normalizeLabelColors(write.label_colors, labels);
  const checklist = normalizeChecklist(write.checklist ?? []);
  const due_at = write.due_at ? new Date(write.due_at).toISOString() : null;
  let remind_at = write.remind_at ? new Date(write.remind_at).toISOString() : null;
  let weekdays = sortReminderWeekdays(
    (write.remind_weekdays ?? []).filter((day) => day in WEEKDAY_JS_INDEX),
  );
  let remind_utc_offset_minutes: number | null = null;
  if (weekdays.length > 0 && remind_at) {
    remind_utc_offset_minutes =
      write.remind_utc_offset_minutes ?? localUtcOffsetMinutes(new Date(remind_at));
    remind_at = alignReminderWeekday(remind_at, weekdays, remind_utc_offset_minutes);
  } else {
    weekdays = [];
    remind_utc_offset_minutes = null;
  }
  let status: ItemStatus = write.status ?? 'note';
  // Dated items are tasks unless explicitly completed.
  if (status === 'note' && (due_at || remind_at)) status = 'todo';
  let recurrence: Recurrence = write.recurrence ?? 'none';
  if (!due_at && !remind_at) recurrence = 'none';

  return {
    title: title || null,
    body: body || null,
    status,
    pinned: Boolean(write.pinned),
    archived: Boolean(write.archived),
    labels,
    label_colors,
    checklist,
    due_at,
    remind_at,
    remind_weekdays: weekdays,
    remind_utc_offset_minutes,
    recurrence,
  };
}

export function itemWriteHasContent(write: ItemWrite): boolean {
  return Boolean(
    (write.title && write.title.trim()) ||
    (write.body && write.body.trim()) ||
    (write.checklist ?? []).some((entry) => entry.text.trim()),
  );
}

/** Build the editable replacement payload for an existing item. */
export function writeFromItem(item: Item): ItemWrite {
  return {
    title: item.title ?? null,
    body: item.body ?? null,
    status: item.status,
    pinned: Boolean(item.pinned),
    archived: Boolean(item.archived),
    labels: [...(item.labels ?? [])],
    label_colors: { ...(item.label_colors ?? {}) },
    checklist: (item.checklist ?? []).map((entry) => ({
      id: entry.id,
      text: entry.text,
      done: Boolean(entry.done),
    })),
    due_at: item.due_at ?? null,
    remind_at: item.remind_at ?? null,
    remind_weekdays: [...(item.remind_weekdays ?? [])],
    remind_utc_offset_minutes: item.remind_utc_offset_minutes ?? null,
    recurrence: item.recurrence ?? 'none',
  };
}

/** Construct the optimistic local item from a normalized write payload. */
export function optimisticItemFromWrite(
  id: string,
  normalized: ItemWrite,
  existing: Item | null,
  now: string,
): Item {
  return {
    id,
    kind: 'item',
    title: normalized.title ?? null,
    body: normalized.body ?? null,
    status: normalized.status ?? 'note',
    pinned: Boolean(normalized.pinned),
    archived: Boolean(normalized.archived),
    labels: normalized.labels ?? [],
    label_colors: normalized.label_colors ?? {},
    checklist: normalized.checklist ?? [],
    due_at: normalized.due_at ?? null,
    remind_at: normalized.remind_at ?? null,
    remind_weekdays: normalized.remind_weekdays ?? [],
    remind_utc_offset_minutes: normalized.remind_utc_offset_minutes ?? null,
    recurrence: normalized.recurrence ?? 'none',
    version: existing?.version ?? 0,
    created_at: existing?.created_at ?? now,
    updated_at: now,
    deleted_at: existing?.deleted_at ?? null,
  };
}

export function writeFromRule(rule: Rule): RuleWrite {
  return {
    name: rule.name,
    enabled: rule.enabled,
    config: structuredClone(rule.config),
  };
}

export function normalizeRuleWrite(write: RuleWrite): RuleWrite {
  return {
    name: cleanSingleLine(write.name),
    enabled: write.enabled ?? true,
    config: sanitizeWellFormedDeep(structuredClone(write.config)),
  };
}

export function optimisticRuleFromWrite(
  id: string,
  normalized: RuleWrite,
  existing: Rule | null,
  now: string,
): Rule {
  return {
    id,
    name: normalized.name,
    enabled: normalized.enabled ?? true,
    config: structuredClone(normalized.config),
    version: existing?.version ?? 0,
    created_at: existing?.created_at ?? now,
    updated_at: now,
    deleted_at: existing?.deleted_at ?? null,
  };
}

export function hasSchedule(item: Item): boolean {
  return Boolean(item.due_at || item.remind_at);
}

export function isDone(item: Item): boolean {
  return item.status === 'done';
}

export function itemNextDate(item: Item): string | null {
  const dates = [item.due_at, item.remind_at].filter((value): value is string => Boolean(value));
  if (dates.length === 0) return null;
  return dates.sort((a, b) => new Date(a).getTime() - new Date(b).getTime())[0];
}

/**
 * Date used to group an item in the Due view: an explicit due date takes
 * precedence over the reminder, so a reminder that already fired does not make
 * a task due tomorrow look overdue.
 */
export function itemScheduleAnchor(item: Item): string | null {
  return item.due_at ?? item.remind_at ?? null;
}

export function isOverdue(item: Item, now = new Date()): boolean {
  if (item.status === 'done' || item.archived || item.deleted_at) return false;
  const anchor = itemScheduleAnchor(item);
  return anchor !== null && new Date(anchor).getTime() < now.getTime();
}

// ---------------------------------------------------------------------------
// Date helpers for inputs and compact display
// ---------------------------------------------------------------------------

function pad(value: number): string {
  return value.toString().padStart(2, '0');
}

/** Convert an ISO timestamp into the local `YYYY-MM-DDTHH:mm` input value. */
export function toLocalInput(iso: string | null | undefined): string {
  if (!iso) return '';
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return '';
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

/** Convert a `datetime-local` input value into an ISO UTC timestamp. */
export function fromLocalInput(value: string): string | null {
  if (!value) return null;
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? null : date.toISOString();
}

export function startOfLocalDay(date: Date): Date {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate());
}

/** Whether a rule action needs a source item (invalid for schedule triggers). */
export function actionRequiresSource(type: RuleAction['type']): boolean {
  return !(type === 'create_item' || type === 'notify');
}
