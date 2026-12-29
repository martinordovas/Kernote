/// Compact summaries for automation rules, mirroring the web client's
/// `I18nService.ruleConfigSummary`.
library;

import '../models/rule.dart';
import 'format.dart';
import 'strings.dart';

String ruleTriggerSummary(I18n i18n, RuleTrigger trigger) {
  switch (trigger) {
    case ItemCompletedTrigger():
      return i18n.t('rule.trigger.completed');
    case ItemDueTrigger():
      return i18n.t('rule.trigger.due');
    case LabelAddedTrigger():
      return i18n.t('rule.trigger.labelAdded', {'label': trigger.label});
    case ScheduleTrigger():
      return formatScheduleInterval(i18n, trigger.everyMinutes);
    case RawRuleTrigger():
      return trigger.type;
  }
}

List<String> ruleConditionParts(I18n i18n, RuleCondition condition) {
  final parts = <String>[];
  if (condition.status != null) {
    parts.add(i18n.t('rule.cond.status',
        {'status': i18n.t('status.${condition.status!.name}')}));
  }
  if (condition.hasDue == true) parts.add(i18n.t('rule.cond.hasDue'));
  if (condition.hasDue == false) parts.add(i18n.t('rule.cond.noDue'));
  if (condition.hasReminder == true) parts.add(i18n.t('rule.cond.hasReminder'));
  if (condition.hasReminder == false) parts.add(i18n.t('rule.cond.noReminder'));
  if (condition.pinned == true) parts.add(i18n.t('rule.cond.pinned'));
  if (condition.pinned == false) parts.add(i18n.t('rule.cond.notPinned'));
  if (condition.label != null) {
    parts.add(i18n.t('rule.cond.label', {'label': condition.label!}));
  }
  if (condition.titleContains != null) {
    parts.add(i18n.t('rule.cond.text', {'text': condition.titleContains!}));
  }
  return parts;
}

String ruleActionSummary(I18n i18n, RuleAction action) {
  switch (action) {
    case RescheduleAction():
      final parts = <String>[
        if (action.dueInMinutes != null)
          i18n.t('rule.action.dueIn',
              {'delay': formatDurationMinutes(i18n, action.dueInMinutes!)}),
        if (action.remindInMinutes != null)
          i18n.t('rule.action.remindIn',
              {'delay': formatDurationMinutes(i18n, action.remindInMinutes!)}),
      ];
      return i18n.t('rule.action.reschedule', {'parts': parts.join(', ')});
    case CloneItemAction():
      final parts = <String>[
        if (action.dueInMinutes != null)
          i18n.t('rule.action.dueIn',
              {'delay': formatDurationMinutes(i18n, action.dueInMinutes!)}),
        if (action.remindInMinutes != null)
          i18n.t('rule.action.remindIn',
              {'delay': formatDurationMinutes(i18n, action.remindInMinutes!)}),
        if (action.title != null)
          i18n.t('rule.action.asTitle', {'title': action.title!}),
      ];
      return parts.isEmpty
          ? i18n.t('rule.action.clone')
          : i18n.t('rule.action.cloneWith', {'parts': parts.join(', ')});
    case CreateItemAction():
      final parts = <String>[
        if (action.dueInMinutes != null)
          i18n.t('rule.action.dueIn',
              {'delay': formatDurationMinutes(i18n, action.dueInMinutes!)}),
        if (action.remindInMinutes != null)
          i18n.t('rule.action.remindIn',
              {'delay': formatDurationMinutes(i18n, action.remindInMinutes!)}),
      ];
      return parts.isEmpty
          ? i18n.t('rule.action.create', {'title': action.title})
          : i18n.t('rule.action.createWith',
              {'title': action.title, 'parts': parts.join(', ')});
    case AddLabelAction():
      return i18n.t('rule.action.addLabel', {'label': action.label});
    case RemoveLabelAction():
      return i18n.t('rule.action.removeLabel', {'label': action.label});
    case PinAction():
      return i18n.t('rule.action.pin');
    case NotifyAction():
      return action.message == null
          ? i18n.t('rule.action.notifyDefault')
          : i18n.t('rule.action.notify', {'message': action.message!});
    case RawRuleAction():
      return action.type;
  }
}

/// Full "When X · If Y · Then Z" summary for a rule card.
String ruleSummary(I18n i18n, RuleConfig config) {
  final when = ruleTriggerSummary(i18n, config.trigger);
  final conditions = ruleConditionParts(i18n, config.condition);
  final then = ruleActionSummary(i18n, config.action);
  final parts = <String>['${i18n.t('rules.when')} $when'];
  if (conditions.isNotEmpty) {
    parts.add('${i18n.t('rules.if')} ${conditions.join(', ')}');
  }
  parts.add('${i18n.t('rules.then')} $then');
  return parts.join(' · ');
}
