/// Wire models for the incremental sync protocol (`POST /api/sync`).
///
/// Mutations are tagged by `op`. `base_version` is serialized even when null
/// (matching the web client), except for `mark_notification_read` which has no
/// version.
library;

import 'enums.dart';
import 'item.dart';
import 'json.dart';
import 'notification.dart';
import 'rule.dart';
import 'settings.dart';

sealed class SyncMutation {
  const SyncMutation();

  String get op;

  Map<String, Object?> toJson();

  factory SyncMutation.fromJson(Map<String, Object?> json) {
    final op = jsonString(json, 'op') ?? '';
    switch (op) {
      case 'upsert_item':
        final item = jsonMap(json, 'item');
        return UpsertItemMutation(
          id: jsonString(json, 'id') ?? '',
          baseVersion: jsonInt(json, 'base_version'),
          item: item != null ? ItemWrite.fromJson(item) : const ItemWrite(),
        );
      case 'delete_item':
        return DeleteItemMutation(
          id: jsonString(json, 'id') ?? '',
          baseVersion: jsonInt(json, 'base_version'),
        );
      case 'upsert_rule':
        final rule = jsonMap(json, 'rule');
        return UpsertRuleMutation(
          id: jsonString(json, 'id') ?? '',
          baseVersion: jsonInt(json, 'base_version'),
          rule: rule != null
              ? RuleWrite.fromJson(rule)
              : const RuleWrite(
                  name: '',
                  config: RuleConfig(
                    trigger: ItemCompletedTrigger(),
                    action: PinAction(),
                  ),
                ),
        );
      case 'delete_rule':
        return DeleteRuleMutation(
          id: jsonString(json, 'id') ?? '',
          baseVersion: jsonInt(json, 'base_version'),
        );
      case 'mark_notification_read':
        return MarkNotificationReadMutation(
          id: jsonString(json, 'id') ?? '',
          read: jsonBool(json, 'read') ?? true,
        );
      case 'upsert_settings':
        final settings = jsonMap(json, 'settings');
        return UpsertSettingsMutation(
          baseVersion: jsonInt(json, 'base_version'),
          settings: settings != null
              ? UserSettingsWrite(
                  theme: settings['theme'] == null
                      ? null
                      : ThemePreference.parse(settings['theme']),
                  accent: settings['accent'] == null
                      ? null
                      : AccentColor.parse(settings['accent']),
                )
              : const UserSettingsWrite(),
        );
      default:
        throw FormatException('Unknown sync mutation op: $op');
    }
  }
}

class UpsertItemMutation extends SyncMutation {
  const UpsertItemMutation(
      {required this.id, this.baseVersion, required this.item});

  final String id;
  final int? baseVersion;
  final ItemWrite item;

  @override
  String get op => 'upsert_item';

  @override
  Map<String, Object?> toJson() =>
      {'op': op, 'id': id, 'base_version': baseVersion, 'item': item.toJson()};
}

class DeleteItemMutation extends SyncMutation {
  const DeleteItemMutation({required this.id, this.baseVersion});

  final String id;
  final int? baseVersion;

  @override
  String get op => 'delete_item';

  @override
  Map<String, Object?> toJson() =>
      {'op': op, 'id': id, 'base_version': baseVersion};
}

class UpsertRuleMutation extends SyncMutation {
  const UpsertRuleMutation(
      {required this.id, this.baseVersion, required this.rule});

  final String id;
  final int? baseVersion;
  final RuleWrite rule;

  @override
  String get op => 'upsert_rule';

  @override
  Map<String, Object?> toJson() =>
      {'op': op, 'id': id, 'base_version': baseVersion, 'rule': rule.toJson()};
}

class DeleteRuleMutation extends SyncMutation {
  const DeleteRuleMutation({required this.id, this.baseVersion});

  final String id;
  final int? baseVersion;

  @override
  String get op => 'delete_rule';

  @override
  Map<String, Object?> toJson() =>
      {'op': op, 'id': id, 'base_version': baseVersion};
}

class MarkNotificationReadMutation extends SyncMutation {
  const MarkNotificationReadMutation({required this.id, required this.read});

  final String id;
  final bool read;

  @override
  String get op => 'mark_notification_read';

  @override
  Map<String, Object?> toJson() => {'op': op, 'id': id, 'read': read};
}

class UpsertSettingsMutation extends SyncMutation {
  const UpsertSettingsMutation({this.baseVersion, required this.settings});

  final int? baseVersion;
  final UserSettingsWrite settings;

  @override
  String get op => 'upsert_settings';

  @override
  Map<String, Object?> toJson() =>
      {'op': op, 'base_version': baseVersion, 'settings': settings.toJson()};
}

class SyncRequest {
  const SyncRequest({this.since = 0, this.mutations = const []});

  final int since;
  final List<SyncMutation> mutations;

  Map<String, Object?> toJson() => {
        'since': since,
        'mutations': [for (final mutation in mutations) mutation.toJson()],
      };
}

class SyncResult {
  const SyncResult({
    required this.mutationIndex,
    required this.entity,
    required this.id,
    required this.outcome,
    this.version,
    this.error,
  });

  final int mutationIndex;
  final SyncEntity entity;
  final String id;
  final SyncOutcome outcome;
  final int? version;
  final String? error;

  factory SyncResult.fromJson(Map<String, Object?> json) => SyncResult(
        mutationIndex: jsonInt(json, 'mutation_index') ?? 0,
        entity: SyncEntity.parse(json['entity']),
        id: jsonString(json, 'id') ?? '',
        outcome: SyncOutcome.parse(json['outcome']),
        version: jsonInt(json, 'version'),
        error: jsonString(json, 'error'),
      );
}

class SyncResponse {
  const SyncResponse({
    required this.cursor,
    required this.serverTime,
    required this.items,
    required this.rules,
    required this.notifications,
    this.settings,
    required this.results,
  });

  final int cursor;
  final String serverTime;
  final List<Item> items;
  final List<Rule> rules;
  final List<Notification> notifications;
  final UserSettings? settings;
  final List<SyncResult> results;

  factory SyncResponse.fromJson(Map<String, Object?> json) {
    // Row-level parsing is tolerant: one malformed row is skipped instead of
    // aborting the whole response (mirrors the web client's pass-through).
    final items = <Item>[];
    for (final raw in jsonList(json, 'items') ?? const []) {
      if (raw is! Map<String, Object?>) continue;
      try {
        items.add(Item.fromJson(raw));
      } catch (_) {
        // Skip malformed rows.
      }
    }
    final rules = <Rule>[];
    for (final raw in jsonList(json, 'rules') ?? const []) {
      if (raw is! Map<String, Object?>) continue;
      try {
        rules.add(Rule.fromJson(raw));
      } catch (_) {
        // Skip malformed rows.
      }
    }
    final notifications = <Notification>[];
    for (final raw in jsonList(json, 'notifications') ?? const []) {
      if (raw is! Map<String, Object?>) continue;
      try {
        notifications.add(Notification.fromJson(raw));
      } catch (_) {
        // Skip malformed rows.
      }
    }
    final results = <SyncResult>[];
    for (final raw in jsonList(json, 'results') ?? const []) {
      if (raw is! Map<String, Object?>) continue;
      try {
        results.add(SyncResult.fromJson(raw));
      } catch (_) {
        // Skip malformed rows.
      }
    }
    final settings = jsonMap(json, 'settings');
    return SyncResponse(
      cursor: jsonInt(json, 'cursor') ?? 0,
      serverTime: jsonString(json, 'server_time') ?? '',
      items: items,
      rules: rules,
      notifications: notifications,
      settings: settings != null ? UserSettings.fromJson(settings) : null,
      results: results,
    );
  }
}
