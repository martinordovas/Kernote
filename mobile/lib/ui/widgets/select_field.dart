/// Dropdown form field with Material styling used for enums and short option
/// lists.
library;

import 'package:material_ui/material_ui.dart';

class SelectOption<T> {
  const SelectOption(this.value, this.label);

  final T value;
  final String label;
}

class SelectField<T> extends StatelessWidget {
  const SelectField({
    super.key,
    required this.value,
    required this.options,
    required this.onChanged,
    this.label,
    this.hint,
  });

  final T? value;
  final List<SelectOption<T>> options;
  final ValueChanged<T> onChanged;
  final String? label;
  final String? hint;

  @override
  Widget build(BuildContext context) {
    return DropdownButtonFormField<T>(
      initialValue: value,
      decoration: InputDecoration(labelText: label, hintText: hint),
      items: [
        for (final option in options)
          DropdownMenuItem<T>(value: option.value, child: Text(option.label)),
      ],
      onChanged: (next) {
        if (next != null) onChanged(next);
      },
    );
  }
}
