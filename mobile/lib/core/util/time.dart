/// Timestamp helpers mirroring the server's fixed-width UTC format
/// (`YYYY-MM-DDTHH:MM:SS.mmmZ`), which keeps SQLite text comparisons
/// chronological and matches the web client's `Date#toISOString` output.
library;

/// Current UTC time formatted with millisecond precision (always `.mmmZ`).
String nowIso() => formatUtcIso(DateTime.now().toUtc());

/// Format [value] (assumed UTC) as `YYYY-MM-DDTHH:MM:SS.mmmZ`.
///
/// Dart's `toIso8601String` omits the fraction when it is zero, so the
/// milliseconds are appended explicitly.
String formatUtcIso(DateTime value) {
  final utc = value.toUtc();
  final millis = utc.millisecond.toString().padLeft(3, '0');
  final base = utc.toIso8601String();
  final dot = base.indexOf('.');
  final head = dot >= 0 ? base.substring(0, dot) : base;
  return '$head.$millis Z'.replaceAll(' ', '');
}

/// Parse a wire timestamp; returns null for null, empty, or invalid input.
DateTime? tryParseIso(String? iso) {
  if (iso == null || iso.isEmpty) return null;
  final parsed = DateTime.tryParse(iso);
  return parsed?.toUtc();
}

/// Client UTC offset in minutes (local = UTC + offset), mirroring the web
/// client's `localUtcOffsetMinutes`.
int localUtcOffsetMinutes(DateTime date) => date.timeZoneOffset.inMinutes;

/// Convert an ISO timestamp to the local `YYYY-MM-DDTHH:mm` input value.
String toLocalInput(String? iso) {
  final date = tryParseIso(iso);
  if (date == null) return '';
  final local = date.toLocal();
  String pad(int value) => value.toString().padLeft(2, '0');
  return '${local.year.toString().padLeft(4, '0')}-${pad(local.month)}-${pad(local.day)}'
      'T${pad(local.hour)}:${pad(local.minute)}';
}

/// Convert a local `YYYY-MM-DDTHH:mm` input value into a UTC ISO timestamp.
String? fromLocalInput(String value) {
  if (value.isEmpty) return null;
  final parsed = DateTime.tryParse(value);
  return parsed == null ? null : formatUtcIso(parsed);
}

/// Chronological comparison for fixed-width UTC ISO strings.
int compareIso(String a, String b) => a.compareTo(b);

/// Whether `a` is strictly earlier than `b`.
bool isIsoBefore(String a, String b) => a.compareTo(b) < 0;
