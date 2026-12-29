/// Date/duration display formatting matching the web client's `I18nService`.
library;

import '../util/time.dart';
import 'strings.dart';

const _monthNames = [
  'Jan',
  'Feb',
  'Mar',
  'Apr',
  'May',
  'Jun',
  'Jul',
  'Aug',
  'Sep',
  'Oct',
  'Nov',
  'Dec',
];

String _two(int value) => value.toString().padLeft(2, '0');

String _clock(DateTime local) => '${_two(local.hour)}:${_two(local.minute)}';

DateTime? _startOfLocalDay(DateTime value) =>
    DateTime(value.year, value.month, value.day);

/// "Today 14:30", "Tomorrow 09:00", "Dec 20, 14:30", "Dec 20, 2025 14:30".
String formatDateTime(I18n i18n, String? iso) {
  final parsed = tryParseIso(iso);
  if (parsed == null) return '';
  final local = parsed.toLocal();
  final time = _clock(local);
  final now = DateTime.now();
  final today = _startOfLocalDay(now);
  final tomorrow = today?.add(const Duration(days: 1));
  final yesterday = today?.subtract(const Duration(days: 1));
  final day = _startOfLocalDay(local);
  if (day == today) return i18n.t('date.today', {'time': time});
  if (day == tomorrow) return i18n.t('date.tomorrow', {'time': time});
  if (day == yesterday) return i18n.t('date.yesterday', {'time': time});
  final date = '${_monthNames[local.month - 1]} ${local.day}';
  if (local.year == now.year) {
    return i18n.t('date.monthDayTime', {'date': date, 'time': time});
  }
  return i18n.t('date.monthDayYearTime', {
    'date': date,
    'year': local.year.toString(),
    'time': time,
  });
}

/// "1 minute" .. "5 years" for rule delays.
String formatDurationMinutes(I18n i18n, int minutes) {
  if (minutes % (60 * 24) == 0) {
    final days = minutes ~/ (60 * 24);
    return days == 1
        ? i18n.t('duration.day')
        : i18n.t('duration.days', {'count': '$days'});
  }
  if (minutes % 60 == 0) {
    final hours = minutes ~/ 60;
    return hours == 1
        ? i18n.t('duration.hour')
        : i18n.t('duration.hours', {'count': '$hours'});
  }
  return minutes == 1
      ? i18n.t('duration.minute')
      : i18n.t('duration.minutes', {'count': '$minutes'});
}

/// "every hour" / "every day" / "every N minutes" for schedule triggers.
String formatScheduleInterval(I18n i18n, int minutes) {
  if (minutes == 60) return i18n.t('rule.trigger.everyHour');
  if (minutes == 1440) return i18n.t('rule.trigger.everyDay');
  return i18n.t('rule.trigger.schedule',
      {'duration': formatDurationMinutes(i18n, minutes)});
}
