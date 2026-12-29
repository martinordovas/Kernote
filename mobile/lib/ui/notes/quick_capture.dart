/// One-tap capture composer: body text plus expandable Reminder, Checklist,
/// and Labels panels. Save creates the note (body-only, like the web client).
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
import '../widgets/weekday_picker.dart';

class QuickCapture extends StatefulWidget {
  const QuickCapture({super.key});

  @override
  State<QuickCapture> createState() => QuickCaptureState();
}

class QuickCaptureState extends State<QuickCapture> {
  final _bodyController = TextEditingController();
  final _labelsController = TextEditingController();
  final _newChecklistController = TextEditingController();
  final _focusNode = FocusNode();

  bool _task = false;
  bool _showReminder = false;
  String _remindLocal = '';
  List<ReminderWeekday> _remindWeekdays = [];
  bool _showChecklist = false;
  List<ChecklistEntry> _checklist = [];
  bool _showLabels = false;
  final Map<String, LabelColor?> _draftLabelColors = {};
  final Set<String> _touchedLabelColors = {};
  String? _error;

  @override
  void dispose() {
    _bodyController.dispose();
    _labelsController.dispose();
    _newChecklistController.dispose();
    _focusNode.dispose();
    super.dispose();
  }

  void requestFocus() => _focusNode.requestFocus();

  bool get _canSave =>
      _bodyController.text.trim().isNotEmpty ||
      _checklist.isNotEmpty ||
      (_showChecklist && _newChecklistController.text.trim().isNotEmpty);

  LabelColor? _labelColor(String label) {
    final key = label.toLowerCase();
    if (_draftLabelColors.containsKey(key)) return _draftLabelColors[key];
    return ServicesScope.of(context).store.labelColors[key];
  }

  void _toggleReminder() {
    setState(() {
      _showReminder = !_showReminder;
      if (!_showReminder) {
        _remindLocal = '';
        _remindWeekdays = [];
      }
    });
  }

  void _onReminderValue(String value) {
    if (value.isEmpty) {
      setState(() {
        _remindLocal = '';
        _remindWeekdays = [];
      });
      return;
    }
    var next = value;
    final iso = fromLocalInput(value);
    if (iso != null && _remindWeekdays.isNotEmpty) {
      final offset = localUtcOffsetMinutes(DateTime.now());
      next = toLocalInput(alignReminderWeekday(iso, _remindWeekdays, offset));
    }
    setState(() {
      _remindLocal = next;
      _error = null;
    });
  }

  void _onReminderWeekdaysChange(List<ReminderWeekday> weekdays) {
    setState(() {
      _remindWeekdays = sortReminderWeekdays(weekdays);
      if (_remindWeekdays.isEmpty) return;
      if (_remindLocal.isEmpty) {
        _remindLocal = nextLocalReminderForWeekdays(_remindWeekdays);
        return;
      }
      final iso = fromLocalInput(_remindLocal);
      if (iso == null) return;
      final offset = localUtcOffsetMinutes(DateTime.now());
      _remindLocal =
          toLocalInput(alignReminderWeekday(iso, _remindWeekdays, offset));
    });
  }

  void _addChecklistItem() {
    final text =
        truncateChars(cleanSingleLine(_newChecklistController.text), 500);
    if (text.isEmpty) return;
    if (_checklist.length >= maxChecklistEntries) {
      setState(() => _error = AppServices.i18n
          .t('capture.errorChecklistMax', {'max': '$maxChecklistEntries'}));
      return;
    }
    setState(() {
      _checklist = [..._checklist, ChecklistEntry(id: newId(), text: text)];
      _newChecklistController.clear();
      _error = null;
    });
  }

  void _save() {
    final services = ServicesScope.of(context);
    final i18n = AppServices.i18n;
    final checklistDraft = [..._checklist];
    if (_showChecklist) {
      final pending =
          truncateChars(cleanSingleLine(_newChecklistController.text), 500);
      if (pending.isNotEmpty) {
        if (checklistDraft.length >= maxChecklistEntries) {
          setState(() => _error = i18n
              .t('capture.errorChecklistMax', {'max': '$maxChecklistEntries'}));
          return;
        }
        checklistDraft.add(ChecklistEntry(id: newId(), text: pending));
      }
    }

    final labels = parseLabels(_showLabels ? _labelsController.text : '');
    if (labels.length > maxLabels) {
      setState(() =>
          _error = i18n.t('capture.errorLabelsMax', {'max': '$maxLabels'}));
      return;
    }
    final labelColors = <String, LabelColor>{};
    for (final label in labels) {
      final color = _labelColor(label);
      if (color != null) labelColors[label.toLowerCase()] = color;
    }
    final remindLocal = _showReminder ? _remindLocal : '';
    final remindAt = fromLocalInput(remindLocal);
    final weekdays = remindAt != null ? _remindWeekdays : <ReminderWeekday>[];
    final remindOffset =
        remindAt != null && weekdays.isNotEmpty && remindLocal.isNotEmpty
            ? localUtcOffsetMinutes(DateTime.now())
            : null;

    final write = ItemWrite(
      title: null,
      body: _bodyController.text.trim().isEmpty
          ? null
          : _bodyController.text.trim(),
      status: _task ? ItemStatus.todo : ItemStatus.note,
      labels: labels,
      labelColors: labelColors,
      checklist: checklistDraft,
      remindAt: remindAt,
      remindWeekdays: weekdays,
      remindUtcOffsetMinutes: remindOffset,
    );

    final normalized = normalizeItemWrite(write);
    if (!itemWriteHasContent(normalized)) {
      setState(() => _error = i18n.t('capture.errorContent'));
      return;
    }
    final id = services.store.createItem(write);
    if (id == null) {
      setState(() => _error = i18n.t('capture.errorSave'));
      return;
    }
    for (final key in _touchedLabelColors) {
      final label =
          labels.where((entry) => entry.toLowerCase() == key).firstOrNull;
      if (label != null) {
        final draft = _draftLabelColors[key] ?? services.store.labelColors[key];
        services.store.applyLabelColor(label, draft);
      }
    }
    _reset();
  }

  void _reset() {
    setState(() {
      _bodyController.clear();
      _task = false;
      _showReminder = false;
      _remindLocal = '';
      _remindWeekdays = [];
      _showChecklist = false;
      _checklist = [];
      _newChecklistController.clear();
      _showLabels = false;
      _labelsController.clear();
      _draftLabelColors.clear();
      _touchedLabelColors.clear();
      _error = null;
    });
    _focusNode.requestFocus();
  }

  @override
  Widget build(BuildContext context) {
    final i18n = AppServices.i18n;
    final theme = Theme.of(context);
    final previewLabels = parseLabels(_labelsController.text);
    return Card(
      child: Padding(
        padding: const EdgeInsets.fromLTRB(12, 8, 12, 12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            TextField(
              controller: _bodyController,
              focusNode: _focusNode,
              maxLines: 3,
              minLines: 1,
              decoration: InputDecoration(
                hintText: i18n.t('capture.placeholder'),
                filled: false,
              ),
              onChanged: (_) {
                if (_error != null) setState(() => _error = null);
              },
              textInputAction: TextInputAction.newline,
            ),
            if (_showReminder) ...[
              const SizedBox(height: 8),
              DateTimeField(
                label: i18n.t('capture.reminderLabel'),
                value: _remindLocal,
                onChanged: _onReminderValue,
                clearLabel: i18n.t('capture.reminderClear'),
              ),
              const SizedBox(height: 4),
              WeekdayPicker(
                  selected: _remindWeekdays,
                  onChanged: _onReminderWeekdaysChange),
            ],
            if (_showChecklist) ...[
              const SizedBox(height: 8),
              for (final entry in _checklist)
                Row(
                  children: [
                    Icon(Icons.check_box_outline_blank,
                        size: 18, color: theme.colorScheme.primary),
                    const SizedBox(width: 6),
                    Expanded(child: Text(entry.text)),
                    IconButton(
                      visualDensity: VisualDensity.compact,
                      icon: const Icon(Icons.close, size: 16),
                      onPressed: () => setState(() {
                        _checklist = [
                          for (final item in _checklist)
                            if (item.id != entry.id) item
                        ];
                      }),
                    ),
                  ],
                ),
              TextField(
                controller: _newChecklistController,
                decoration: InputDecoration(
                  hintText: i18n.t('capture.checklistPlaceholder'),
                  filled: false,
                ),
                onSubmitted: (_) => _addChecklistItem(),
              ),
            ],
            if (_showLabels) ...[
              const SizedBox(height: 8),
              TextField(
                controller: _labelsController,
                decoration: InputDecoration(
                  hintText: i18n.t('capture.labelsPlaceholder'),
                  filled: false,
                ),
              ),
              if (previewLabels.isNotEmpty) ...[
                const SizedBox(height: 4),
                Wrap(
                  spacing: 6,
                  runSpacing: 4,
                  children: [
                    for (final label in previewLabels)
                      LabelChip(
                        label: label,
                        color: _labelColor(label),
                        onTap: () {},
                        onDeleted: () => setState(() {
                          final remaining = parseLabels('', previewLabels)
                              .where((entry) => entry != label)
                              .toList();
                          _labelsController.text = remaining.join(', ');
                        }),
                      ),
                  ],
                ),
                const SizedBox(height: 4),
                for (final label in previewLabels)
                  LabelColorPicker(
                    value: _labelColor(label),
                    onChanged: (color) => setState(() {
                      _touchedLabelColors.add(label.toLowerCase());
                      _draftLabelColors[label.toLowerCase()] = color;
                    }),
                  ),
              ],
            ],
            if (_error != null) ...[
              const SizedBox(height: 8),
              Text(_error!, style: TextStyle(color: theme.colorScheme.error)),
            ],
            const SizedBox(height: 8),
            Row(
              children: [
                Expanded(
                  child: Wrap(
                    spacing: 8,
                    runSpacing: 4,
                    children: [
                      FilterChip(
                        label: Text(i18n.t('capture.task')),
                        selected: _task,
                        onSelected: (value) => setState(() => _task = value),
                      ),
                      FilterChip(
                        label: Text(i18n.t('capture.reminder')),
                        selected: _showReminder,
                        onSelected: (_) => _toggleReminder(),
                      ),
                      FilterChip(
                        label: Text(i18n.t('capture.checklist')),
                        selected: _showChecklist,
                        onSelected: (value) => setState(() {
                          _showChecklist = value;
                          if (!value) {
                            _checklist = [];
                            _newChecklistController.clear();
                          }
                        }),
                      ),
                      FilterChip(
                        label: Text(i18n.t('capture.labels')),
                        selected: _showLabels,
                        onSelected: (value) => setState(() {
                          _showLabels = value;
                          if (!value) _labelsController.clear();
                        }),
                      ),
                    ],
                  ),
                ),
                FilledButton(
                  onPressed: _canSave ? _save : null,
                  child: Text(i18n.t('capture.save')),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
