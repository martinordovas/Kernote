/// Wire enums mirroring the OpenAPI contract (`crates/core/src/models.rs`).
///
/// All values are serialized as lowercase snake-case strings (`serde`'s
/// `rename_all`). Dart enum identifiers already match, so `name` is the wire
/// value. Parsing is tolerant: unknown values fall back to the default so a
/// forward-compatible server never bricks an older client.
library;

enum ItemKind {
  item;

  static ItemKind parse(Object? raw) => values
      .firstWhere((value) => value.name == raw, orElse: () => ItemKind.item);
}

enum ItemStatus {
  note,
  todo,
  done;

  static ItemStatus parse(Object? raw) => values
      .firstWhere((value) => value.name == raw, orElse: () => ItemStatus.note);
}

enum Recurrence {
  none,
  daily,
  weekly,
  monthly;

  static Recurrence parse(Object? raw) => values
      .firstWhere((value) => value.name == raw, orElse: () => Recurrence.none);
}

enum LabelColor {
  red,
  orange,
  amber,
  green,
  teal,
  blue,
  violet,
  rose;

  static LabelColor? parse(Object? raw) {
    for (final value in values) {
      if (value.name == raw) return value;
    }
    return null;
  }
}

/// Weekday names for repeating reminders. Ordered Sunday (0) through Saturday
/// (6) to match the canonical order used by validation.
enum ReminderWeekday {
  sun,
  mon,
  tue,
  wed,
  thu,
  fri,
  sat;

  static ReminderWeekday? parse(Object? raw) {
    for (final value in values) {
      if (value.name == raw) return value;
    }
    return null;
  }
}

enum ThemePreference {
  system,
  light,
  dark;

  static ThemePreference parse(Object? raw) =>
      values.firstWhere((value) => value.name == raw,
          orElse: () => ThemePreference.system);
}

enum AccentColor {
  emerald,
  blue,
  violet,
  rose,
  amber;

  static AccentColor parse(Object? raw) =>
      values.firstWhere((value) => value.name == raw,
          orElse: () => AccentColor.emerald);
}

enum SyncEntity {
  item,
  rule,
  notification,
  settings;

  static SyncEntity parse(Object? raw) => values
      .firstWhere((value) => value.name == raw, orElse: () => SyncEntity.item);
}

enum SyncOutcome {
  applied,
  conflict,
  rejected;

  static SyncOutcome parse(Object? raw) =>
      values.firstWhere((value) => value.name == raw,
          orElse: () => SyncOutcome.rejected);
}
