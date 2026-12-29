/// Wire models for automation rules: `RuleTrigger`, `RuleCondition`,
/// `RuleAction`, `RuleConfig`, `RuleWrite`, `Rule`.
///
/// Triggers and actions are internally tagged by `type`; on the wire each is a
/// flat JSON object. Unknown types are preserved through `RawRuleTrigger` /
/// `RawRuleAction` so forward-compatible payloads round-trip untouched.
library;

import 'enums.dart';
import 'json.dart';

// ---------------------------------------------------------------------------
// Triggers
// ---------------------------------------------------------------------------

sealed class RuleTrigger {
  const RuleTrigger();

  String get type;

  Map<String, Object?> toJson();

  factory RuleTrigger.fromJson(Map<String, Object?> json) {
    final type = jsonString(json, 'type') ?? '';
    switch (type) {
      case 'item_completed':
        return const ItemCompletedTrigger();
      case 'item_due':
        return const ItemDueTrigger();
      case 'label_added':
        return LabelAddedTrigger(label: jsonString(json, 'label') ?? '');
      case 'schedule':
        return ScheduleTrigger(
            everyMinutes: jsonInt(json, 'every_minutes') ?? 0);
      default:
        return RawRuleTrigger(raw: Map.of(json));
    }
  }
}

class ItemCompletedTrigger extends RuleTrigger {
  const ItemCompletedTrigger();

  @override
  String get type => 'item_completed';

  @override
  Map<String, Object?> toJson() => {'type': type};
}

class ItemDueTrigger extends RuleTrigger {
  const ItemDueTrigger();

  @override
  String get type => 'item_due';

  @override
  Map<String, Object?> toJson() => {'type': type};
}

class LabelAddedTrigger extends RuleTrigger {
  const LabelAddedTrigger({required this.label});

  final String label;

  @override
  String get type => 'label_added';

  @override
  Map<String, Object?> toJson() => {'type': type, 'label': label};
}

class ScheduleTrigger extends RuleTrigger {
  const ScheduleTrigger({required this.everyMinutes});

  final int everyMinutes;

  @override
  String get type => 'schedule';

  @override
  Map<String, Object?> toJson() =>
      {'type': type, 'every_minutes': everyMinutes};
}

/// Preserved unknown trigger so payloads round-trip without data loss.
class RawRuleTrigger extends RuleTrigger {
  const RawRuleTrigger({required this.raw});

  final Map<String, Object?> raw;

  @override
  String get type => jsonString(raw, 'type') ?? '';

  @override
  Map<String, Object?> toJson() => raw;
}

// ---------------------------------------------------------------------------
// Conditions
// ---------------------------------------------------------------------------

/// Optional AND-combined conditions evaluated against the source item.
/// Omitted fields are ignored; an empty condition always matches.
class RuleCondition {
  const RuleCondition({
    this.status,
    this.hasDue,
    this.hasReminder,
    this.label,
    this.titleContains,
    this.pinned,
  });

  final ItemStatus? status;
  final bool? hasDue;
  final bool? hasReminder;
  final String? label;
  final String? titleContains;
  final bool? pinned;

  bool get isEmpty =>
      status == null &&
      hasDue == null &&
      hasReminder == null &&
      label == null &&
      titleContains == null &&
      pinned == null;

  factory RuleCondition.fromJson(Map<String, Object?> json) => RuleCondition(
        status:
            json['status'] == null ? null : ItemStatus.parse(json['status']),
        hasDue: jsonBool(json, 'has_due'),
        hasReminder: jsonBool(json, 'has_reminder'),
        label: jsonString(json, 'label'),
        titleContains: jsonString(json, 'title_contains'),
        pinned: jsonBool(json, 'pinned'),
      );

  Map<String, Object?> toJson() => {
        if (status != null) 'status': status!.name,
        if (hasDue != null) 'has_due': hasDue,
        if (hasReminder != null) 'has_reminder': hasReminder,
        if (label != null) 'label': label,
        if (titleContains != null) 'title_contains': titleContains,
        if (pinned != null) 'pinned': pinned,
      };
}

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

sealed class RuleAction {
  const RuleAction();

  String get type;

  Map<String, Object?> toJson();

  factory RuleAction.fromJson(Map<String, Object?> json) {
    final type = jsonString(json, 'type') ?? '';
    switch (type) {
      case 'reschedule':
        return RescheduleAction(
          dueInMinutes: jsonInt(json, 'due_in_minutes'),
          remindInMinutes: jsonInt(json, 'remind_in_minutes'),
        );
      case 'clone_item':
        return CloneItemAction(
          title: jsonString(json, 'title'),
          dueInMinutes: jsonInt(json, 'due_in_minutes'),
          remindInMinutes: jsonInt(json, 'remind_in_minutes'),
        );
      case 'create_item':
        return CreateItemAction(
          title: jsonString(json, 'title') ?? '',
          body: jsonString(json, 'body'),
          labels: [
            for (final raw in jsonList(json, 'labels') ?? const [])
              if (raw is String) raw
          ],
          pinned: jsonBool(json, 'pinned'),
          status:
              json['status'] == null ? null : ItemStatus.parse(json['status']),
          dueInMinutes: jsonInt(json, 'due_in_minutes'),
          remindInMinutes: jsonInt(json, 'remind_in_minutes'),
        );
      case 'add_label':
        return AddLabelAction(label: jsonString(json, 'label') ?? '');
      case 'remove_label':
        return RemoveLabelAction(label: jsonString(json, 'label') ?? '');
      case 'pin':
        return const PinAction();
      case 'notify':
        return NotifyAction(message: jsonString(json, 'message'));
      default:
        return RawRuleAction(raw: Map.of(json));
    }
  }
}

class RescheduleAction extends RuleAction {
  const RescheduleAction({this.dueInMinutes, this.remindInMinutes});

  final int? dueInMinutes;
  final int? remindInMinutes;

  @override
  String get type => 'reschedule';

  @override
  Map<String, Object?> toJson() => {
        'type': type,
        if (dueInMinutes != null) 'due_in_minutes': dueInMinutes,
        if (remindInMinutes != null) 'remind_in_minutes': remindInMinutes,
      };
}

class CloneItemAction extends RuleAction {
  const CloneItemAction({this.title, this.dueInMinutes, this.remindInMinutes});

  final String? title;
  final int? dueInMinutes;
  final int? remindInMinutes;

  @override
  String get type => 'clone_item';

  @override
  Map<String, Object?> toJson() => {
        'type': type,
        if (title != null) 'title': title,
        if (dueInMinutes != null) 'due_in_minutes': dueInMinutes,
        if (remindInMinutes != null) 'remind_in_minutes': remindInMinutes,
      };
}

class CreateItemAction extends RuleAction {
  const CreateItemAction({
    required this.title,
    this.body,
    this.labels = const [],
    this.pinned,
    this.status,
    this.dueInMinutes,
    this.remindInMinutes,
  });

  final String title;
  final String? body;
  final List<String> labels;
  final bool? pinned;
  final ItemStatus? status;
  final int? dueInMinutes;
  final int? remindInMinutes;

  @override
  String get type => 'create_item';

  @override
  Map<String, Object?> toJson() => {
        'type': type,
        'title': title,
        if (body != null) 'body': body,
        if (labels.isNotEmpty) 'labels': labels,
        if (pinned != null) 'pinned': pinned,
        if (status != null) 'status': status!.name,
        if (dueInMinutes != null) 'due_in_minutes': dueInMinutes,
        if (remindInMinutes != null) 'remind_in_minutes': remindInMinutes,
      };
}

class AddLabelAction extends RuleAction {
  const AddLabelAction({required this.label});

  final String label;

  @override
  String get type => 'add_label';

  @override
  Map<String, Object?> toJson() => {'type': type, 'label': label};
}

class RemoveLabelAction extends RuleAction {
  const RemoveLabelAction({required this.label});

  final String label;

  @override
  String get type => 'remove_label';

  @override
  Map<String, Object?> toJson() => {'type': type, 'label': label};
}

class PinAction extends RuleAction {
  const PinAction();

  @override
  String get type => 'pin';

  @override
  Map<String, Object?> toJson() => {'type': type};
}

class NotifyAction extends RuleAction {
  const NotifyAction({this.message});

  final String? message;

  @override
  String get type => 'notify';

  @override
  Map<String, Object?> toJson() =>
      {'type': type, if (message != null) 'message': message};
}

/// Preserved unknown action so payloads round-trip without data loss.
class RawRuleAction extends RuleAction {
  const RawRuleAction({required this.raw});

  final Map<String, Object?> raw;

  @override
  String get type => jsonString(raw, 'type') ?? '';

  @override
  Map<String, Object?> toJson() => raw;
}

// ---------------------------------------------------------------------------
// Config / write / stored rule
// ---------------------------------------------------------------------------

class RuleConfig {
  const RuleConfig(
      {required this.trigger,
      this.condition = const RuleCondition(),
      required this.action});

  final RuleTrigger trigger;
  final RuleCondition condition;
  final RuleAction action;

  factory RuleConfig.fromJson(Map<String, Object?> json) {
    final triggerRaw = jsonMap(json, 'trigger');
    final conditionRaw = jsonMap(json, 'condition');
    final actionRaw = jsonMap(json, 'action');
    return RuleConfig(
      trigger: triggerRaw != null
          ? RuleTrigger.fromJson(triggerRaw)
          : const ItemCompletedTrigger(),
      condition: conditionRaw != null
          ? RuleCondition.fromJson(conditionRaw)
          : const RuleCondition(),
      action: actionRaw != null
          ? RuleAction.fromJson(actionRaw)
          : const PinAction(),
    );
  }

  Map<String, Object?> toJson() => {
        'trigger': trigger.toJson(),
        'condition': condition.toJson(),
        'action': action.toJson(),
      };
}

class RuleWrite {
  const RuleWrite(
      {required this.name, this.enabled = true, required this.config});

  final String name;
  final bool enabled;
  final RuleConfig config;

  factory RuleWrite.fromJson(Map<String, Object?> json) => RuleWrite(
        name: jsonString(json, 'name') ?? '',
        enabled: jsonBool(json, 'enabled') ?? true,
        config: RuleConfig.fromJson(jsonMap(json, 'config') ?? const {}),
      );

  Map<String, Object?> toJson() => {
        'name': name,
        'enabled': enabled,
        'config': config.toJson(),
      };
}

class Rule {
  const Rule({
    required this.id,
    required this.name,
    required this.enabled,
    required this.config,
    required this.version,
    required this.createdAt,
    required this.updatedAt,
    this.deletedAt,
  });

  final String id;
  final String name;
  final bool enabled;
  final RuleConfig config;
  final int version;
  final String createdAt;
  final String updatedAt;
  final String? deletedAt;

  bool get isDeleted => deletedAt != null;

  factory Rule.fromJson(Map<String, Object?> json) => Rule(
        id: jsonAs<String>(json['id'], 'rule id'),
        name: jsonString(json, 'name') ?? '',
        enabled: jsonBool(json, 'enabled') ?? true,
        config: RuleConfig.fromJson(jsonMap(json, 'config') ?? const {}),
        version: jsonInt(json, 'version') ?? 0,
        createdAt: jsonString(json, 'created_at') ?? '',
        updatedAt: jsonString(json, 'updated_at') ?? '',
        deletedAt: jsonString(json, 'deleted_at'),
      );

  Map<String, Object?> toJson() => {
        'id': id,
        'name': name,
        'enabled': enabled,
        'config': config.toJson(),
        'version': version,
        'created_at': createdAt,
        'updated_at': updatedAt,
        'deleted_at': deletedAt,
      };
}
