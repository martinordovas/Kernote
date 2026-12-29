/// Reminder planning tests (pure function, no plugin involved).
library;

import 'package:flutter_test/flutter_test.dart';
import 'package:kernote_mobile/core/models/enums.dart';
import 'package:kernote_mobile/core/models/item.dart';
import 'package:kernote_mobile/core/models/notification.dart';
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

  group('planFreshAlerts', () {
    final nowUtc = DateTime.utc(2026, 12, 16, 10);
    Notification freshUnread(String id) => Notification(
          id: id,
          title: 'Fresh',
          createdAt: '2026-12-16T09:57:00.000Z',
        );

    test('bootstrap marks existing notifications seen without alerting', () {
      final plan = planFreshAlerts(
        notifications: [freshUnread('a'), freshUnread('b')],
        seen: const <String>{},
        bootstrapSeen: false,
        nowUtc: nowUtc,
      );
      expect(plan.toShow, isEmpty);
      expect(plan.bootstrapSeen, isTrue);
      expect(plan.seen, {'a', 'b'});
    });

    test('alerts only recent unread arrivals', () {
      final plan = planFreshAlerts(
        notifications: [
          freshUnread('new'),
          Notification(
            id: 'old',
            title: 'Old',
            createdAt: '2026-12-10T10:00:00.000Z',
          ),
          Notification(
            id: 'read',
            title: 'Read',
            createdAt: '2026-12-16T09:57:00.000Z',
            readAt: '2026-12-16T09:58:00.000Z',
          ),
          Notification(
            id: 'deleted',
            title: 'Deleted',
            createdAt: '2026-12-16T09:57:00.000Z',
            deletedAt: '2026-12-16T09:58:00.000Z',
          ),
        ],
        seen: const <String>{},
        bootstrapSeen: true,
        nowUtc: nowUtc,
      );
      expect(plan.toShow.map((n) => n.id), ['new']);
      // Add-only seen set: old (outside the window) is still marked seen;
      // read/deleted notifications are skipped entirely, like the web client.
      expect(plan.seen, {'new', 'old'});
    });

    test('never re-alerts an id that was already seen', () {
      final first = planFreshAlerts(
        notifications: [freshUnread('x')],
        seen: const <String>{},
        bootstrapSeen: true,
        nowUtc: nowUtc,
      );
      expect(first.toShow.map((n) => n.id), ['x']);

      // Same notification arrives again (e.g. unread re-toggle): no re-alert.
      final second = planFreshAlerts(
        notifications: [freshUnread('x')],
        seen: first.seen,
        bootstrapSeen: first.bootstrapSeen,
        nowUtc: nowUtc,
      );
      expect(second.toShow, isEmpty);
    });

    test('an empty notification list re-arms the bootstrap guard', () {
      final plan = planFreshAlerts(
        notifications: const [],
        seen: {'a', 'b'},
        bootstrapSeen: true,
        nowUtc: nowUtc,
      );
      expect(plan.bootstrapSeen, isFalse);
      expect(plan.seen, isEmpty);
    });
  });
}
