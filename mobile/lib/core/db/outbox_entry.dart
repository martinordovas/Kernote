/// A single coalesced pending mutation waiting to be pushed to `/api/sync`.
library;

import '../models/enums.dart';
import '../models/json.dart';
import '../models/sync.dart';

class OutboxEntry {
  const OutboxEntry({
    required this.key,
    required this.token,
    required this.entity,
    required this.entityId,
    required this.baseVersion,
    required this.mutation,
    required this.queuedAt,
  });

  final String key;
  final String token;
  final SyncEntity entity;
  final String entityId;

  /// Last server version this mutation is based on, or null for a new entity.
  final int? baseVersion;
  final SyncMutation mutation;
  final int queuedAt;

  Map<String, Object?> toJson() => {
        'key': key,
        'token': token,
        'entity': entity.name,
        'entityId': entityId,
        'baseVersion': baseVersion,
        'mutation': mutation.toJson(),
        'queuedAt': queuedAt,
      };

  factory OutboxEntry.fromJson(Map<String, Object?> json) => OutboxEntry(
        key: jsonString(json, 'key') ?? '',
        token: jsonString(json, 'token') ?? '',
        entity: SyncEntity.parse(json['entity']),
        entityId: jsonString(json, 'entityId') ?? '',
        baseVersion: jsonInt(json, 'baseVersion'),
        mutation: SyncMutation.fromJson(jsonMap(json, 'mutation') ?? const {}),
        queuedAt: jsonInt(json, 'queuedAt') ?? 0,
      );

  OutboxEntry copyWith(
          {int? baseVersion, SyncMutation? mutation, String? token}) =>
      OutboxEntry(
        key: key,
        token: token ?? this.token,
        entity: entity,
        entityId: entityId,
        baseVersion: baseVersion ?? this.baseVersion,
        mutation: mutation ?? this.mutation,
        queuedAt: queuedAt,
      );

  /// Rebase this entry onto a new server version. A null version means the
  /// server has no entity: the entry base and the mutation's `base_version`
  /// are both cleared so the next push re-applies as a fresh create.
  OutboxEntry withBaseVersion(int? version) => version == null
      ? OutboxEntry(
          key: key,
          token: token,
          entity: entity,
          entityId: entityId,
          baseVersion: null,
          mutation: clearMutationBaseVersion(mutation),
          queuedAt: queuedAt,
        )
      : copyWith(
          baseVersion: version,
          mutation: rebaseMutation(mutation, version),
        );
}

/// Rebase a mutation onto a new server version (null clears the base version).
SyncMutation rebaseMutation(SyncMutation mutation, int? version) {
  if (version == null) return mutation;
  switch (mutation) {
    case UpsertItemMutation():
      return UpsertItemMutation(
        id: mutation.id,
        baseVersion: version,
        item: mutation.item,
      );
    case DeleteItemMutation():
      return DeleteItemMutation(id: mutation.id, baseVersion: version);
    case UpsertRuleMutation():
      return UpsertRuleMutation(
        id: mutation.id,
        baseVersion: version,
        rule: mutation.rule,
      );
    case DeleteRuleMutation():
      return DeleteRuleMutation(id: mutation.id, baseVersion: version);
    case UpsertSettingsMutation():
      return UpsertSettingsMutation(
          baseVersion: version, settings: mutation.settings);
    case MarkNotificationReadMutation():
      return mutation;
  }
}

/// Clear the base version of a mutation (used when the server has no entity).
SyncMutation clearMutationBaseVersion(SyncMutation mutation) {
  switch (mutation) {
    case UpsertItemMutation():
      return UpsertItemMutation(
          id: mutation.id, baseVersion: null, item: mutation.item);
    case DeleteItemMutation():
      return DeleteItemMutation(id: mutation.id, baseVersion: null);
    case UpsertRuleMutation():
      return UpsertRuleMutation(
          id: mutation.id, baseVersion: null, rule: mutation.rule);
    case DeleteRuleMutation():
      return DeleteRuleMutation(id: mutation.id, baseVersion: null);
    case UpsertSettingsMutation():
      return UpsertSettingsMutation(
          baseVersion: null, settings: mutation.settings);
    case MarkNotificationReadMutation():
      return mutation;
  }
}
