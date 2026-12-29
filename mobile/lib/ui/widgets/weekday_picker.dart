/// Seven weekday toggle chips for repeating reminders (Monday-first display,
/// Sunday-last, matching the web picker).
library;

import 'package:material_ui/material_ui.dart';

import '../../core/models/enums.dart';
import '../../core/util/text.dart';

class WeekdayPicker extends StatelessWidget {
  const WeekdayPicker(
      {super.key, required this.selected, required this.onChanged});

  final List<ReminderWeekday> selected;
  final ValueChanged<List<ReminderWeekday>> onChanged;

  static const _labels = {
    ReminderWeekday.mon: 'Mon',
    ReminderWeekday.tue: 'Tue',
    ReminderWeekday.wed: 'Wed',
    ReminderWeekday.thu: 'Thu',
    ReminderWeekday.fri: 'Fri',
    ReminderWeekday.sat: 'Sat',
    ReminderWeekday.sun: 'Sun',
  };

  @override
  Widget build(BuildContext context) {
    return Wrap(
      spacing: 8,
      runSpacing: 4,
      children: [
        for (final day in reminderWeekdays)
          FilterChip(
            label: Text(_labels[day]!),
            selected: selected.contains(day),
            onSelected: (isSelected) {
              final next = selected.toSet();
              if (isSelected) {
                next.add(day);
              } else {
                next.remove(day);
              }
              onChanged(next.toList());
            },
          ),
      ],
    );
  }
}
