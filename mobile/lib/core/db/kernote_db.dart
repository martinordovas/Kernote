/// Local SQLite persistence wrapper with the same semantics as the web
/// client's IndexedDB layer:
///
/// - Entities are stored as raw JSON rows keyed by id (including tombstones).
/// - `write(PersistPlan)` applies puts/deletes atomically in one transaction.
/// - Meta rows hold `cursor`, `last_synced_at`, and cached account `settings`.
///
/// If the database file cannot be opened, the wrapper falls back to an
/// in-memory database so the app keeps working while `available` reports the
/// degraded mode.
library;

import 'dart:convert';
import 'dart:io';

import 'package:drift/drift.dart' hide isNull;
import 'package:drift/native.dart';
import 'package:path/path.dart' as p;
import 'package:path_provider/path_provider.dart';

import '../models/item.dart';
import '../models/notification.dart';
import '../models/rule.dart';
import '../models/settings.dart';
import '../util/text.dart';
import 'kernote_database.dart';
import 'outbox_entry.dart';

/// Batched atomic persistence plan. Null fields are skipped.
class PersistPlan {
  const PersistPlan({
    this.itemsPut,
    this.itemsDelete,
    this.rulesPut,
    this.rulesDelete,
    this.notificationsPut,
    this.notificationsDelete,
    this.outboxPut,
    this.outboxDelete,
    this.metaPut,
  });

  final List<Item>? itemsPut;
  final List<String>? itemsDelete;
  final List<Rule>? rulesPut;
  final List<String>? rulesDelete;
  final List<Notification>? notificationsPut;
  final List<String>? notificationsDelete;
  final List<OutboxEntry>? outboxPut;
  final List<String>? outboxDelete;
  final List<MetaEntry>? metaPut;

  bool get isEmpty =>
      itemsPut == null &&
      itemsDelete == null &&
      rulesPut == null &&
      rulesDelete == null &&
      notificationsPut == null &&
      notificationsDelete == null &&
      outboxPut == null &&
      outboxDelete == null &&
      metaPut == null;
}

/// A single meta key/value entry; the value is JSON-encoded on write.
class MetaEntry {
  const MetaEntry(this.key, this.value);

  final String key;
  final Object? value;
}

class LoadedState {
  const LoadedState({
    this.items = const [],
    this.rules = const [],
    this.notifications = const [],
    this.outbox = const [],
    this.cursor = 0,
    this.lastSyncedAt,
    this.settings,
  });

  final List<Item> items;
  final List<Rule> rules;
  final List<Notification> notifications;
  final List<OutboxEntry> outbox;
  final int cursor;
  final String? lastSyncedAt;
  final UserSettings? settings;
}

class KernoteDb {
  KernoteDb._(this._db, this._available);

  final KernoteDatabase _db;
  final bool _available;

  /// Tail of the write queue, used by tests to await pending persistence.
  Future<void> _pendingWrites = Future<void>.value();

  bool get available => _available;

  /// Await every write issued so far (useful before closing in tests).
  Future<void> drain() => _pendingWrites;

  /// Open the on-device database file; falls back to memory on failure.
  static Future<KernoteDb> open() async {
    try {
      final directory = await getApplicationSupportDirectory();
      final file = File(p.join(directory.path, 'kernote.db'));
      final database = KernoteDatabase(
        NativeDatabase.createInBackground(file),
      );
      return KernoteDb._(database, true);
    } catch (error) {
      // Persistence is unavailable; keep the app working in memory.
      return KernoteDb._(KernoteDatabase(NativeDatabase.memory()), false);
    }
  }

  /// In-memory database used by tests.
  static KernoteDb inMemory() =>
      KernoteDb._(KernoteDatabase(NativeDatabase.memory()), true);

  Future<void> close() => _db.close();

  Future<LoadedState> loadAll() async {
    final itemRows = await _db.select(_db.itemRows).get();
    final ruleRows = await _db.select(_db.ruleRows).get();
    final notificationRows = await _db.select(_db.notificationRows).get();
    final outboxRows = await _db.select(_db.outboxRows).get();
    final metaRows = await _db.select(_db.metaRows).get();

    Item? parseItem(String raw) {
      try {
        final decoded = jsonDecode(raw);
        if (decoded is! Map<String, Object?>) return null;
        return Item.fromJson(sanitizeDeep(decoded));
      } catch (_) {
        return null;
      }
    }

    Rule? parseRule(String raw) {
      try {
        final decoded = jsonDecode(raw);
        if (decoded is! Map<String, Object?>) return null;
        return Rule.fromJson(sanitizeDeep(decoded));
      } catch (_) {
        return null;
      }
    }

    Notification? parseNotification(String raw) {
      try {
        final decoded = jsonDecode(raw);
        if (decoded is! Map<String, Object?>) return null;
        return Notification.fromJson(sanitizeDeep(decoded));
      } catch (_) {
        return null;
      }
    }

    OutboxEntry? parseOutbox(String raw) {
      try {
        final decoded = jsonDecode(raw);
        if (decoded is! Map<String, Object?>) return null;
        return OutboxEntry.fromJson(sanitizeDeep(decoded));
      } catch (_) {
        return null;
      }
    }

    Object? metaValue(String key) {
      for (final row in metaRows) {
        if (row.key != key) continue;
        final value = row.value;
        if (value == null) return null;
        try {
          return jsonDecode(value);
        } catch (_) {
          return null;
        }
      }
      return null;
    }

    final Object? settingsValue = metaValue('settings');
    UserSettings? settings;
    if (settingsValue is Map<String, Object?>) {
      try {
        settings = UserSettings.tryStrictFromJson(sanitizeDeep(settingsValue));
      } catch (_) {
        settings = null;
      }
    }

    final cursor = metaValue('cursor');
    final lastSynced = metaValue('last_synced_at');

    return LoadedState(
      items: [
        for (final row in itemRows)
          if (parseItem(row.json) case final item?) item
      ],
      rules: [
        for (final row in ruleRows)
          if (parseRule(row.json) case final rule?) rule
      ],
      notifications: [
        for (final row in notificationRows)
          if (parseNotification(row.json) case final notification?) notification
      ],
      outbox: [
        for (final row in outboxRows)
          if (parseOutbox(row.json) case final entry?) entry
      ],
      cursor: cursor is int ? cursor : 0,
      lastSyncedAt: lastSynced is String ? lastSynced : null,
      settings: settings,
    );
  }

  /// Persist a set of puts/deletes atomically in one transaction.
  Future<void> write(PersistPlan plan) {
    final result = _applyWrite(plan);
    _pendingWrites = _pendingWrites.then((_) => result, onError: (_) => result);
    return result;
  }

  Future<void> _applyWrite(PersistPlan plan) async {
    if (plan.isEmpty) return;
    await _db.transaction(() async {
      if (plan.itemsPut != null || plan.itemsDelete != null) {
        for (final item in plan.itemsPut ?? const <Item>[]) {
          await _db.into(_db.itemRows).insertOnConflictUpdate(
                ItemRowsCompanion.insert(
                    id: item.id, json: jsonEncode(item.toJson())),
              );
        }
        if (plan.itemsDelete != null && plan.itemsDelete!.isNotEmpty) {
          await (_db.delete(_db.itemRows)
                ..where((row) => row.id.isIn(plan.itemsDelete!)))
              .go();
        }
      }
      if (plan.rulesPut != null || plan.rulesDelete != null) {
        for (final rule in plan.rulesPut ?? const <Rule>[]) {
          await _db.into(_db.ruleRows).insertOnConflictUpdate(
                RuleRowsCompanion.insert(
                    id: rule.id, json: jsonEncode(rule.toJson())),
              );
        }
        if (plan.rulesDelete != null && plan.rulesDelete!.isNotEmpty) {
          await (_db.delete(_db.ruleRows)
                ..where((row) => row.id.isIn(plan.rulesDelete!)))
              .go();
        }
      }
      if (plan.notificationsPut != null || plan.notificationsDelete != null) {
        for (final notification
            in plan.notificationsPut ?? const <Notification>[]) {
          await _db.into(_db.notificationRows).insertOnConflictUpdate(
                NotificationRowsCompanion.insert(
                  id: notification.id,
                  json: jsonEncode(notification.toJson()),
                ),
              );
        }
        if (plan.notificationsDelete != null &&
            plan.notificationsDelete!.isNotEmpty) {
          await (_db.delete(_db.notificationRows)
                ..where((row) => row.id.isIn(plan.notificationsDelete!)))
              .go();
        }
      }
      if (plan.outboxPut != null || plan.outboxDelete != null) {
        if (plan.outboxDelete != null && plan.outboxDelete!.isNotEmpty) {
          await (_db.delete(_db.outboxRows)
                ..where((row) => row.key.isIn(plan.outboxDelete!)))
              .go();
        }
        for (final entry in plan.outboxPut ?? const <OutboxEntry>[]) {
          await _db.into(_db.outboxRows).insertOnConflictUpdate(
                OutboxRowsCompanion.insert(
                  key: entry.key,
                  token: entry.token,
                  entity: entry.entity.name,
                  entityId: entry.entityId,
                  baseVersion: Value(entry.baseVersion),
                  json: jsonEncode(entry.toJson()),
                  queuedAt: entry.queuedAt,
                ),
              );
        }
      }
      if (plan.metaPut != null) {
        for (final entry in plan.metaPut!) {
          await _db.into(_db.metaRows).insertOnConflictUpdate(
                MetaRowsCompanion.insert(
                  key: entry.key,
                  value: Value(
                      entry.value == null ? null : jsonEncode(entry.value)),
                ),
              );
        }
      }
    });
  }
}

/// Recursively replace lone surrogates in a decoded JSON value.
Map<String, Object?> sanitizeDeep(Map<String, Object?> input) {
  Object? convert(Object? value) {
    if (value is String) return wellFormedText(value);
    if (value is List) return [for (final entry in value) convert(entry)];
    if (value is Map) {
      return {
        for (final entry in value.entries)
          convert(entry.key).toString(): convert(entry.value)
      };
    }
    return value;
  }

  return convert(input) as Map<String, Object?>;
}
