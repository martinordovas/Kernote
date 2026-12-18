/// Text normalization mirroring `web/src/app/core/item-utils.ts` and the
/// server's `validation.rs`: bounds are measured in Unicode code points and
/// lone UTF-16 surrogates are replaced with U+FFFD so JSON payloads are always
/// accepted by strict parsers (`serde_json`).
library;

import '../models/enums.dart';

const int maxLabelLength = 32;
const int maxLabels = 20;
const int maxChecklistEntries = 100;
const int maxTitleLength = 200;
const int maxBodyLength = 20000;

const List<LabelColor> labelColors = [
  LabelColor.red,
  LabelColor.orange,
  LabelColor.amber,
  LabelColor.green,
  LabelColor.teal,
  LabelColor.blue,
  LabelColor.violet,
  LabelColor.rose,
];

/// Display order for weekday pickers (Monday first).
const List<ReminderWeekday> reminderWeekdays = [
  ReminderWeekday.mon,
  ReminderWeekday.tue,
  ReminderWeekday.wed,
  ReminderWeekday.thu,
  ReminderWeekday.fri,
  ReminderWeekday.sat,
  ReminderWeekday.sun,
];

const List<ReminderWeekday> weekdayCanonicalOrder = [
  ReminderWeekday.sun,
  ReminderWeekday.mon,
  ReminderWeekday.tue,
  ReminderWeekday.wed,
  ReminderWeekday.thu,
  ReminderWeekday.fri,
  ReminderWeekday.sat,
];

/// Replace unpaired UTF-16 surrogates with U+FFFD.
String wellFormedText(String value) {
  var changed = false;
  final buffer = StringBuffer();
  for (var index = 0; index < value.length; index++) {
    final code = value.codeUnitAt(index);
    if (code >= 0xD800 && code <= 0xDBFF) {
      if (index + 1 < value.length) {
        final next = value.codeUnitAt(index + 1);
        if (next >= 0xDC00 && next <= 0xDFFF) {
          buffer.writeCharCode(code);
          buffer.writeCharCode(next);
          index++;
          continue;
        }
      }
      buffer.writeCharCode(0xFFFD);
      changed = true;
    } else if (code >= 0xDC00 && code <= 0xDFFF) {
      buffer.writeCharCode(0xFFFD);
      changed = true;
    } else {
      buffer.writeCharCode(code);
    }
  }
  return changed ? buffer.toString() : value;
}

/// Count Unicode code points the way Rust's `str::chars().count()` does.
int codePointLength(String value) => wellFormedText(value).runes.length;

/// Truncate to [max] Unicode code points, never splitting a surrogate pair.
String truncateChars(String value, int max) {
  final cleaned = wellFormedText(value);
  if (cleaned.length <= max) return cleaned;
  final runes = cleaned.runes;
  if (runes.length <= max) return cleaned;
  return String.fromCharCodes(runes.take(max));
}

String cleanSingleLine(String raw) => wellFormedText(raw)
    .split(RegExp(r'\s+'))
    .where((part) => part.isNotEmpty)
    .join(' ');

String cleanBody(String raw) =>
    wellFormedText(raw).replaceAll('\r\n', '\n').replaceAll('\r', '\n').trim();

/// Strip leading `#` characters, collapse whitespace, and bound the length.
String cleanLabel(String raw) => truncateChars(
    cleanSingleLine(raw).replaceFirst(RegExp(r'^#+'), '').trim(),
    maxLabelLength);

/// Parse a comma-separated label input into normalized, unique, sorted labels.
List<String> parseLabels(String raw, [List<String> existing = const []]) {
  final seen = <String>{for (final label in existing) label.toLowerCase()};
  final result = [...existing];
  for (final piece in raw.split(',')) {
    final label = cleanLabel(piece);
    if (label.isEmpty || seen.contains(label.toLowerCase())) continue;
    seen.add(label.toLowerCase());
    result.add(label);
  }
  return sortLabels(result);
}

List<String> sortLabels(List<String> labels) {
  final sorted = [...labels];
  sorted.sort((a, b) => a.toLowerCase().compareTo(b.toLowerCase()));
  return sorted;
}

/// Keep only valid colors keyed by lowercase label names present in [labels].
Map<String, LabelColor> normalizeLabelColors(
  Map<String, LabelColor>? colors,
  List<String> labels,
) {
  final result = <String, LabelColor>{};
  if (colors == null) return result;
  final valid = {for (final label in labels) label.toLowerCase()};
  for (final entry in colors.entries) {
    final key = cleanLabel(entry.key).toLowerCase();
    if (key.isEmpty ||
        !valid.contains(key) ||
        !labelColors.contains(entry.value)) {
      continue;
    }
    result[key] = entry.value;
  }
  return result;
}
