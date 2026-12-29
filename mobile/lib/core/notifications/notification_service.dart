/// Local notification bridge for the mobile client.
///
/// Two features:
///
/// 1. **Reminder scheduling** — after every local change or sync, the next
///    `remind_at` of each open, non-archived item is scheduled as a local OS
///    notification so reminders fire even when the app is closed. Weekly
///    reminders repeat by weekday/time; one-shot reminders fire once and are
///    rescheduled when the server advances `remind_at`.
/// 2. **Fresh alerts** — notifications arriving via sync that have never been
///    seen are shown immediately.
///
/// The reconcile logic is a pure function (`planReminders`) so it is testable
/// without the plugin. All plugin calls are defensive: if local notifications
/// are unsupported, the app keeps working without them.
library;

import 'package:flutter/foundation.dart';
import 'package:flutter_local_notifications/flutter_local_notifications.dart';
import 'package:timezone/data/latest_all.dart' as tzdata;
import 'package:timezone/timezone.dart' as tz;

import '../models/item.dart';
import '../models/notification.dart';
import '../util/time.dart';

class ReminderPlan {
  const ReminderPlan({
    required this.id,
    required this.when,
    required this.weekly,
    required this.title,
    required this.body,
  });

  final int id;
  final DateTime when;
  final bool weekly;
  final String title;
  final String? body;

  @override
  bool operator ==(Object other) =>
      other is ReminderPlan &&
      other.id == id &&
      other.when == when &&
      other.weekly == weekly &&
      other.title == title &&
      other.body == body;

  @override
  int get hashCode => Object.hash(id, when, weekly, title, body);
}

/// Stable small integer notification id derived from a UUID string.
int notificationIdFor(String id) =>
    id.codeUnits.fold<int>(7, (acc, unit) => ((acc * 31) + unit) & 0x7fffffff);

/// Compute the desired local reminder notifications for [items].
List<ReminderPlan> planReminders(List<Item> items, DateTime nowUtc) {
  final plans = <ReminderPlan>[];
  final seenIds = <int>{};
  for (final item in items) {
    if (item.isDeleted || item.archived || item.status.name == 'done') continue;
    final remindAt = item.remindAt;
    if (remindAt == null) continue;
    final when = tryParseIso(remindAt);
    if (when == null || !when.isAfter(nowUtc)) continue;
    final id = notificationIdFor(item.id);
    if (seenIds.contains(id)) continue;
    seenIds.add(id);
    final title =
        item.title?.isNotEmpty == true ? 'Reminder: ${item.title}' : 'Reminder';
    plans.add(ReminderPlan(
      id: id,
      when: when,
      weekly: item.remindWeekdays.isNotEmpty,
      title: title,
      body: item.body,
    ));
  }
  plans.sort((a, b) => a.when.compareTo(b.when));
  return plans;
}

/// Decision output of [planFreshAlerts].
class FreshAlertPlan {
  const FreshAlertPlan({
    required this.toShow,
    required this.seen,
    required this.bootstrapSeen,
  });

  final List<Notification> toShow;
  final Set<String> seen;
  final bool bootstrapSeen;
}

/// Pure planner for fresh notification alerts.
///
/// The first call after boot (or after a local reset, signalled by an empty
/// notification list) marks every current notification seen without alerting,
/// so account history never replays on a fresh device. Afterwards only recent
/// unread arrivals (created within the last 5 minutes, up to 1 minute in the
/// future) are shown, mirroring the web client's bootstrap and recency guards.
/// The seen set is add-only: marking a notification unread again never
/// re-alerts it.
FreshAlertPlan planFreshAlerts({
  required List<Notification> notifications,
  required Set<String> seen,
  required bool bootstrapSeen,
  required DateTime nowUtc,
}) {
  if (notifications.isEmpty) {
    return const FreshAlertPlan(
        toShow: [], seen: <String>{}, bootstrapSeen: false);
  }
  final nextSeen = {...seen};
  if (!bootstrapSeen) {
    nextSeen.addAll(notifications.map((n) => n.id));
    return FreshAlertPlan(
        toShow: const [], seen: nextSeen, bootstrapSeen: true);
  }
  final windowStart = nowUtc.subtract(const Duration(minutes: 5));
  final windowEnd = nowUtc.add(const Duration(minutes: 1));
  final toShow = <Notification>[];
  for (final notification in notifications) {
    if (notification.isRead || notification.isDeleted) continue;
    if (nextSeen.contains(notification.id)) continue;
    nextSeen.add(notification.id);
    final createdAt = tryParseIso(notification.createdAt);
    if (createdAt == null ||
        createdAt.isBefore(windowStart) ||
        createdAt.isAfter(windowEnd)) {
      continue;
    }
    toShow.add(notification);
  }
  return FreshAlertPlan(toShow: toShow, seen: nextSeen, bootstrapSeen: true);
}

class NotificationService extends ChangeNotifier {
  NotificationService({FlutterLocalNotificationsPlugin? plugin})
      : _plugin = plugin ?? FlutterLocalNotificationsPlugin();

  static const _channelId = 'kernote_notifications';
  static const _channelName = 'Kernote notifications';

  final FlutterLocalNotificationsPlugin _plugin;

  bool _initialized = false;
  bool _supported = false;
  Map<int, ReminderPlan> _scheduled = {};
  bool _bootstrapSeen = false;
  final Set<String> _seenNotificationIds = {};

  bool get supported => _supported;

  Future<bool> init() async {
    try {
      tzdata.initializeTimeZones();
      const settings = InitializationSettings(
        android: AndroidInitializationSettings('@mipmap/ic_launcher'),
        iOS: DarwinInitializationSettings(),
      );
      final result = await _plugin.initialize(settings);
      _initialized = true;
      _supported = result ?? true;
    } catch (error) {
      debugPrint('Kernote: local notifications unavailable. $error');
      _supported = false;
    }
    notifyListeners();
    return _supported;
  }

  Future<bool> requestPermission() async {
    if (!_initialized) return false;
    try {
      await _plugin
          .resolvePlatformSpecificImplementation<
              AndroidFlutterLocalNotificationsPlugin>()
          ?.requestNotificationsPermission();
      final iosGranted = await _plugin
          .resolvePlatformSpecificImplementation<
              IOSFlutterLocalNotificationsPlugin>()
          ?.requestPermissions(alert: true, badge: true, sound: true);
      return iosGranted ?? true;
    } catch (_) {
      return false;
    }
  }

  Future<void> showTest() async {
    if (!_supported) return;
    try {
      await _plugin.show(
        0,
        'Kernote',
        'Notifications are working.',
        _details(),
      );
    } catch (_) {
      // Ignore.
    }
  }

  /// Reconcile scheduled reminders with the current item set.
  Future<void> reconcileReminders(List<Item> items) async {
    if (!_supported) return;
    final desired = {
      for (final plan in planReminders(items, DateTime.now().toUtc()))
        plan.id: plan
    };
    try {
      // Cancel plans that changed or disappeared.
      for (final entry in _scheduled.entries) {
        final current = desired[entry.key];
        if (current == null || current != entry.value) {
          await _plugin.cancel(entry.key);
        }
      }
      // Schedule new or changed plans.
      for (final plan in desired.values) {
        final current = _scheduled[plan.id];
        if (current != plan) {
          await _plugin.zonedSchedule(
            plan.id,
            plan.title,
            plan.body,
            tz.TZDateTime.from(plan.when.toUtc(), tz.local),
            _details(),
            androidScheduleMode: AndroidScheduleMode.inexactAllowWhileIdle,
            uiLocalNotificationDateInterpretation:
                UILocalNotificationDateInterpretation.absoluteTime,
            matchDateTimeComponents:
                plan.weekly ? DateTimeComponents.dayOfWeekAndTime : null,
          );
        }
      }
      _scheduled = desired;
    } catch (error) {
      debugPrint('Kernote: reminder scheduling failed. $error');
    }
  }

  /// Show fresh unread notifications arriving via sync, at most once each.
  /// All decisions live in [planFreshAlerts] (pure and unit tested); this
  /// method only performs the plugin calls for the resulting alerts.
  Future<void> alertFresh(List<Notification> notifications) async {
    if (!_supported) return;
    final plan = planFreshAlerts(
      notifications: notifications,
      seen: _seenNotificationIds,
      bootstrapSeen: _bootstrapSeen,
      nowUtc: DateTime.now().toUtc(),
    );
    _seenNotificationIds
      ..clear()
      ..addAll(plan.seen);
    _bootstrapSeen = plan.bootstrapSeen;
    for (final notification in plan.toShow) {
      try {
        await _plugin.show(
          notificationIdFor(notification.id),
          notification.title,
          notification.body,
          _details(),
        );
      } catch (_) {
        // Ignore.
      }
    }
  }

  Future<void> cancelAll() async {
    if (!_initialized) return;
    try {
      await _plugin.cancelAll();
    } catch (_) {
      // Ignore.
    }
    _scheduled = {};
    _seenNotificationIds.clear();
    _bootstrapSeen = false;
  }

  NotificationDetails _details() => const NotificationDetails(
        android: AndroidNotificationDetails(
          _channelId,
          _channelName,
          channelDescription: 'Reminders and automation notifications',
          importance: Importance.high,
          priority: Priority.high,
        ),
        iOS: DarwinNotificationDetails(),
      );
}
