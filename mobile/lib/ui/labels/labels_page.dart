/// Labels view: chips with counts derived from non-archived notes; tapping a
/// label opens the Notes tab filtered by it.
library;

import 'package:material_ui/material_ui.dart';

import '../../core/app_services.dart';
import '../shell.dart';
import '../widgets/label_chips.dart';

class LabelsPage extends StatelessWidget {
  const LabelsPage({super.key});

  @override
  Widget build(BuildContext context) {
    final services = ServicesScope.of(context);
    final i18n = AppServices.i18n;
    final theme = Theme.of(context);
    return Scaffold(
      appBar: AppBar(
        title: Text(i18n.t('labels.title')),
        actions: const [TopBarActions()],
      ),
      body: ListenableBuilder(
        listenable: services.store,
        builder: (context, _) {
          final counts = <String, int>{};
          final colors = services.store.labelColors;
          for (final item in services.store.items) {
            if (item.archived || item.isDeleted) continue;
            for (final label in item.labels) {
              counts[label] = (counts[label] ?? 0) + 1;
            }
          }
          final labels = counts.keys.toList()
            ..sort((a, b) => a.toLowerCase().compareTo(b.toLowerCase()));
          if (labels.isEmpty) {
            return Center(
              child: Padding(
                padding: const EdgeInsets.all(32),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Icon(Icons.label_off_outlined,
                        size: 48, color: theme.colorScheme.onSurfaceVariant),
                    const SizedBox(height: 12),
                    Text(i18n.t('labels.emptyTitle'),
                        style: theme.textTheme.titleMedium),
                    const SizedBox(height: 4),
                    Text(
                      i18n.t('labels.emptyBody'),
                      style: theme.textTheme.bodyMedium
                          ?.copyWith(color: theme.colorScheme.onSurfaceVariant),
                      textAlign: TextAlign.center,
                    ),
                  ],
                ),
              ),
            );
          }
          return Padding(
            padding: const EdgeInsets.all(16),
            child: Wrap(
              spacing: 10,
              runSpacing: 10,
              children: [
                for (final label in labels)
                  ActionChip(
                    avatar: CircleAvatar(
                      radius: 8,
                      backgroundColor: (colors[label.toLowerCase()] != null
                              ? labelColorValue(colors[label.toLowerCase()]!)
                              : theme.colorScheme.surfaceContainerHighest)
                          .withValues(alpha: 1),
                    ),
                    label: Text('$label · ${counts[label]}'),
                    onPressed: () {
                      NotesFilterRequest.of(context)
                          .onOpenNotesWithLabel(label);
                    },
                  ),
              ],
            ),
          );
        },
      ),
    );
  }
}

/// Request channel to switch the Notes tab with a label filter applied.
class NotesFilterRequest extends InheritedWidget {
  const NotesFilterRequest({
    super.key,
    required this.onOpenNotesWithLabel,
    required super.child,
  });

  final void Function(String label) onOpenNotesWithLabel;

  static NotesFilterRequest of(BuildContext context) {
    final request =
        context.dependOnInheritedWidgetOfExactType<NotesFilterRequest>();
    assert(request != null, 'NotesFilterRequest is missing above this context');
    return request!;
  }

  @override
  bool updateShouldNotify(NotesFilterRequest oldWidget) =>
      onOpenNotesWithLabel != oldWidget.onOpenNotesWithLabel;
}
