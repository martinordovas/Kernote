/// Full item editor as a Material bottom sheet: status, title, body, schedule
/// (due/reminder/repeat/weekdays), labels with colors, checklist, pin,
/// archive, and delete.
library;

import 'package:material_ui/material_ui.dart';

import '../../core/app_services.dart';
import '../../core/models/enums.dart';
import '../../core/models/item.dart';
import '../../core/store/item_utils.dart';
import '../../core/util/text.dart';
import '../../core/util/time.dart';
import '../services_scope.dart';
import '../widgets/date_time_field.dart';
import '../widgets/label_chips.dart';
import '../widgets/select_field.dart';
import '../widgets/weekday_picker.dart';

Future<void> showItemEditor(BuildContext context, {Item? item}) {
  return showModalBottomSheet<void>(
    context: context,
    isScrollControlled: true,
    useSafeArea: true,
    showDragHandle: true,
    builder: (_) => ItemEditorSheet(item: item),
  );
}

class ItemEditorSheet extends StatefulWidget {
  const ItemEditorSheet({super.key, this.item});

  final Item? item;

  @override
  State<ItemEditorSheet> createState() => _ItemEditorSheetState();
}

class _ItemEditorSheetState extends State<ItemEditorSheet> {
  late final TextEditingController _title;
  late final TextEditingController _body;
  late final TextEditingController _labels;
  late final TextEditingController _newChecklist;

  late ItemStatus _status;
  late bool _pinned;
  late bool _archived;
  late String _dueLocal;
  late String _remindLocal;
  late List<ReminderWeekday> _weekdays;
  late Recurrence _recurrence;
  late List<ChecklistEntry> _checklist;
  late Map<String, LabelColor?> _draftColors;
  final Set<String> _touchedColors = {};
  String? _error;

  bool get _isNew => widget.item == null;
  bool get _hasDates => _dueLocal.isNotEmpty || _remindLocal.isNotEmpty;

  @override
  void initState() {
    super.initState();
    final item = widget.item;
    _title = TextEditingController(text: item?.title ?? '');
    _body = TextEditingController(text: item?.body ?? '');
    _labels =
        TextEditingController(text: (item?.labels ?? const []).join(', '));
    _newChecklist = TextEditingController();
    _status = item?.status ?? ItemStatus.note;
    _pinned = item?.pinned ?? false;
    _archived = item?.archived ?? false;
    _dueLocal = toLocalInput(item?.dueAt);
    _remindLocal = toLocalInput(item?.remindAt);
    _weekdays = [...?item?.remindWeekdays];
    _recurrence = item?.recurrence ?? Recurrence.none;
    _checklist = [
      for (final entry in item?.checklist ?? const <ChecklistEntry>[])
        ChecklistEntry(id: entry.id, text: entry.text, done: entry.done)
    ];
    _draftColors = {...?item?.labelColors};
  }

  @override
  void dispose() {
    _title.dispose();
    _body.dispose();
    _labels.dispose();
    _newChecklist.dispose();
    super.dispose();
  }

  List<String> get _previewLabels => parseLabels(_labels.text);

  LabelColor? _colorFor(String label) {
    final key = label.toLowerCase();
    if (_draftColors.containsKey(key)) return _draftColors[key];
    return ServicesScope.of(context).store.labelColors[key];
  }

  void _save() {
    final services = ServicesScope.of(context);
    final i18n = AppServices.i18n;
    final labels = parseLabels(_labels.text);
    if (labels.length > maxLabels) {
      setState(() =>
          _error = i18n.t('itemEditor.errorLabelsMax', {'max': '$maxLabels'}));
      return;
    }
    final labelColors = <String, LabelColor>{};
    for (final label in labels) {
      final color = _colorFor(label);
      if (color != null) labelColors[label.toLowerCase()] = color;
    }
    final dueAt = fromLocalInput(_dueLocal);
    final remindAt = fromLocalInput(_remindLocal);
    final write = ItemWrite(
      title: _title.text.trim().isEmpty ? null : _title.text.trim(),
      body: _body.text.trim().isEmpty ? null : _body.text.trim(),
      status: _status,
      pinned: _pinned,
      archived: _archived,
      labels: labels,
      labelColors: labelColors,
      checklist: _checklist,
      dueAt: dueAt,
      remindAt: remindAt,
      remindWeekdays: remindAt != null ? _weekdays : const [],
      remindUtcOffsetMinutes: remindAt != null && _weekdays.isNotEmpty
          ? localUtcOffsetMinutes(DateTime.now())
          : null,
      recurrence:
          dueAt != null || remindAt != null ? _recurrence : Recurrence.none,
    );
    final normalized = normalizeItemWrite(write);
    if (!itemWriteHasContent(normalized)) {
      setState(() => _error = i18n.t('itemEditor.errorContent'));
      return;
    }
    final existing = widget.item;
    final id = existing == null
        ? services.store.createItem(write)
        : (services.store.replaceItem(existing.id, write) != null
            ? existing.id
            : null);
    if (id == null) {
      setState(() => _error = i18n.t('capture.errorSave'));
      return;
    }
    for (final key in _touchedColors) {
      final label =
          labels.where((entry) => entry.toLowerCase() == key).firstOrNull;
      if (label != null) {
        final color = _draftColors.containsKey(key)
            ? _draftColors[key]
            : services.store.labelColors[key];
        services.store.applyLabelColor(label, color);
      }
    }
    Navigator.of(context).pop();
  }

  Future<void> _confirmDelete() async {
    final services = ServicesScope.of(context);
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
    if (confirmed != true) return;
    services.store.deleteItem(widget.item!.id);
    if (mounted) Navigator.of(context).pop();
  }

  void _onReminderValue(String value) {
    if (value.isEmpty) {
      setState(() => _weekdays = []);
      return;
    }
    var next = value;
    final iso = fromLocalInput(value);
    if (iso != null && _weekdays.isNotEmpty) {
      final offset = localUtcOffsetMinutes(DateTime.now());
      next = toLocalInput(alignReminderWeekday(iso, _weekdays, offset));
    }
    setState(() => _remindLocal = next);
  }

  void _onWeekdaysChange(List<ReminderWeekday> weekdays) {
    setState(() {
      _weekdays = sortReminderWeekdays(weekdays);
      if (_weekdays.isEmpty) return;
      if (_remindLocal.isEmpty) {
        _remindLocal = nextLocalReminderForWeekdays(_weekdays);
        return;
      }
      final iso = fromLocalInput(_remindLocal);
      if (iso == null) return;
      final offset = localUtcOffsetMinutes(DateTime.now());
      _remindLocal = toLocalInput(alignReminderWeekday(iso, _weekdays, offset));
    });
  }

  @override
  Widget build(BuildContext context) {
    final i18n = AppServices.i18n;
    final theme = Theme.of(context);
    final bottomInset = MediaQuery.of(context).viewInsets.bottom;
    return Padding(
      padding: EdgeInsets.only(bottom: bottomInset),
      child: DraggableScrollableSheet(
        expand: false,
        initialChildSize: 0.85,
        minChildSize: 0.5,
        maxChildSize: 0.95,
        builder: (context, scrollController) => ListView(
          controller: scrollController,
          padding: const EdgeInsets.fromLTRB(16, 0, 16, 24),
          children: [
            Text(
              _isNew
                  ? i18n.t('itemEditor.titleNew')
                  : i18n.t('itemEditor.titleEdit'),
              style: theme.textTheme.titleLarge,
            ),
            const SizedBox(height: 16),
            SegmentedButton<ItemStatus>(
              segments: [
                ButtonSegment(
                    value: ItemStatus.note, label: Text(i18n.t('status.note'))),
                ButtonSegment(
                    value: ItemStatus.todo, label: Text(i18n.t('status.todo'))),
                ButtonSegment(
                    value: ItemStatus.done, label: Text(i18n.t('status.done'))),
              ],
              selected: {_status},
              onSelectionChanged: (selection) {
                setState(() => _status = selection.first);
              },
            ),
            const SizedBox(height: 12),
            TextField(
              controller: _title,
              decoration: InputDecoration(
                labelText: i18n.t('itemEditor.titleLabel'),
                hintText: i18n.t('itemEditor.titlePlaceholder'),
              ),
            ),
            const SizedBox(height: 12),
            TextField(
              controller: _body,
              maxLines: 6,
              minLines: 2,
              decoration: InputDecoration(
                labelText: i18n.t('itemEditor.noteLabel'),
                hintText: i18n.t('itemEditor.notePlaceholder'),
              ),
            ),
            const SizedBox(height: 20),
            Text(i18n.t('itemEditor.scheduleLegend'),
                style: theme.textTheme.titleSmall),
            const SizedBox(height: 8),
            DateTimeField(
              label: i18n.t('itemEditor.dueLabel'),
              value: _dueLocal,
              onChanged: (value) => setState(() => _dueLocal = value),
              clearLabel: i18n.t('itemEditor.clearDue'),
            ),
            const SizedBox(height: 8),
            DateTimeField(
              label: i18n.t('itemEditor.reminderLabel'),
              value: _remindLocal,
              onChanged: _onReminderValue,
              clearLabel: i18n.t('itemEditor.clearReminder'),
            ),
            const SizedBox(height: 4),
            WeekdayPicker(selected: _weekdays, onChanged: _onWeekdaysChange),
            const SizedBox(height: 12),
            SelectField<Recurrence>(
              label: i18n.t('itemEditor.repeatLabel'),
              value: _hasDates ? _recurrence : Recurrence.none,
              options: [
                SelectOption(Recurrence.none, i18n.t('recurrence.none')),
                SelectOption(Recurrence.daily, i18n.t('recurrence.daily')),
                SelectOption(Recurrence.weekly, i18n.t('recurrence.weekly')),
                SelectOption(Recurrence.monthly, i18n.t('recurrence.monthly')),
              ],
              onChanged: _hasDates
                  ? (value) => setState(() => _recurrence = value)
                  : (_) {},
            ),
            const SizedBox(height: 20),
            Text(i18n.t('itemEditor.labelsLegend'),
                style: theme.textTheme.titleSmall),
            const SizedBox(height: 8),
            TextField(
              controller: _labels,
              decoration: InputDecoration(
                hintText: i18n.t('itemEditor.labelsPlaceholder'),
                helperText:
                    i18n.t('itemEditor.labelsHint', {'max': '$maxLabels'}),
              ),
            ),
            if (_previewLabels.isNotEmpty) ...[
              const SizedBox(height: 4),
              Wrap(
                spacing: 6,
                runSpacing: 4,
                children: [
                  for (final label in _previewLabels)
                    LabelChip(
                      label: label,
                      color: _colorFor(label),
                      onDeleted: () => setState(() {
                        final remaining = _previewLabels
                            .where((entry) => entry != label)
                            .toList();
                        _labels.text = remaining.join(', ');
                      }),
                    ),
                ],
              ),
              const SizedBox(height: 4),
              for (final label in _previewLabels)
                LabelColorPicker(
                  value: _colorFor(label),
                  onChanged: (color) => setState(() {
                    _touchedColors.add(label.toLowerCase());
                    _draftColors[label.toLowerCase()] = color;
                  }),
                ),
            ],
            const SizedBox(height: 20),
            Text(i18n.t('itemEditor.checklistLegend'),
                style: theme.textTheme.titleSmall),
            const SizedBox(height: 8),
            for (final entry in _checklist)
              Row(
                children: [
                  Checkbox(
                    value: entry.done,
                    onChanged: (value) => setState(() {
                      _checklist = [
                        for (final item in _checklist)
                          if (item.id == entry.id)
                            item.copyWith(done: value ?? false)
                          else
                            item
                      ];
                    }),
                  ),
                  Expanded(child: Text(entry.text)),
                  IconButton(
                    visualDensity: VisualDensity.compact,
                    icon: const Icon(Icons.close, size: 18),
                    onPressed: () => setState(() {
                      _checklist = [
                        for (final item in _checklist)
                          if (item.id != entry.id) item
                      ];
                    }),
                  ),
                ],
              ),
            Row(
              children: [
                Expanded(
                  child: TextField(
                    controller: _newChecklist,
                    decoration: InputDecoration(
                      hintText: i18n.t('itemEditor.newChecklistPlaceholder'),
                    ),
                    onSubmitted: (_) => _addChecklistEntry(),
                  ),
                ),
                IconButton(
                  tooltip: i18n.t('common.add'),
                  icon: const Icon(Icons.add),
                  onPressed: _addChecklistEntry,
                ),
              ],
            ),
            const SizedBox(height: 20),
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              title: Text(i18n.t('itemEditor.pinLabel')),
              value: _pinned,
              onChanged: (value) => setState(() => _pinned = value),
            ),
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              title: Text(i18n.t('itemEditor.archiveLabel')),
              value: _archived,
              onChanged: (value) => setState(() => _archived = value),
            ),
            if (_error != null) ...[
              const SizedBox(height: 8),
              Text(_error!, style: TextStyle(color: theme.colorScheme.error)),
            ],
            const SizedBox(height: 16),
            Row(
              children: [
                if (!_isNew)
                  IconButton.filledTonal(
                    tooltip: i18n.t('itemEditor.deleteButton'),
                    icon: const Icon(Icons.delete_outline),
                    onPressed: _confirmDelete,
                  ),
                const Spacer(),
                TextButton(
                  onPressed: () => Navigator.of(context).pop(),
                  child: Text(i18n.t('common.cancel')),
                ),
                const SizedBox(width: 8),
                FilledButton(
                  onPressed: _save,
                  child: Text(_isNew
                      ? i18n.t('itemEditor.submitNew')
                      : i18n.t('itemEditor.submitEdit')),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }

  void _addChecklistEntry() {
    final text = truncateChars(cleanSingleLine(_newChecklist.text), 500);
    if (text.isEmpty) return;
    if (_checklist.length >= maxChecklistEntries) {
      setState(() => _error = AppServices.i18n
          .t('itemEditor.errorChecklistMax', {'max': '$maxChecklistEntries'}));
      return;
    }
    setState(() {
      _checklist = [..._checklist, ChecklistEntry(id: newId(), text: text)];
      _newChecklist.clear();
    });
  }
}
