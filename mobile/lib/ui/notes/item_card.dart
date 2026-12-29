/// Keep-style note card for the Notes stream, archive, and Due view.
library;

import 'package:material_ui/material_ui.dart';

import '../../core/app_services.dart';
import '../../core/i18n/format.dart';
import '../../core/i18n/strings.dart';
import '../../core/models/enums.dart';
import '../../core/models/item.dart';
import '../../core/store/item_utils.dart';
import '../services_scope.dart';
import '../widgets/label_chips.dart';
import 'item_editor.dart';

const _checklistPreviewLimit = 4;

class ItemCard extends StatelessWidget {
  const ItemCard({super.key, required this.item, this.onEdited});

  final Item item;
  final VoidCallback? onEdited;

  @override
  Widget build(BuildContext context) {
    final services = ServicesScope.of(context);
    final i18n = AppServices.i18n;
    final theme = Theme.of(context);
    final done = isDone(item);
    final checklistPreview =
        item.checklist.take(_checklistPreviewLimit).toList();
    final hiddenChecklist = item.checklist.length - checklistPreview.length;
    final hasMeta = hasSchedule(item) ||
        item.recurrence != Recurrence.none ||
        item.labels.isNotEmpty;

    final meta = <Widget>[
      if (item.dueAt != null)
        _Badge(
          icon: Icons.event,
          text: formatDateTime(i18n, item.dueAt),
          error: !done &&
              !item.archived &&
              (tryParseDue(item.dueAt!)?.isBefore(DateTime.now().toUtc()) ??
                  false),
        ),
      if (item.remindAt != null)
        _Badge(
          icon: Icons.alarm,
          text: _reminderText(i18n, item),
          error: !done &&
              !item.archived &&
              (tryParseDue(item.remindAt!)?.isBefore(DateTime.now().toUtc()) ??
                  false),
        ),
      if (item.recurrence != Recurrence.none)
        _Badge(
            icon: Icons.repeat,
            text: i18n.t('recurrence.${item.recurrence.name}')),
      for (final label in item.labels)
        LabelChip(
          label: label,
          color: services.store.labelColors[label.toLowerCase()],
        ),
    ];

    return Card(
      child: InkWell(
        borderRadius: BorderRadius.circular(16),
        onTap: () => _openEditor(context),
        child: Padding(
          padding: const EdgeInsets.fromLTRB(12, 10, 8, 10),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              if (item.status == ItemStatus.todo ||
                  item.status == ItemStatus.done)
                Padding(
                  padding: const EdgeInsets.only(top: 2, right: 6),
                  child: Checkbox(
                    value: done,
                    onChanged: (_) {
                      services.store.toggleDone(item.id);
                      onEdited?.call();
                    },
                  ),
                ),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    if (item.title?.isNotEmpty == true)
                      Text(
                        item.title!,
                        style: theme.textTheme.titleMedium?.copyWith(
                          decoration: done ? TextDecoration.lineThrough : null,
                          color:
                              done ? theme.colorScheme.onSurfaceVariant : null,
                        ),
                        maxLines: 2,
                        overflow: TextOverflow.ellipsis,
                      ),
                    if (item.body?.isNotEmpty == true)
                      Text(
                        item.body!,
                        style: theme.textTheme.bodyMedium?.copyWith(
                          color:
                              done ? theme.colorScheme.onSurfaceVariant : null,
                        ),
                        maxLines: 4,
                        overflow: TextOverflow.ellipsis,
                      ),
                    if (checklistPreview.isNotEmpty) ...[
                      const SizedBox(height: 6),
                      for (final entry in checklistPreview)
                        Row(
                          children: [
                            Icon(
                              entry.done
                                  ? Icons.check_box
                                  : Icons.check_box_outline_blank,
                              size: 18,
                              color: theme.colorScheme.primary,
                            ),
                            const SizedBox(width: 6),
                            Expanded(
                              child: Text(
                                entry.text,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: theme.textTheme.bodyMedium?.copyWith(
                                  decoration: entry.done
                                      ? TextDecoration.lineThrough
                                      : null,
                                ),
                              ),
                            ),
                          ],
                        ),
                      if (hiddenChecklist > 0)
                        Padding(
                          padding: const EdgeInsets.only(left: 24, top: 2),
                          child: Text(
                            i18n.t('item.moreChecklist',
                                {'count': '$hiddenChecklist'}),
                            style: theme.textTheme.labelMedium?.copyWith(
                                color: theme.colorScheme.onSurfaceVariant),
                          ),
                        ),
                    ],
                    if (hasMeta) ...[
                      const SizedBox(height: 8),
                      Wrap(spacing: 6, runSpacing: 4, children: meta),
                    ],
                  ],
                ),
              ),
              Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  IconButton(
                    visualDensity: VisualDensity.compact,
                    tooltip:
                        item.pinned ? i18n.t('item.unpin') : i18n.t('item.pin'),
                    icon: Icon(
                      item.pinned ? Icons.push_pin : Icons.push_pin_outlined,
                      size: 20,
                      color: item.pinned ? theme.colorScheme.primary : null,
                    ),
                    onPressed: () {
                      services.store.togglePin(item.id);
                      onEdited?.call();
                    },
                  ),
                  PopupMenuButton<String>(
                    tooltip: i18n.t('common.edit'),
                    onSelected: (action) {
                      switch (action) {
                        case 'archive':
                          services.store.setArchived(item.id, !item.archived);
                          break;
                        case 'delete':
                          _confirmDelete(context, services);
                          break;
                        case 'edit':
                          _openEditor(context);
                          break;
                      }
                      onEdited?.call();
                    },
                    itemBuilder: (_) => [
                      PopupMenuItem(
                          value: 'edit', child: Text(i18n.t('common.edit'))),
                      PopupMenuItem(
                        value: 'archive',
                        child: Text(
                          item.archived
                              ? i18n.t('itemEditor.unarchive')
                              : i18n.t('itemEditor.archiveLabel'),
                        ),
                      ),
                      PopupMenuItem(
                          value: 'delete',
                          child: Text(i18n.t('common.delete'))),
                    ],
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }

  String _reminderText(I18n i18n, Item item) {
    final base = formatDateTime(i18n, item.remindAt);
    if (item.remindWeekdays.isEmpty) return base;
    final days = item.remindWeekdays.map((d) => _shortDay(d)).join(', ');
    return '$base · $days';
  }

  String _shortDay(ReminderWeekday day) => day.name.substring(0, 3);

  DateTime? tryParseDue(String iso) => DateTime.tryParse(iso)?.toUtc();

  void _openEditor(BuildContext context) {
    showItemEditor(context, item: item);
  }

  Future<void> _confirmDelete(
      BuildContext context, AppServices services) async {
    final i18n = AppServices.i18n;
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (dialogContext) => AlertDialog(
        title: Text(i18n.t('itemEditor.deleteConfirm')),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(dialogContext).pop(false),
            child: Text(i18n.t('itemEditor.keepItem')),
          ),
          FilledButton(
            onPressed: () => Navigator.of(dialogContext).pop(true),
            child: Text(i18n.t('itemEditor.deleteButton')),
          ),
        ],
      ),
    );
    if (confirmed == true) services.store.deleteItem(item.id);
  }
}

class _Badge extends StatelessWidget {
  const _Badge({required this.icon, required this.text, this.error = false});

  final IconData icon;
  final String text;
  final bool error;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final color = error ? scheme.error : scheme.onSurfaceVariant;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.1),
        borderRadius: BorderRadius.circular(999),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(icon, size: 14, color: color),
          const SizedBox(width: 4),
          Text(
            text,
            style: TextStyle(
                fontSize: 12, fontWeight: FontWeight.w600, color: color),
          ),
        ],
      ),
    );
  }
}
