/// Rule editor bottom sheet covering every trigger, condition, and action in
/// the automation DSL, with the same validation as the web editor.
library;

import 'package:material_ui/material_ui.dart';

import '../../core/app_services.dart';
import '../../core/models/enums.dart';
import '../../core/models/rule.dart';
import '../../core/util/text.dart';
import '../services_scope.dart';
import '../widgets/select_field.dart';

Future<void> showRuleEditor(BuildContext context, {Rule? rule}) {
  return showModalBottomSheet<void>(
    context: context,
    isScrollControlled: true,
    useSafeArea: true,
    showDragHandle: true,
    builder: (_) => RuleEditorSheet(rule: rule),
  );
}

enum _TriggerChoice { itemCompleted, itemDue, labelAdded, schedule }

enum _ActionChoice {
  reschedule,
  clone,
  create,
  addLabel,
  removeLabel,
  pin,
  notify,
}

enum _TriState { any, yes, no }

class RuleEditorSheet extends StatefulWidget {
  const RuleEditorSheet({super.key, this.rule});

  final Rule? rule;

  @override
  State<RuleEditorSheet> createState() => _RuleEditorSheetState();
}

class _RuleEditorSheetState extends State<RuleEditorSheet> {
  late final TextEditingController _name;
  late final TextEditingController _triggerLabel;
  late final TextEditingController _everyMinutes;
  late final TextEditingController _condLabel;
  late final TextEditingController _condText;
  late final TextEditingController _dueDelay;
  late final TextEditingController _remindDelay;
  late final TextEditingController _cloneTitle;
  late final TextEditingController _createTitle;
  late final TextEditingController _createBody;
  late final TextEditingController _createLabels;
  late final TextEditingController _actionLabel;
  late final TextEditingController _notifyMessage;

  late bool _enabled;
  late _TriggerChoice _trigger;
  late _ActionChoice _action;
  late ItemStatus? _condStatus;
  late _TriState _condDue;
  late _TriState _condReminder;
  late _TriState _condPinned;
  late ItemStatus? _createStatus;
  late bool _createPinned;
  String? _error;

  bool get _isNew => widget.rule == null;

  @override
  void initState() {
    super.initState();
    final rule = widget.rule;
    final config = rule?.config;
    _name = TextEditingController(text: rule?.name ?? '');
    _enabled = rule?.enabled ?? true;

    final trigger = config?.trigger;
    switch (trigger) {
      case LabelAddedTrigger():
        _trigger = _TriggerChoice.labelAdded;
        break;
      case ScheduleTrigger():
        _trigger = _TriggerChoice.schedule;
        break;
      case ItemDueTrigger():
        _trigger = _TriggerChoice.itemDue;
        break;
      default:
        _trigger = _TriggerChoice.itemCompleted;
        break;
    }
    _triggerLabel = TextEditingController(
        text: trigger is LabelAddedTrigger ? trigger.label : '');
    _everyMinutes = TextEditingController(
        text: trigger is ScheduleTrigger ? '${trigger.everyMinutes}' : '60');

    final condition = config?.condition ?? const RuleCondition();
    _condStatus = condition.status;
    _condDue = _triFromBool(condition.hasDue);
    _condReminder = _triFromBool(condition.hasReminder);
    _condPinned = _triFromBool(condition.pinned);
    _condLabel = TextEditingController(text: condition.label ?? '');
    _condText = TextEditingController(text: condition.titleContains ?? '');

    final action = config?.action;
    switch (action) {
      case RescheduleAction():
        _action = _ActionChoice.reschedule;
        break;
      case CloneItemAction():
        _action = _ActionChoice.clone;
        break;
      case CreateItemAction():
        _action = _ActionChoice.create;
        break;
      case AddLabelAction():
        _action = _ActionChoice.addLabel;
        break;
      case RemoveLabelAction():
        _action = _ActionChoice.removeLabel;
        break;
      case PinAction():
        _action = _ActionChoice.pin;
        break;
      case NotifyAction():
        _action = _ActionChoice.notify;
        break;
      default:
        _action = _ActionChoice.pin;
        break;
    }
    _dueDelay = TextEditingController(
      text: _delayText(action is RescheduleAction
          ? action.dueInMinutes
          : action is CloneItemAction
              ? action.dueInMinutes
              : action is CreateItemAction
                  ? action.dueInMinutes
                  : null),
    );
    _remindDelay = TextEditingController(
      text: _delayText(action is RescheduleAction
          ? action.remindInMinutes
          : action is CloneItemAction
              ? action.remindInMinutes
              : action is CreateItemAction
                  ? action.remindInMinutes
                  : null),
    );
    _cloneTitle = TextEditingController(
        text: action is CloneItemAction ? (action.title ?? '') : '');
    final create = action is CreateItemAction ? action : null;
    _createTitle = TextEditingController(text: create?.title ?? '');
    _createBody = TextEditingController(text: create?.body ?? '');
    _createLabels =
        TextEditingController(text: (create?.labels ?? const []).join(', '));
    _createStatus = create?.status;
    _createPinned = create?.pinned ?? false;
    _actionLabel = TextEditingController(
      text: action is AddLabelAction
          ? action.label
          : action is RemoveLabelAction
              ? action.label
              : '',
    );
    _notifyMessage = TextEditingController(
        text: action is NotifyAction ? (action.message ?? '') : '');
  }

  String _delayText(int? minutes) => minutes == null ? '' : '$minutes';

  @override
  void dispose() {
    _name.dispose();
    _triggerLabel.dispose();
    _everyMinutes.dispose();
    _condLabel.dispose();
    _condText.dispose();
    _dueDelay.dispose();
    _remindDelay.dispose();
    _cloneTitle.dispose();
    _createTitle.dispose();
    _createBody.dispose();
    _createLabels.dispose();
    _actionLabel.dispose();
    _notifyMessage.dispose();
    super.dispose();
  }

  bool get _isSchedule => _trigger == _TriggerChoice.schedule;

  /// Parsed whole-minutes delay, or null when invalid/empty.
  int? _delayValue(TextEditingController controller) {
    final text = controller.text.trim();
    if (text.isEmpty) return null;
    return int.tryParse(text);
  }

  String? _validate() {
    final i18n = AppServices.i18n;
    final name = _name.text.trim();
    if (name.isEmpty) return i18n.t('ruleEditor.errorNameRequired');
    if (name.runes.length > 120) return i18n.t('ruleEditor.errorNameMax');
    if (_trigger == _TriggerChoice.labelAdded &&
        _triggerLabel.text.trim().isEmpty) {
      return i18n.t('ruleEditor.errorTriggerLabel');
    }
    if (_trigger == _TriggerChoice.schedule) {
      final every = _delayValue(_everyMinutes);
      if (every == null || every < 1 || every > 43200) {
        return i18n.t('ruleEditor.errorScheduleRange', {'max': '43200'});
      }
      if (_action != _ActionChoice.create && _action != _ActionChoice.notify) {
        return i18n.t('ruleEditor.errorScheduleAction');
      }
    }
    if (_action == _ActionChoice.reschedule) {
      final due = _delayValue(_dueDelay);
      final remind = _delayValue(_remindDelay);
      if (due == null && remind == null) {
        return i18n.t('ruleEditor.errorRescheduleDelay');
      }
      final delayError =
          _delayRangeError(_dueDelay, i18n.t('ruleEditor.fieldDueDelay')) ??
              _delayRangeError(
                  _remindDelay, i18n.t('ruleEditor.fieldReminderDelay'));
      if (delayError != null) return delayError;
    }
    if (_action == _ActionChoice.clone) {
      final delayError =
          _delayRangeError(_dueDelay, i18n.t('ruleEditor.fieldDueDelay')) ??
              _delayRangeError(
                  _remindDelay, i18n.t('ruleEditor.fieldReminderDelay'));
      if (delayError != null) return delayError;
      if (_cloneTitle.text.trim().runes.length > 200) {
        return i18n.t('ruleEditor.errorCloneTitleMax');
      }
    }
    if (_action == _ActionChoice.create) {
      final title = _createTitle.text.trim();
      if (title.isEmpty) return i18n.t('ruleEditor.errorCreateTitle');
      if (title.runes.length > 200) {
        return i18n.t('ruleEditor.errorCreateTitleMax');
      }
      if (_createBody.text.trim().runes.length > 20000) {
        return i18n.t('ruleEditor.errorCreateBodyMax');
      }
      if (parseLabels(_createLabels.text).length > maxLabels) {
        return i18n.t('ruleEditor.errorCreateLabelsMax', {'max': '$maxLabels'});
      }
      final delayError =
          _delayRangeError(_dueDelay, i18n.t('ruleEditor.fieldDueDelay')) ??
              _delayRangeError(
                  _remindDelay, i18n.t('ruleEditor.fieldReminderDelay'));
      if (delayError != null) return delayError;
    }
    if ((_action == _ActionChoice.addLabel ||
            _action == _ActionChoice.removeLabel) &&
        _actionLabel.text.trim().isEmpty) {
      return i18n.t('ruleEditor.errorActionLabel');
    }
    if (_action == _ActionChoice.notify &&
        _notifyMessage.text.trim().runes.length > 500) {
      return i18n.t('ruleEditor.errorNotifyMax');
    }
    return null;
  }

  String? _delayRangeError(TextEditingController controller, String field) {
    final i18n = AppServices.i18n;
    final text = controller.text.trim();
    if (text.isEmpty) return null;
    if (!RegExp(r'^\d+$').hasMatch(text)) {
      return i18n.t('ruleEditor.errorWholeNumber', {'field': field});
    }
    final value = int.tryParse(text);
    if (value == null || value < 1 || value > 2628000) {
      return i18n
          .t('ruleEditor.errorDelayRange', {'field': field, 'max': '2628000'});
    }
    return null;
  }

  void _save() {
    final services = ServicesScope.of(context);
    final i18n = AppServices.i18n;
    final error = _validate();
    if (error != null) {
      setState(() => _error = error);
      return;
    }

    final RuleTrigger trigger;
    switch (_trigger) {
      case _TriggerChoice.itemCompleted:
        trigger = const ItemCompletedTrigger();
        break;
      case _TriggerChoice.itemDue:
        trigger = const ItemDueTrigger();
        break;
      case _TriggerChoice.labelAdded:
        trigger = LabelAddedTrigger(label: cleanLabel(_triggerLabel.text));
        break;
      case _TriggerChoice.schedule:
        trigger =
            ScheduleTrigger(everyMinutes: _delayValue(_everyMinutes) ?? 60);
        break;
    }

    final condition = _isSchedule
        ? const RuleCondition()
        : RuleCondition(
            status: _condStatus,
            hasDue: _boolFromTri(_condDue),
            hasReminder: _boolFromTri(_condReminder),
            label: _condLabel.text.trim().isEmpty
                ? null
                : cleanLabel(_condLabel.text),
            titleContains: _condText.text.trim().isEmpty
                ? null
                : truncateChars(cleanSingleLine(_condText.text), 100),
            pinned: _boolFromTri(_condPinned),
          );

    final RuleAction action;
    switch (_action) {
      case _ActionChoice.reschedule:
        action = RescheduleAction(
          dueInMinutes: _delayValue(_dueDelay),
          remindInMinutes: _delayValue(_remindDelay),
        );
        break;
      case _ActionChoice.clone:
        action = CloneItemAction(
          title: _cloneTitle.text.trim().isEmpty
              ? null
              : truncateChars(_cloneTitle.text.trim(), 200),
          dueInMinutes: _delayValue(_dueDelay),
          remindInMinutes: _delayValue(_remindDelay),
        );
        break;
      case _ActionChoice.create:
        action = CreateItemAction(
          title: truncateChars(_createTitle.text.trim(), 200),
          body:
              _createBody.text.trim().isEmpty ? null : _createBody.text.trim(),
          labels: parseLabels(_createLabels.text),
          pinned: _createPinned ? true : null,
          status: _createStatus,
          dueInMinutes: _delayValue(_dueDelay),
          remindInMinutes: _delayValue(_remindDelay),
        );
        break;
      case _ActionChoice.addLabel:
        action = AddLabelAction(label: cleanLabel(_actionLabel.text));
        break;
      case _ActionChoice.removeLabel:
        action = RemoveLabelAction(label: cleanLabel(_actionLabel.text));
        break;
      case _ActionChoice.pin:
        action = const PinAction();
        break;
      case _ActionChoice.notify:
        action = NotifyAction(
          message: _notifyMessage.text.trim().isEmpty
              ? null
              : _notifyMessage.text.trim(),
        );
        break;
    }

    final write = RuleWrite(
      name: _name.text.trim(),
      enabled: _enabled,
      config:
          RuleConfig(trigger: trigger, condition: condition, action: action),
    );
    final existing = widget.rule;
    final ok = existing == null
        ? services.store.createRule(write) != null
        : services.store.updateRule(existing.id, write) != null;
    if (!ok) {
      setState(() => _error = i18n.t('ruleEditor.errorSave'));
      return;
    }
    Navigator.of(context).pop();
  }

  _TriState _triFromBool(bool? value) =>
      value == null ? _TriState.any : (value ? _TriState.yes : _TriState.no);

  bool? _boolFromTri(_TriState value) {
    if (value == _TriState.any) return null;
    return value == _TriState.yes;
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
        initialChildSize: 0.9,
        minChildSize: 0.5,
        maxChildSize: 0.95,
        builder: (context, scrollController) => ListView(
          controller: scrollController,
          padding: const EdgeInsets.fromLTRB(16, 0, 16, 24),
          children: [
            Text(
              _isNew
                  ? i18n.t('ruleEditor.titleNew')
                  : i18n.t('ruleEditor.titleEdit'),
              style: theme.textTheme.titleLarge,
            ),
            const SizedBox(height: 12),
            TextField(
              controller: _name,
              decoration: InputDecoration(
                labelText: i18n.t('ruleEditor.nameLabel'),
                hintText: i18n.t('ruleEditor.namePlaceholder'),
              ),
            ),
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              title: Text(i18n.t('ruleEditor.enabledLabel')),
              value: _enabled,
              onChanged: (value) => setState(() => _enabled = value),
            ),
            const SizedBox(height: 8),
            Text(i18n.t('ruleEditor.triggerLegend'),
                style: theme.textTheme.titleSmall),
            const SizedBox(height: 8),
            SelectField<_TriggerChoice>(
              label: i18n.t('ruleEditor.triggerLabel'),
              value: _trigger,
              options: [
                SelectOption(_TriggerChoice.itemCompleted,
                    i18n.t('ruleEditor.trigger.completed')),
                SelectOption(
                    _TriggerChoice.itemDue, i18n.t('ruleEditor.trigger.due')),
                SelectOption(_TriggerChoice.labelAdded,
                    i18n.t('ruleEditor.trigger.labelAdded')),
                SelectOption(_TriggerChoice.schedule,
                    i18n.t('ruleEditor.trigger.schedule')),
              ],
              onChanged: (value) => setState(() {
                _trigger = value;
                // Schedule triggers only support create/notify actions; keep
                // the action dropdown on a valid option to avoid the
                // DropdownButton value-not-in-items assertion.
                if (value == _TriggerChoice.schedule &&
                    _action != _ActionChoice.create &&
                    _action != _ActionChoice.notify) {
                  _action = _ActionChoice.create;
                }
              }),
            ),
            if (_trigger == _TriggerChoice.labelAdded) ...[
              const SizedBox(height: 8),
              TextField(
                controller: _triggerLabel,
                decoration: InputDecoration(
                  labelText: i18n.t('ruleEditor.triggerLabelLabel'),
                  hintText: i18n.t('ruleEditor.triggerLabelPlaceholder'),
                ),
              ),
            ],
            if (_trigger == _TriggerChoice.schedule) ...[
              const SizedBox(height: 8),
              TextField(
                controller: _everyMinutes,
                keyboardType: TextInputType.number,
                decoration: InputDecoration(
                  labelText: i18n.t('ruleEditor.everyLabel'),
                  helperText: i18n.t('ruleEditor.everyHint'),
                ),
              ),
            ],
            const SizedBox(height: 16),
            Text(i18n.t('ruleEditor.conditionLegend'),
                style: theme.textTheme.titleSmall),
            if (!_isSchedule) ...[
              const SizedBox(height: 4),
              Text(
                i18n.t('ruleEditor.conditionIntro'),
                style: theme.textTheme.bodySmall
                    ?.copyWith(color: theme.colorScheme.onSurfaceVariant),
              ),
              const SizedBox(height: 8),
              _TriSelect<ItemStatus?>(
                label: i18n.t('ruleEditor.condStatusLabel'),
                value: _condStatus,
                anyLabel: i18n.t('ruleEditor.any'),
                options: [
                  SelectOption(ItemStatus.note, i18n.t('status.note')),
                  SelectOption(ItemStatus.todo, i18n.t('status.todo')),
                  SelectOption(ItemStatus.done, i18n.t('status.done')),
                ],
                onChanged: (value) => setState(() => _condStatus = value),
              ),
              _TriStateField(
                label: i18n.t('ruleEditor.condDueLabel'),
                value: _condDue,
                onChanged: (value) => setState(() => _condDue = value),
              ),
              _TriStateField(
                label: i18n.t('ruleEditor.condReminderLabel'),
                value: _condReminder,
                onChanged: (value) => setState(() => _condReminder = value),
              ),
              _TriStateField(
                label: i18n.t('ruleEditor.condPinnedLabel'),
                value: _condPinned,
                onChanged: (value) => setState(() => _condPinned = value),
              ),
              const SizedBox(height: 8),
              TextField(
                controller: _condLabel,
                decoration: InputDecoration(
                  labelText: i18n.t('ruleEditor.condLabelLabel'),
                  hintText: i18n.t('ruleEditor.condLabelPlaceholder'),
                ),
              ),
              const SizedBox(height: 8),
              TextField(
                controller: _condText,
                decoration: InputDecoration(
                  labelText: i18n.t('ruleEditor.condTitleLabel'),
                  hintText: i18n.t('ruleEditor.condTitlePlaceholder'),
                ),
              ),
            ] else
              Padding(
                padding: const EdgeInsets.only(top: 4),
                child: Text(
                  i18n.t('ruleEditor.scheduleConditionHint'),
                  style: theme.textTheme.bodySmall
                      ?.copyWith(color: theme.colorScheme.onSurfaceVariant),
                ),
              ),
            const SizedBox(height: 16),
            Text(i18n.t('ruleEditor.actionLegend'),
                style: theme.textTheme.titleSmall),
            const SizedBox(height: 8),
            SelectField<_ActionChoice>(
              label: i18n.t('ruleEditor.actionLabel'),
              value: _action,
              options: _isSchedule
                  ? [
                      SelectOption(_ActionChoice.create,
                          i18n.t('ruleEditor.action.create')),
                      SelectOption(_ActionChoice.notify,
                          i18n.t('ruleEditor.action.notify')),
                    ]
                  : [
                      SelectOption(_ActionChoice.reschedule,
                          i18n.t('ruleEditor.action.reschedule')),
                      SelectOption(_ActionChoice.clone,
                          i18n.t('ruleEditor.action.clone')),
                      SelectOption(_ActionChoice.create,
                          i18n.t('ruleEditor.action.create')),
                      SelectOption(_ActionChoice.addLabel,
                          i18n.t('ruleEditor.action.addLabel')),
                      SelectOption(_ActionChoice.removeLabel,
                          i18n.t('ruleEditor.action.removeLabel')),
                      SelectOption(
                          _ActionChoice.pin, i18n.t('ruleEditor.action.pin')),
                      SelectOption(_ActionChoice.notify,
                          i18n.t('ruleEditor.action.notify')),
                    ],
              onChanged: (value) => setState(() => _action = value),
            ),
            if (_action == _ActionChoice.reschedule) ...[
              const SizedBox(height: 8),
              _MinutesField(
                  controller: _dueDelay,
                  label: i18n.t('ruleEditor.dueInLabel')),
              const SizedBox(height: 8),
              _MinutesField(
                  controller: _remindDelay,
                  label: i18n.t('ruleEditor.remindInLabel')),
            ],
            if (_action == _ActionChoice.clone) ...[
              const SizedBox(height: 8),
              TextField(
                controller: _cloneTitle,
                decoration: InputDecoration(
                  labelText: i18n.t('ruleEditor.newTitleLabel'),
                ),
              ),
              const SizedBox(height: 8),
              _MinutesField(
                  controller: _dueDelay,
                  label: i18n.t('ruleEditor.dueInLabel')),
              const SizedBox(height: 8),
              _MinutesField(
                  controller: _remindDelay,
                  label: i18n.t('ruleEditor.remindInLabel')),
            ],
            if (_action == _ActionChoice.create) ...[
              const SizedBox(height: 8),
              TextField(
                controller: _createTitle,
                decoration: InputDecoration(
                  labelText: i18n.t('ruleEditor.createTitleLabel'),
                  hintText: i18n.t('ruleEditor.createTitlePlaceholder'),
                ),
              ),
              const SizedBox(height: 8),
              TextField(
                controller: _createBody,
                maxLines: 3,
                decoration: InputDecoration(
                    labelText: i18n.t('ruleEditor.createBodyLabel')),
              ),
              const SizedBox(height: 8),
              TextField(
                controller: _createLabels,
                decoration: InputDecoration(
                  labelText: i18n.t('ruleEditor.createLabelsLabel'),
                ),
              ),
              const SizedBox(height: 8),
              _TriSelect<ItemStatus?>(
                label: i18n.t('ruleEditor.createStatusLabel'),
                value: _createStatus,
                anyLabel: i18n.t('ruleEditor.statusAuto'),
                options: [
                  SelectOption(ItemStatus.note, i18n.t('status.note')),
                  SelectOption(ItemStatus.todo, i18n.t('status.todo')),
                  SelectOption(ItemStatus.done, i18n.t('status.done')),
                ],
                onChanged: (value) => setState(() => _createStatus = value),
              ),
              CheckboxListTile(
                contentPadding: EdgeInsets.zero,
                title: Text(i18n.t('ruleEditor.createPinnedLabel')),
                value: _createPinned,
                onChanged: (value) =>
                    setState(() => _createPinned = value ?? false),
              ),
              const SizedBox(height: 8),
              _MinutesField(
                  controller: _dueDelay,
                  label: i18n.t('ruleEditor.dueInLabel')),
              const SizedBox(height: 8),
              _MinutesField(
                  controller: _remindDelay,
                  label: i18n.t('ruleEditor.remindInLabel')),
            ],
            if (_action == _ActionChoice.addLabel ||
                _action == _ActionChoice.removeLabel) ...[
              const SizedBox(height: 8),
              TextField(
                controller: _actionLabel,
                decoration: InputDecoration(
                  labelText: _action == _ActionChoice.addLabel
                      ? i18n.t('ruleEditor.addLabelLabel')
                      : i18n.t('ruleEditor.removeLabelLabel'),
                  hintText: _action == _ActionChoice.addLabel
                      ? i18n.t('ruleEditor.addLabelPlaceholder')
                      : i18n.t('ruleEditor.removeLabelPlaceholder'),
                ),
              ),
            ],
            if (_action == _ActionChoice.notify) ...[
              const SizedBox(height: 8),
              TextField(
                controller: _notifyMessage,
                decoration: InputDecoration(
                  labelText: i18n.t('ruleEditor.notifyMessageLabel'),
                  hintText: i18n.t('ruleEditor.notifyMessagePlaceholder'),
                ),
              ),
            ],
            if (_error != null) ...[
              const SizedBox(height: 8),
              Text(_error!, style: TextStyle(color: theme.colorScheme.error)),
            ],
            const SizedBox(height: 16),
            Row(
              mainAxisAlignment: MainAxisAlignment.end,
              children: [
                TextButton(
                  onPressed: () => Navigator.of(context).pop(),
                  child: Text(i18n.t('common.cancel')),
                ),
                const SizedBox(width: 8),
                FilledButton(
                  onPressed: _save,
                  child: Text(_isNew
                      ? i18n.t('ruleEditor.submitNew')
                      : i18n.t('ruleEditor.submitEdit')),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

class _TriStateField extends StatelessWidget {
  const _TriStateField(
      {required this.label, required this.value, required this.onChanged});

  final String label;
  final _TriState value;
  final ValueChanged<_TriState> onChanged;

  @override
  Widget build(BuildContext context) {
    final i18n = AppServices.i18n;
    return SelectField<_TriState>(
      label: label,
      value: value,
      options: [
        SelectOption(_TriState.any, i18n.t('ruleEditor.any')),
        SelectOption(_TriState.yes, i18n.t('ruleEditor.yes')),
        SelectOption(_TriState.no, i18n.t('ruleEditor.no')),
      ],
      onChanged: onChanged,
    );
  }
}

class _TriSelect<T> extends StatelessWidget {
  const _TriSelect({
    required this.label,
    required this.value,
    required this.anyLabel,
    required this.options,
    required this.onChanged,
  });

  final String label;
  final T value;
  final String anyLabel;
  final List<SelectOption<T>> options;
  final ValueChanged<T?> onChanged;

  @override
  Widget build(BuildContext context) {
    return DropdownButtonFormField<Object?>(
      initialValue: value,
      decoration: InputDecoration(labelText: label),
      items: [
        DropdownMenuItem<Object?>(value: null, child: Text(anyLabel)),
        for (final option in options)
          DropdownMenuItem<Object?>(
              value: option.value, child: Text(option.label)),
      ],
      onChanged: (next) => onChanged(next as T?),
    );
  }
}

class _MinutesField extends StatelessWidget {
  const _MinutesField({required this.controller, required this.label});

  final TextEditingController controller;
  final String label;

  @override
  Widget build(BuildContext context) {
    return TextField(
      controller: controller,
      keyboardType: TextInputType.number,
      decoration: InputDecoration(labelText: label),
    );
  }
}
