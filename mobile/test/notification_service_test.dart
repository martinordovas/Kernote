/// Reminder planning tests (pure function, no plugin involved).
library;

import 'package:flutter_test/flutter_test.dart';
import 'package:kernote_mobile/core/models/enums.dart';
import 'package:kernote_mobile/core/models/item.dart';
import 'package:kernote_mobile/core/notifications/notification_service.dart';

Item reminderItem({
  required String id,
  required String remindAt,
  ItemStatus status = ItemStatus.todo,
  bool archived = false,
  List<ReminderWeekday> weekdays = const [],
}) =>
    Item(
      id: id,
      status: status,
      archived: archived,
      remindAt: remindAt,
      remindWeekdays: weekdays,
      version: 1,
      createdAt: '2026-12-01T10:00:00.000Z',
      updatedAt: '2026-12-01T10:00:00.000Z',
    );

void main() {
  final now = DateTime.utc(2026, 12, 16, 10);

  test('plans future open reminders and skips done/archived/past ones', () {
    final plans = planReminders([
      reminderItem(id: 'a', remindAt: '2026-12-17T08:00:00.000Z'),
      reminderItem(id: 'b', remindAt: '2026-12-15T08:00:00.000Z'),
      reminderItem(
          id: 'c',
          remindAt: '2026-12-18T08:00:00.000Z',
          status: ItemStatus.done),
      reminderItem(
          id: 'd', remindAt: '2026-12-19T08:00:00.000Z', archived: true),
      reminderItem(
          id: 'e',
          remindAt: '2026-12-20T08:00:00.000Z',
          weekdays: const [ReminderWeekday.mon]),
    ], now);

    expect(plans.map((plan) => plan.id).toSet(),
        {notificationIdFor('a'), notificationIdFor('e')});
    expect(plans.singleWhere((plan) => plan.weekly).weekly, isTrue);
  });

  test('notification ids are stable for the same entity id', () {
    expect(notificationIdFor('11111111-1111-4111-8111-111111111111'),
        notificationIdFor('11111111-1111-4111-8111-111111111111'));
  });

  test('plan title falls back when the item is untitled', () {
    final plans = planReminders([
      reminderItem(id: 'f', remindAt: '2026-12-17T08:00:00.000Z'),
    ], now);
    expect(plans.single.title, 'Reminder');
  });
}
