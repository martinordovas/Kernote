/// Material date + time picker combo producing/consuming the local
/// `YYYY-MM-DDTHH:mm` input format used across the app.
library;

import 'package:material_ui/material_ui.dart';

import '../../core/util/time.dart';

class DateTimeField extends StatelessWidget {
  const DateTimeField({
    super.key,
    required this.value,
    required this.onChanged,
    this.label,
    this.clearLabel = 'Clear',
    this.placeholder,
  });

  /// Local `YYYY-MM-DDTHH:mm` input value (empty string = unset).
  final String value;
  final ValueChanged<String> onChanged;
  final String? label;
  final String clearLabel;
  final String? placeholder;

  Future<void> _pick(BuildContext context) async {
    final current = value.isNotEmpty ? DateTime.tryParse(value) : null;
    final now = DateTime.now();
    final initial =
        current ?? DateTime(now.year, now.month, now.day, now.hour, now.minute);
    final date = await showDatePicker(
      context: context,
      initialDate: initial,
      firstDate: DateTime(2000),
      lastDate: DateTime(2100),
    );
    if (date == null || !context.mounted) return;
    final time = await showTimePicker(
      context: context,
      initialTime: TimeOfDay.fromDateTime(initial),
    );
    if (time == null) return;
    final local =
        DateTime(date.year, date.month, date.day, time.hour, time.minute);
    onChanged(toLocalInput(formatUtcIso(local)));
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final display = value.isNotEmpty ? toLocalInput(value) : null;
    return InputDecorator(
      decoration: InputDecoration(
        labelText: label,
        hintText: placeholder,
        suffixIcon: value.isNotEmpty
            ? IconButton(
                tooltip: clearLabel,
                icon: const Icon(Icons.close, size: 20),
                onPressed: () => onChanged(''),
              )
            : const Icon(Icons.event, size: 20),
      ),
      child: InkWell(
        onTap: () => _pick(context),
        child: Padding(
          padding: const EdgeInsets.symmetric(vertical: 4),
          child: display == null
              ? Text(placeholder ?? '—',
                  style: TextStyle(color: theme.colorScheme.onSurfaceVariant))
              : Text(display.replaceFirst('T', ' ')),
        ),
      ),
    );
  }
}
