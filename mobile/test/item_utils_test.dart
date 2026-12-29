/// Normalization parity tests — mirror the cases from the web client's
/// `item-utils.spec.ts`.
library;

import 'package:flutter_test/flutter_test.dart';
import 'package:kernote_mobile/core/models/enums.dart';
import 'package:kernote_mobile/core/models/item.dart';
import 'package:kernote_mobile/core/store/item_utils.dart';
import 'package:kernote_mobile/core/util/text.dart';

void main() {
  group('text normalization', () {
    test('counts code points, not UTF-16 units', () {
      expect(codePointLength('😀'), 1);
      expect('😀'.length, 2);
      expect(truncateChars('😀😀😀', 2), '😀😀');
    });

    test('truncation never splits a surrogate pair', () {
      final result = truncateChars('😀a', 1);
      expect(result, '😀');
    });

    test('replaces lone surrogates with U+FFFD', () {
      final lone = String.fromCharCode(0xD83D);
      expect(wellFormedText(lone), '\uFFFD');
      expect(wellFormedText('a${lone}b'), 'a\uFFFDb');
    });

    test('cleanLabel strips hashes and bounds length', () {
      expect(cleanLabel('  ##Urgent  '), 'Urgent');
      expect(cleanLabel('#${'a' * 60}').runes.length, 32);
    });

    test('parseLabels dedupes case-insensitively, keeping first spelling', () {
      expect(parseLabels('work, WORK, errands'), ['errands', 'work']);
    });
  });

  group('item normalization', () {
    test('normalizes titles, bodies, and labels', () {
      final normalized = normalizeItemWrite(const ItemWrite(
        title: '  hello   world  ',
        body: 'line1\r\nline2',
        labels: ['b', 'A', 'a'],
        labelColors: {'a': LabelColor.red, 'zzz': LabelColor.blue},
      ));
      expect(normalized.title, 'hello world');
      expect(normalized.body, 'line1\nline2');
      // Case-insensitive duplicates keep the first spelling, then sort.
      expect(normalized.labels, ['A', 'b']);
      expect(normalized.labelColors, {'a': LabelColor.red});
    });

    test('promotes dated notes to todos', () {
      final normalized = normalizeItemWrite(const ItemWrite(
        body: 'task',
        status: ItemStatus.note,
        dueAt: '2026-12-20T10:00:00.000Z',
      ));
      expect(normalized.status, ItemStatus.todo);
    });

    test('clears recurrence when no dates remain', () {
      final normalized = normalizeItemWrite(const ItemWrite(
        body: 'note',
        recurrence: Recurrence.daily,
      ));
      expect(normalized.recurrence, Recurrence.none);
    });

    test('normalizes checklist entries (ids, single line, bounded)', () {
      final normalized = normalizeItemWrite(ItemWrite(
        body: 'x',
        checklist: [
          const ChecklistEntry(id: '', text: 'do  the   thing'),
          ChecklistEntry(id: 'k1', text: 'x' * 600),
          const ChecklistEntry(id: 'k2', text: ''),
        ],
      ));
      expect(normalized.checklist, hasLength(2));
      expect(normalized.checklist[0].id, isNotEmpty);
      expect(normalized.checklist[0].text, 'do the thing');
      expect(normalized.checklist[1].text.runes.length, 500);
    });

    test('keeps a completion status on a dated item', () {
      final normalized = normalizeItemWrite(const ItemWrite(
        body: 'done task',
        status: ItemStatus.done,
        dueAt: '2026-12-20T10:00:00.000Z',
      ));
      expect(normalized.status, ItemStatus.done);
    });
  });

  group('weekday reminders', () {
    test('aligns a reminder to the next selected local weekday', () {
      // 2026-12-16 is a Wednesday.
      final aligned = alignReminderWeekday(
        '2026-12-16T10:00:00.000Z',
        const [ReminderWeekday.fri],
        0,
      );
      expect(aligned, '2026-12-18T10:00:00.000Z');
    });

    test('keeps the timestamp when its weekday is already selected', () {
      final aligned = alignReminderWeekday(
        '2026-12-16T10:00:00.000Z',
        const [ReminderWeekday.wed],
        0,
      );
      expect(aligned, '2026-12-16T10:00:00.000Z');
    });

    test('sorts weekdays in canonical Sunday-first order', () {
      expect(
        sortReminderWeekdays(const [
          ReminderWeekday.fri,
          ReminderWeekday.mon,
          ReminderWeekday.sun
        ]),
        [ReminderWeekday.sun, ReminderWeekday.mon, ReminderWeekday.fri],
      );
    });
  });

  group('view helpers', () {
    test('schedule anchor prefers due_at over remind_at', () {
      final item = Item(
        id: '1',
        status: ItemStatus.todo,
        dueAt: '2026-12-20T10:00:00.000Z',
        remindAt: '2026-12-19T10:00:00.000Z',
        version: 1,
        createdAt: '2026-12-01T10:00:00.000Z',
        updatedAt: '2026-12-01T10:00:00.000Z',
      );
      expect(itemScheduleAnchor(item), item.dueAt);
      expect(isOverdue(item, DateTime.parse('2026-12-22T00:00:00Z')), isTrue);
    });

    test('done and archived items are never overdue', () {
      final item = Item(
        id: '1',
        status: ItemStatus.done,
        dueAt: '2026-12-01T10:00:00.000Z',
        version: 1,
        createdAt: '2026-12-01T10:00:00.000Z',
        updatedAt: '2026-12-01T10:00:00.000Z',
      );
      expect(isOverdue(item, DateTime.parse('2026-12-22T00:00:00Z')), isFalse);
    });
  });
}
