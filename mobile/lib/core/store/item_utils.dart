/// Normalization and optimistic-entity helpers mirroring the web client's
/// `item-utils.ts` and the server's `validation.rs`. Everything the store
/// persists locally goes through these functions so optimistic state looks
/// exactly like what the server will keep.
library;

import 'dart:convert';

import 'package:uuid/uuid.dart';

import '../models/enums.dart';
import '../models/item.dart';
import '../models/rule.dart';
import '../util/text.dart';
import '../util/time.dart';

const _uuid = Uuid();

/// UUID v4 used for offline entity ids.
String newId() => _uuid.v4();

// ---------------------------------------------------------------------------
// Weekday reminders
// ---------------------------------------------------------------------------

List<ReminderWeekday> sortReminderWeekdays(Iterable<ReminderWeekday> weekdays) {
  final unique = weekdays.toSet().toList();
  unique.sort((a, b) =>
      weekdayCanonicalOrder.indexOf(a) - weekdayCanonicalOrder.indexOf(b));
  return unique;
}

/// Local weekday (with respect to [offsetMinutes]) of an ISO timestamp.
ReminderWeekday reminderWeekdayFor(String iso, int offsetMinutes) {
  final parsed = tryParseIso(iso);
  if (parsed == null) return ReminderWeekday.sun;
  final shifted = parsed.add(Duration(minutes: offsetMinutes));
  return weekdayCanonicalOrder[shifted.weekday % 7];
}

/// Earliest timestamp on or after [iso] whose local weekday is selected.
String alignReminderWeekday(
    String iso, List<ReminderWeekday> weekdays, int offsetMinutes) {
  if (weekdays.isEmpty) return iso;
  final start = tryParseIso(iso);
  if (start == null) return iso;
  final days = weekdays.toSet();
  if (days.contains(reminderWeekdayFor(iso, offsetMinutes))) {
    return formatUtcIso(start);
  }
  for (var day = 1; day <= 7; day++) {
    final candidate = formatUtcIso(start.add(Duration(days: day)));
    if (days.contains(reminderWeekdayFor(candidate, offsetMinutes))) {
      return candidate;
    }
  }
  return formatUtcIso(start);
}

/// Local input value for the next selected weekday at a rounded time.
String nextLocalReminderForWeekdays(List<ReminderWeekday> weekdays,
    [DateTime? from]) {
  var base = (from ?? DateTime.now()).toUtc();
  base = base.subtract(Duration(
    seconds: base.second,
    milliseconds: base.millisecond,
    microseconds: base.microsecond,
  ));
  if (base.minute != 0) {
    final ceilMinutes = ((base.minute + 4) ~/ 5) * 5;
    base = base.add(Duration(minutes: ceilMinutes - base.minute));
  }
  final iso = formatUtcIso(base);
  if (weekdays.isEmpty) return toLocalInput(iso);
  final aligned = alignReminderWeekday(
      iso, weekdays, localUtcOffsetMinutes(base.toLocal()));
  return toLocalInput(aligned);
}

// ---------------------------------------------------------------------------
// Item normalization
// ---------------------------------------------------------------------------

List<ChecklistEntry> normalizeChecklist(List<ChecklistEntry> entries) {
  final result = <ChecklistEntry>[];
  for (final entry in entries) {
    final id = entry.id.isNotEmpty ? entry.id : newId();
    final text = truncateChars(cleanSingleLine(entry.text), 500);
    if (text.isEmpty) continue;
    result.add(ChecklistEntry(id: id, text: text, done: entry.done));
    if (result.length >= maxChecklistEntries) break;
  }
  return result;
}

/// Normalize a write payload locally so optimistic items look like what the
/// server will persist. Mirrors `crates/core/src/validation.rs`.
ItemWrite normalizeItemWrite(ItemWrite write) {
  final title = write.title != null && write.title!.isNotEmpty
      ? truncateChars(cleanSingleLine(write.title!), maxTitleLength)
      : '';
  final body = write.body != null && write.body!.isNotEmpty
      ? truncateChars(cleanBody(write.body!), maxBodyLength)
      : '';

  // Preserve the first spelling of case-insensitively duplicated labels, then
  // sort like the server validation does.
  final seenLabels = <String>{};
  final uniqueLabels = <String>[];
  for (final rawLabel in write.labels) {
    final label = cleanLabel(rawLabel);
    if (label.isEmpty || seenLabels.contains(label.toLowerCase())) continue;
    seenLabels.add(label.toLowerCase());
    uniqueLabels.add(label);
  }
  final labels = sortLabels(uniqueLabels).take(maxLabels).toList();
  final labelColors = normalizeLabelColors(write.labelColors, labels);
  final checklist = normalizeChecklist(write.checklist);

  final dueAt = write.dueAt != null ? _normalizeTimestamp(write.dueAt!) : null;
  var remindAt =
      write.remindAt != null ? _normalizeTimestamp(write.remindAt!) : null;
  var weekdays = sortReminderWeekdays(
    write.remindWeekdays.where((day) => weekdayCanonicalOrder.contains(day)),
  );
  int? remindUtcOffsetMinutes;
  if (weekdays.isNotEmpty && remindAt != null) {
    // Zone offset at the reminder instant (DST-aware), like the web client.
    remindUtcOffsetMinutes = write.remindUtcOffsetMinutes ??
        localUtcOffsetMinutes(DateTime.parse(remindAt).toLocal());
    remindAt = alignReminderWeekday(remindAt, weekdays, remindUtcOffsetMinutes);
  } else {
    weekdays = [];
    remindUtcOffsetMinutes = null;
  }

  var status = write.status;
  // Dated items are tasks unless explicitly completed.
  if (status == ItemStatus.note && (dueAt != null || remindAt != null)) {
    status = ItemStatus.todo;
  }
  var recurrence = write.recurrence;
  if (dueAt == null && remindAt == null) recurrence = Recurrence.none;

  return ItemWrite(
    title: title.isEmpty ? null : title,
    body: body.isEmpty ? null : body,
    status: status,
    pinned: write.pinned,
    archived: write.archived,
    labels: labels,
    labelColors: labelColors,
    checklist: checklist,
    dueAt: dueAt,
    remindAt: remindAt,
    remindWeekdays: weekdays,
    remindUtcOffsetMinutes: remindUtcOffsetMinutes,
    recurrence: recurrence,
  );
}

bool itemWriteHasContent(ItemWrite write) =>
    (write.title != null && write.title!.trim().isNotEmpty) ||
    (write.body != null && write.body!.trim().isNotEmpty) ||
    write.checklist.any((entry) => entry.text.trim().isNotEmpty);

/// Re-format a timestamp to the canonical millisecond UTC form, or null when
/// it cannot be parsed.
String? _normalizeTimestamp(String iso) {
  final parsed = tryParseIso(iso);
  return parsed == null ? null : formatUtcIso(parsed);
}

/// Build the editable replacement payload for an existing item.
ItemWrite writeFromItem(Item item) => ItemWrite(
      title: item.title,
      body: item.body,
      status: item.status,
      pinned: item.pinned,
      archived: item.archived,
      labels: [...item.labels],
      labelColors: {...item.labelColors},
      checklist: [
        for (final entry in item.checklist)
          ChecklistEntry(id: entry.id, text: entry.text, done: entry.done)
      ],
      dueAt: item.dueAt,
      remindAt: item.remindAt,
      remindWeekdays: [...item.remindWeekdays],
      remindUtcOffsetMinutes: item.remindUtcOffsetMinutes,
      recurrence: item.recurrence,
    );

/// Construct the optimistic local item from a normalized write payload.
Item optimisticItemFromWrite(
        String id, ItemWrite normalized, Item? existing, String now) =>
    Item(
      id: id,
      kind: ItemKind.item,
      title: normalized.title,
      body: normalized.body,
      status: normalized.status,
      pinned: normalized.pinned,
      archived: normalized.archived,
      labels: normalized.labels,
      labelColors: normalized.labelColors,
      checklist: normalized.checklist,
      dueAt: normalized.dueAt,
      remindAt: normalized.remindAt,
      remindWeekdays: normalized.remindWeekdays,
      remindUtcOffsetMinutes: normalized.remindUtcOffsetMinutes,
      recurrence: normalized.recurrence,
      version: existing?.version ?? 0,
      createdAt: existing?.createdAt ?? now,
      updatedAt: now,
      deletedAt: existing?.deletedAt,
    );

// ---------------------------------------------------------------------------
// Rule normalization
// ---------------------------------------------------------------------------

RuleWrite writeFromRule(Rule rule) => RuleWrite(
    name: rule.name,
    enabled: rule.enabled,
    config: _deepCopyConfig(rule.config));

RuleWrite normalizeRuleWrite(RuleWrite write) => RuleWrite(
      name: cleanSingleLine(write.name),
      enabled: write.enabled,
      config: _deepCopyConfig(write.config),
    );

Rule optimisticRuleFromWrite(
        String id, RuleWrite normalized, Rule? existing, String now) =>
    Rule(
      id: id,
      name: normalized.name,
      enabled: normalized.enabled,
      config: _deepCopyConfig(normalized.config),
      version: existing?.version ?? 0,
      createdAt: existing?.createdAt ?? now,
      updatedAt: now,
      deletedAt: existing?.deletedAt,
    );

/// Deep-copy a config, replacing any lone surrogates in strings with U+FFFD
/// so strict parsers (`serde_json`) always accept the payload. A plain
/// `jsonEncode`/`jsonDecode` round trip preserves lone surrogates, so every
/// string is sanitized explicitly.
RuleConfig _deepCopyConfig(RuleConfig config) {
  final decoded = jsonDecode(jsonEncode(config.toJson()));
  return RuleConfig.fromJson(
      _sanitizeWellFormed(decoded) as Map<String, Object?>);
}

Object? _sanitizeWellFormed(Object? value) {
  if (value is String) return wellFormedText(value);
  if (value is List) {
    return [for (final entry in value) _sanitizeWellFormed(entry)];
  }
  if (value is Map) {
    final result = <String, Object?>{};
    for (final entry in value.entries) {
      result[entry.key.toString()] = _sanitizeWellFormed(entry.value);
    }
    return result;
  }
  return value;
}

// ---------------------------------------------------------------------------
// View helpers
// ---------------------------------------------------------------------------

bool hasSchedule(Item item) => item.dueAt != null || item.remindAt != null;

bool isDone(Item item) => item.status == ItemStatus.done;

String? itemNextDate(Item item) {
  final dates = [item.dueAt, item.remindAt].whereType<String>().toList()
    ..sort();
  return dates.isEmpty ? null : dates.first;
}

/// Date used to group an item in the Due view: an explicit due date takes
/// precedence over the reminder.
String? itemScheduleAnchor(Item item) => item.dueAt ?? item.remindAt;

bool isOverdue(Item item, [DateTime? now]) {
  if (item.status == ItemStatus.done || item.archived || item.isDeleted) {
    return false;
  }
  final anchor = itemScheduleAnchor(item);
  final anchorDate = tryParseIso(anchor);
  return anchorDate != null &&
      anchorDate.isBefore((now ?? DateTime.now()).toUtc());
}

/// Whether a rule action needs a source item (invalid for schedule triggers).
bool actionRequiresSource(String actionType) =>
    actionType != 'create_item' && actionType != 'notify';
