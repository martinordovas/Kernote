/// Timestamp helpers: the wire format is always `YYYY-MM-DDTHH:MM:SS.mmmZ`.
library;

import 'package:flutter_test/flutter_test.dart';
import 'package:kernote_mobile/core/util/time.dart';

void main() {
  test('nowIso has millisecond precision and Z suffix', () {
    final now = nowIso();
    expect(
        now, matches(RegExp(r'^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z$')));
  });

  test('formatUtcIso keeps milliseconds even when zero', () {
    expect(
      formatUtcIso(DateTime.utc(2026, 12, 16, 10)),
      '2026-12-16T10:00:00.000Z',
    );
    expect(
      formatUtcIso(DateTime.utc(2026, 12, 16, 10, 30, 5, 123)),
      '2026-12-16T10:30:05.123Z',
    );
  });

  test('local input round-trips through UTC', () {
    final iso = fromLocalInput('2026-12-20T14:30');
    expect(iso, isNotNull);
    final local = toLocalInput(iso);
    expect(local, '2026-12-20T14:30');
  });

  test('fromLocalInput rejects empty input', () {
    expect(fromLocalInput(''), isNull);
  });

  test('tryParseIso is null-safe', () {
    expect(tryParseIso(null), isNull);
    expect(tryParseIso(''), isNull);
    expect(tryParseIso('2026-12-16T10:00:00.000Z'),
        DateTime.utc(2026, 12, 16, 10));
  });
}
