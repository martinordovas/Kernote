/// Label badge chips with the fixed per-label palette, plus the 8-color
/// picker row used in the editors.
library;

import 'package:material_ui/material_ui.dart';

import '../../core/models/enums.dart';
import '../../core/util/text.dart';

Color labelColorValue(LabelColor color) {
  switch (color) {
    case LabelColor.red:
      return const Color(0xFFE53935);
    case LabelColor.orange:
      return const Color(0xFFFB8C00);
    case LabelColor.amber:
      return const Color(0xFFF9A825);
    case LabelColor.green:
      return const Color(0xFF43A047);
    case LabelColor.teal:
      return const Color(0xFF00897B);
    case LabelColor.blue:
      return const Color(0xFF1E88E5);
    case LabelColor.violet:
      return const Color(0xFF8E24AA);
    case LabelColor.rose:
      return const Color(0xFFD81B60);
  }
}

class LabelChip extends StatelessWidget {
  const LabelChip(
      {super.key, required this.label, this.color, this.onTap, this.onDeleted});

  final String label;
  final LabelColor? color;
  final VoidCallback? onTap;
  final VoidCallback? onDeleted;

  @override
  Widget build(BuildContext context) {
    final value = color != null ? labelColorValue(color!) : null;
    final chip = Chip(
      label: Text('#$label'),
      visualDensity: VisualDensity.compact,
      labelStyle: TextStyle(
        fontSize: 12,
        fontWeight: FontWeight.w600,
        color: value != null
            ? Color.alphaBlend(value.withValues(alpha: 0.9),
                Colors.black.withValues(alpha: 0.55))
            : null,
      ),
      backgroundColor: value?.withValues(alpha: 0.18),
      side: BorderSide.none,
      onDeleted: onDeleted,
      deleteIcon: onDeleted != null ? const Icon(Icons.close, size: 16) : null,
    );
    return onTap != null ? GestureDetector(onTap: onTap, child: chip) : chip;
  }
}

class LabelColorPicker extends StatelessWidget {
  const LabelColorPicker({
    super.key,
    required this.value,
    required this.onChanged,
    this.noColorLabel = 'No color',
  });

  final LabelColor? value;
  final ValueChanged<LabelColor?> onChanged;
  final String noColorLabel;

  @override
  Widget build(BuildContext context) {
    return Wrap(
      spacing: 10,
      runSpacing: 6,
      crossAxisAlignment: WrapCrossAlignment.center,
      children: [
        InkWell(
          borderRadius: BorderRadius.circular(20),
          onTap: () => onChanged(null),
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
            child: Text(noColorLabel,
                style: Theme.of(context).textTheme.labelMedium),
          ),
        ),
        for (final color in labelColors)
          InkWell(
            customBorder: const CircleBorder(),
            onTap: () => onChanged(color),
            child: Container(
              width: 28,
              height: 28,
              decoration: BoxDecoration(
                color: labelColorValue(color),
                shape: BoxShape.circle,
                border: value == color
                    ? Border.all(
                        color: Theme.of(context).colorScheme.onSurface,
                        width: 2.5,
                      )
                    : null,
              ),
            ),
          ),
      ],
    );
  }
}
