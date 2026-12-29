/// Optimistic, offline-first application store — a Dart port of the web
/// client's `KernoteStore`.
///
/// In-memory lists hold the current state. Every local action updates them
/// synchronously and writes the entity plus a coalesced outbox mutation
/// atomically to SQLite before any network request. The sync service later
/// pushes the outbox and feeds the server response back through `applySync`.
library;

import 'package:flutter/foundation.dart';

import '../db/kernote_db.dart';
import '../db/outbox_entry.dart';
import '../models/enums.dart';
import '../models/item.dart';
import '../models/notification.dart';
import '../models/rule.dart';
import '../models/settings.dart';
import '../models/sync.dart';
import '../util/time.dart';
import 'item_utils.dart';

const syncEntityItem = SyncEntity.item;
const syncEntityRule = SyncEntity.rule;
const syncEntityNotification = SyncEntity.notification;
const syncEntitySettings = SyncEntity.settings;
const settingsEntityId = 'settings';

String entityKey(SyncEntity entity, String id) => '${entity.name}:$id';

class KernoteStore extends ChangeNotifier {
  KernoteStore({required KernoteDb db}) : _db = db;

  final KernoteDb _db;

  List<Item> _items = [];
  List<Rule> _rules = [];
  List<Notification> _notifications = [];
  List<OutboxEntry> _outbox = [];
  int _cursor = 0;
  String? _lastSyncedAt;
  UserSettings? _settings;

  bool _ready = false;
  bool _persistenceAvailable = false;

  /// Incremented only for local outbox changes, to debounce sync pushes.
  int _outboxRevision = 0;

  bool get ready => _ready;
  bool get persistenceAvailable => _persistenceAvailable;
  int get outboxRevision => _outboxRevision;
  int get cursor => _cursor;
  String? get lastSyncedAt => _lastSyncedAt;
  UserSettings? get settings => _settings;

  /// Non-deleted items (archived items are included; views filter them).
  List<Item> get items => [
        for (final item in _items)
          if (!item.isDeleted) item
      ];

  /// Most recently updated color per lowercase label name.
  Map<String, LabelColor> get labelColors {
    final colors = <String, LabelColor>{};
    final sorted = [...items]..sort((a, b) {
        final byUpdated = a.updatedAt.compareTo(b.updatedAt);
        return byUpdated != 0 ? byUpdated : a.id.compareTo(b.id);
      });
    for (final item in sorted) {
      for (final label in item.labels) {
        final key = label.toLowerCase();
        final color = item.labelColors[key];
        if (color != null) colors[key] = color;
      }
    }
    return colors;
  }

  /// Non-deleted rules in creation order.
  List<Rule> get rules {
    final result = [
      for (final rule in _rules)
        if (!rule.isDeleted) rule
    ]..sort((a, b) {
        final byCreated = a.createdAt.compareTo(b.createdAt);
        return byCreated != 0 ? byCreated : a.id.compareTo(b.id);
      });
    return result;
  }

  /// Non-deleted notifications, newest first.
  List<Notification> get notifications {
    final result = [
      for (final notification in _notifications)
        if (!notification.isDeleted) notification
    ]..sort((a, b) {
        final byCreated = b.createdAt.compareTo(a.createdAt);
        return byCreated != 0 ? byCreated : b.id.compareTo(a.id);
      });
    return result;
  }

  int get unreadNotifications => notifications.where((n) => !n.isRead).length;

  int get outboxCount => _outbox.length;

  Future<void> init() async {
    try {
      final loaded = await _db.loadAll();
      _persistenceAvailable = _db.available;
      _items = loaded.items;
      _rules = loaded.rules;
      _notifications = loaded.notifications;
      _outbox = [...loaded.outbox]
        ..sort((a, b) => a.queuedAt.compareTo(b.queuedAt));
      _cursor = loaded.cursor;
      _lastSyncedAt = loaded.lastSyncedAt;
      _settings = loaded.settings;
      if (_outbox.isNotEmpty) _outboxRevision = 1;
    } catch (error) {
      debugPrint(
          'Kernote: could not hydrate local state; starting empty. $error');
      _persistenceAvailable = false;
    } finally {
      _ready = true;
      notifyListeners();
    }
  }

  // -------------------------------------------------------------------------
  // Read helpers
  // -------------------------------------------------------------------------

  Item? itemById(String id) {
    for (final item in _items) {
      if (item.id == id && !item.isDeleted) return item;
    }
    return null;
  }

  Rule? ruleById(String id) {
    for (final rule in _rules) {
      if (rule.id == id && !rule.isDeleted) return rule;
    }
    return null;
  }

  /// Pending mutations ordered by local enqueue time.
  List<OutboxEntry> outboxSnapshot() =>
      [..._outbox]..sort((a, b) => a.queuedAt.compareTo(b.queuedAt));

  // -------------------------------------------------------------------------
  // Item actions
  // -------------------------------------------------------------------------

  String? createItem(ItemWrite write) {
    final normalized = normalizeItemWrite(write);
    if (!itemWriteHasContent(normalized)) return null;
    final id = newId();
    final now = nowIso();
    final item = optimisticItemFromWrite(id, normalized, null, now);
    final entry = _makeEntry(syncEntityItem, id, null,
        UpsertItemMutation(id: id, baseVersion: null, item: normalized));
    final nextItems = [..._items, item];
    final nextOutbox = _outboxWith([entry]);
    _persist(PersistPlan(itemsPut: [item], outboxPut: [entry]));
    _items = nextItems;
    _setLocalOutbox(nextOutbox);
    return id;
  }

  Item? replaceItem(String id, ItemWrite write) {
    final existing = itemById(id);
    if (existing == null) return null;
    final normalized = normalizeItemWrite(write);
    if (!itemWriteHasContent(normalized)) return null;
    final now = nowIso();
    final updated = optimisticItemFromWrite(id, normalized, existing, now);
    final key = entityKey(syncEntityItem, id);
    final pending = _findOutbox(key);
    final baseVersion = pending != null
        ? pending.baseVersion
        : existing.version > 0
            ? existing.version
            : null;
    final entry = _makeEntry(
      syncEntityItem,
      id,
      baseVersion,
      UpsertItemMutation(id: id, baseVersion: baseVersion, item: normalized),
      pending,
    );
    final nextOutbox = _outboxWith([entry]);
    _persist(PersistPlan(itemsPut: [updated], outboxPut: [entry]));
    _items = [
      for (final item in _items)
        if (item.id == id) updated else item
    ];
    _setLocalOutbox(nextOutbox);
    return updated;
  }

  void deleteItem(String id) {
    final existing = itemById(id);
    if (existing == null) return;
    final key = entityKey(syncEntityItem, id);
    final pending = _findOutbox(key);
    final baseVersion = pending != null
        ? pending.baseVersion
        : existing.version > 0
            ? existing.version
            : null;

    final now = nowIso();
    final tombstone = existing.copyWith(updatedAt: now, deletedAt: now);
    // Always queue a delete, even when baseVersion is null. The server treats
    // a null base as an idempotent delete, which covers a create that reached
    // the server but whose response was lost before the user deleted the item.
    final entry = _makeEntry(
      syncEntityItem,
      id,
      baseVersion,
      DeleteItemMutation(id: id, baseVersion: baseVersion),
      pending,
    );
    final nextOutbox = _outboxWith([entry]);
    _persist(PersistPlan(itemsPut: [tombstone], outboxPut: [entry]));
    _items = [
      for (final item in _items)
        if (item.id == id) tombstone else item
    ];
    _setLocalOutbox(nextOutbox);
  }

  void toggleDone(String id) {
    final item = itemById(id);
    if (item == null) return;
    final write = writeFromItem(item);
    replaceItem(
        id,
        ItemWrite(
          title: write.title,
          body: write.body,
          status: item.status == ItemStatus.done
              ? ItemStatus.todo
              : ItemStatus.done,
          pinned: write.pinned,
          archived: write.archived,
          labels: write.labels,
          labelColors: write.labelColors,
          checklist: write.checklist,
          dueAt: write.dueAt,
          remindAt: write.remindAt,
          remindWeekdays: write.remindWeekdays,
          remindUtcOffsetMinutes: write.remindUtcOffsetMinutes,
          recurrence: write.recurrence,
        ));
  }

  void togglePin(String id) {
    final item = itemById(id);
    if (item == null) return;
    final write = writeFromItem(item);
    replaceItem(id, _withWriteFlags(write, pinned: !item.pinned));
  }

  void setArchived(String id, bool archived) {
    final item = itemById(id);
    if (item == null) return;
    final write = writeFromItem(item);
    replaceItem(id, _withWriteFlags(write, archived: archived));
  }

  void toggleChecklistEntry(String id, String entryId) {
    final item = itemById(id);
    if (item == null) return;
    final write = writeFromItem(item);
    replaceItem(
        id,
        _withWriteFlags(write, checklist: [
          for (final entry in write.checklist)
            entry.id == entryId ? entry.copyWith(done: !entry.done) : entry
        ]));
  }

  /// Apply a label color to every local item carrying that label. Passing null
  /// clears the color from those items.
  void applyLabelColor(String label, LabelColor? color) {
    final key = label.toLowerCase();
    for (final item in [...items]) {
      final hasLabel =
          item.labels.any((existing) => existing.toLowerCase() == key);
      if (!hasLabel) continue;
      final current = item.labelColors[key];
      if (current == color) continue;
      final write = writeFromItem(item);
      final colors = {...write.labelColors};
      if (color != null) {
        colors[key] = color;
      } else {
        colors.remove(key);
      }
      replaceItem(item.id, _withWriteFlags(write, labelColors: colors));
    }
  }

  ItemWrite _withWriteFlags(
    ItemWrite base, {
    bool? pinned,
    bool? archived,
    List<ChecklistEntry>? checklist,
    Map<String, LabelColor>? labelColors,
  }) =>
      ItemWrite(
        title: base.title,
        body: base.body,
        status: base.status,
        pinned: pinned ?? base.pinned,
        archived: archived ?? base.archived,
        labels: base.labels,
        labelColors: labelColors ?? base.labelColors,
        checklist: checklist ?? base.checklist,
        dueAt: base.dueAt,
        remindAt: base.remindAt,
        remindWeekdays: base.remindWeekdays,
        remindUtcOffsetMinutes: base.remindUtcOffsetMinutes,
        recurrence: base.recurrence,
      );

  // -------------------------------------------------------------------------
  // Rule actions
  // -------------------------------------------------------------------------

  String? createRule(RuleWrite write) {
    final normalized = normalizeRuleWrite(write);
    if (normalized.name.isEmpty) return null;
    final id = newId();
    final now = nowIso();
    final rule = optimisticRuleFromWrite(id, normalized, null, now);
    final entry = _makeEntry(syncEntityRule, id, null,
        UpsertRuleMutation(id: id, baseVersion: null, rule: normalized));
    final nextOutbox = _outboxWith([entry]);
    _persist(PersistPlan(rulesPut: [rule], outboxPut: [entry]));
    _rules = [..._rules, rule];
    _setLocalOutbox(nextOutbox);
    return id;
  }

  Rule? updateRule(String id, RuleWrite write) {
    final existing = ruleById(id);
    if (existing == null) return null;
    final normalized = normalizeRuleWrite(write);
    if (normalized.name.isEmpty) return null;
    final now = nowIso();
    final updated = optimisticRuleFromWrite(id, normalized, existing, now);
    final key = entityKey(syncEntityRule, id);
    final pending = _findOutbox(key);
    final baseVersion = pending != null
        ? pending.baseVersion
        : existing.version > 0
            ? existing.version
            : null;
    final entry = _makeEntry(
      syncEntityRule,
      id,
      baseVersion,
      UpsertRuleMutation(id: id, baseVersion: baseVersion, rule: normalized),
      pending,
    );
    final nextOutbox = _outboxWith([entry]);
    _persist(PersistPlan(rulesPut: [updated], outboxPut: [entry]));
    _rules = [
      for (final rule in _rules)
        if (rule.id == id) updated else rule
    ];
    _setLocalOutbox(nextOutbox);
    return updated;
  }

  void toggleRuleEnabled(String id) {
    final rule = ruleById(id);
    if (rule == null) return;
    final write = writeFromRule(rule);
    updateRule(
        id,
        RuleWrite(
            name: write.name, enabled: !rule.enabled, config: write.config));
  }

  void deleteRule(String id) {
    final existing = ruleById(id);
    if (existing == null) return;
    final key = entityKey(syncEntityRule, id);
    final pending = _findOutbox(key);
    final baseVersion = pending != null
        ? pending.baseVersion
        : existing.version > 0
            ? existing.version
            : null;

    final now = nowIso();
    final tombstone = Rule(
      id: existing.id,
      name: existing.name,
      enabled: existing.enabled,
      config: existing.config,
      version: existing.version,
      createdAt: existing.createdAt,
      updatedAt: now,
      deletedAt: now,
    );
    final entry = _makeEntry(
      syncEntityRule,
      id,
      baseVersion,
      DeleteRuleMutation(id: id, baseVersion: baseVersion),
      pending,
    );
    final nextOutbox = _outboxWith([entry]);
    _persist(PersistPlan(rulesPut: [tombstone], outboxPut: [entry]));
    _rules = [
      for (final rule in _rules)
        if (rule.id == id) tombstone else rule
    ];
    _setLocalOutbox(nextOutbox);
  }

  // -------------------------------------------------------------------------
  // Notification actions
  // -------------------------------------------------------------------------

  void setNotificationRead(String id, bool read) {
    Notification? existing;
    for (final notification in _notifications) {
      if (notification.id == id && !notification.isDeleted) {
        existing = notification;
        break;
      }
    }
    if (existing == null) return;
    if ((read && existing.isRead) || (!read && !existing.isRead)) return;
    final now = nowIso();
    final updated =
        existing.copyWith(readAt: read ? now : null, clearReadAt: !read);
    final key = entityKey(syncEntityNotification, id);
    final pending = _findOutbox(key);
    final entry = _makeEntry(
      syncEntityNotification,
      id,
      null,
      MarkNotificationReadMutation(id: id, read: read),
      pending,
    );
    final nextOutbox = _outboxWith([entry]);
    _persist(PersistPlan(notificationsPut: [updated], outboxPut: [entry]));
    _notifications = [
      for (final notification in _notifications)
        if (notification.id == id) updated else notification
    ];
    _setLocalOutbox(nextOutbox);
  }

  void markAllNotificationsRead() {
    for (final notification in notifications) {
      if (!notification.isRead) setNotificationRead(notification.id, true);
    }
  }

  // -------------------------------------------------------------------------
  // Account settings
  // -------------------------------------------------------------------------

  /// Update appearance settings locally and queue one coalesced account sync.
  void setSettings(ThemePreference theme, AccentColor accent) {
    final current = _settings;
    if (current != null && current.theme == theme && current.accent == accent) {
      return;
    }
    final key = entityKey(syncEntitySettings, settingsEntityId);
    final pending = _findOutbox(key);
    final baseVersion = pending != null
        ? pending.baseVersion
        : current != null && current.version > 0
            ? current.version
            : null;
    final now = nowIso();
    final settings = UserSettings(
      theme: theme,
      accent: accent,
      version: current?.version ?? 0,
      updatedAt: now,
    );
    final entry = _makeEntry(
      syncEntitySettings,
      settingsEntityId,
      baseVersion,
      UpsertSettingsMutation(
        baseVersion: baseVersion,
        settings: UserSettingsWrite(theme: theme, accent: accent),
      ),
      pending,
    );
    final nextOutbox = _outboxWith([entry]);
    _persist(PersistPlan(
      metaPut: [MetaEntry('settings', settings.toJson())],
      outboxPut: [entry],
    ));
    _settings = settings;
    _setLocalOutbox(nextOutbox);
  }

  // -------------------------------------------------------------------------
  // Sync state transitions
  // -------------------------------------------------------------------------

  /// Ask the next sync to start from scratch (used when the server cursor is
  /// behind).
  Future<void> resetCursorForResync() async {
    _cursor = 0;
    await _persist(PersistPlan(metaPut: [const MetaEntry('cursor', 0)]));
    notifyListeners();
  }

  /// Transition from guest (local-only) mode into a freshly signed-in account.
  Future<void> adoptLocalDataForAccount({
    ThemePreference? theme,
    AccentColor? accent,
  }) async {
    var queue = DateTime.now().millisecondsSinceEpoch;
    for (final existing in _outbox) {
      if (existing.queuedAt + 1 > queue) queue = existing.queuedAt + 1;
    }

    final items = [
      for (final item in _items)
        if (!item.isDeleted)
          Item(
            id: item.id,
            kind: item.kind,
            title: item.title,
            body: item.body,
            status: item.status,
            pinned: item.pinned,
            archived: item.archived,
            labels: item.labels,
            labelColors: item.labelColors,
            checklist: item.checklist,
            dueAt: item.dueAt,
            remindAt: item.remindAt,
            remindWeekdays: item.remindWeekdays,
            remindUtcOffsetMinutes: item.remindUtcOffsetMinutes,
            recurrence: item.recurrence,
            version: 0,
            createdAt: item.createdAt,
            updatedAt: item.updatedAt,
          )
    ];
    final rules = [
      for (final rule in _rules)
        if (!rule.isDeleted)
          Rule(
            id: rule.id,
            name: rule.name,
            enabled: rule.enabled,
            config: rule.config,
            version: 0,
            createdAt: rule.createdAt,
            updatedAt: rule.updatedAt,
          )
    ];
    final deletedItemIds = [
      for (final item in _items)
        if (item.isDeleted) item.id
    ];
    final deletedRuleIds = [
      for (final rule in _rules)
        if (rule.isDeleted) rule.id
    ];
    final now = nowIso();
    final existingSettings = _settings;
    UserSettings? settings;
    if (existingSettings != null) {
      settings = UserSettings(
        theme: existingSettings.theme,
        accent: existingSettings.accent,
        version: 0,
        updatedAt: now,
      );
    } else if (theme != null && accent != null) {
      settings = UserSettings(
          theme: theme, accent: accent, version: 0, updatedAt: now);
    }

    final nextOutbox = <String, OutboxEntry>{};
    for (final item in items) {
      final write = normalizeItemWrite(writeFromItem(item));
      final key = entityKey(syncEntityItem, item.id);
      nextOutbox[key] = OutboxEntry(
        key: key,
        token: newId(),
        entity: syncEntityItem,
        entityId: item.id,
        baseVersion: null,
        mutation:
            UpsertItemMutation(id: item.id, baseVersion: null, item: write),
        queuedAt: queue++,
      );
    }
    for (final rule in rules) {
      final write = normalizeRuleWrite(writeFromRule(rule));
      final key = entityKey(syncEntityRule, rule.id);
      nextOutbox[key] = OutboxEntry(
        key: key,
        token: newId(),
        entity: syncEntityRule,
        entityId: rule.id,
        baseVersion: null,
        mutation:
            UpsertRuleMutation(id: rule.id, baseVersion: null, rule: write),
        queuedAt: queue++,
      );
    }
    if (settings != null) {
      final key = entityKey(syncEntitySettings, settingsEntityId);
      nextOutbox[key] = OutboxEntry(
        key: key,
        token: newId(),
        entity: syncEntitySettings,
        entityId: settingsEntityId,
        baseVersion: null,
        mutation: UpsertSettingsMutation(
          baseVersion: null,
          settings:
              UserSettingsWrite(theme: settings.theme, accent: settings.accent),
        ),
        queuedAt: queue++,
      );
    }

    final notificationIds = [
      for (final notification in _notifications) notification.id
    ];
    final outboxDelete = [
      for (final entry in _outbox)
        if (!nextOutbox.containsKey(entry.key)) entry.key
    ];
    final nextOutboxArray = nextOutbox.values.toList()
      ..sort((a, b) => a.queuedAt.compareTo(b.queuedAt));

    final metaPut = <MetaEntry>[
      const MetaEntry('cursor', 0),
      const MetaEntry('last_synced_at', null),
      if (settings != null) MetaEntry('settings', settings.toJson()),
    ];

    final writeFuture = _persist(PersistPlan(
      itemsPut: items,
      itemsDelete: deletedItemIds,
      rulesPut: rules,
      rulesDelete: deletedRuleIds,
      notificationsDelete: notificationIds,
      outboxPut: nextOutboxArray,
      outboxDelete: outboxDelete,
      metaPut: metaPut,
    ));

    _items = items;
    _rules = rules;
    _notifications = [];
    _settings = settings;
    _outbox = nextOutboxArray;
    _cursor = 0;
    _lastSyncedAt = null;
    _outboxRevision++;
    notifyListeners();
    await writeFuture;
  }

  /// Clear cached account data after sign-out; starts with a clean guest store.
  Future<void> resetForAnonymous() async {
    final plan = PersistPlan(
      itemsDelete: [for (final item in _items) item.id],
      rulesDelete: [for (final rule in _rules) rule.id],
      notificationsDelete: [
        for (final notification in _notifications) notification.id
      ],
      outboxDelete: [for (final entry in _outbox) entry.key],
      metaPut: const [
        MetaEntry('cursor', 0),
        MetaEntry('last_synced_at', null),
        MetaEntry('settings', null),
      ],
    );
    final writeFuture = _persist(plan);
    _items = [];
    _rules = [];
    _notifications = [];
    _settings = null;
    _outbox = [];
    _cursor = 0;
    _lastSyncedAt = null;
    notifyListeners();
    await writeFuture;
  }

  /// Apply a server sync response and resolve the pushed outbox snapshot.
  Future<void> applySync(
      SyncResponse response, List<OutboxEntry> pushed) async {
    final oldItems = {for (final item in _items) item.id: item};
    final oldRules = {for (final rule in _rules) rule.id: rule};
    final oldNotifications = {for (final n in _notifications) n.id: n};
    final oldOutbox = {for (final entry in _outbox) entry.key: entry};
    final oldSettings = _settings;

    final items = Map<String, Item>.of(oldItems);
    final rules = Map<String, Rule>.of(oldRules);
    final notifications = Map<String, Notification>.of(oldNotifications);
    final outbox = Map<String, OutboxEntry>.of(oldOutbox);
    var settings = oldSettings;
    var queueClock = DateTime.now().millisecondsSinceEpoch;
    for (final entry in oldOutbox.values) {
      if (entry.queuedAt + 1 > queueClock) queueClock = entry.queuedAt + 1;
    }

    // 1. Resolve push results against the current (possibly newer) outbox.
    final orderedResults = [...response.results]
      ..sort((a, b) => a.mutationIndex.compareTo(b.mutationIndex));
    for (final result in orderedResults) {
      final pushedEntry =
          result.mutationIndex >= 0 && pushed.length > result.mutationIndex
              ? pushed[result.mutationIndex]
              : null;
      if (pushedEntry == null) continue;
      final current = outbox[pushedEntry.key];

      if (result.outcome == SyncOutcome.applied) {
        if (current == null) {
          // The entity was hard-deleted locally while its create was in flight.
          // Compensate by queueing a delete against the version just created.
          final version = result.version;
          if (pushedEntry.mutation is UpsertItemMutation && version != null) {
            final entry = OutboxEntry(
              key: pushedEntry.key,
              token: newId(),
              entity: syncEntityItem,
              entityId: result.id,
              baseVersion: version,
              mutation: DeleteItemMutation(id: result.id, baseVersion: version),
              queuedAt: queueClock++,
            );
            outbox[pushedEntry.key] = entry;
          } else if (pushedEntry.mutation is UpsertRuleMutation &&
              version != null) {
            final entry = OutboxEntry(
              key: pushedEntry.key,
              token: newId(),
              entity: syncEntityRule,
              entityId: result.id,
              baseVersion: version,
              mutation: DeleteRuleMutation(id: result.id, baseVersion: version),
              queuedAt: queueClock++,
            );
            outbox[pushedEntry.key] = entry;
          }
        } else if (current.token == pushedEntry.token) {
          outbox.remove(pushedEntry.key);
        } else {
          // A newer local edit was queued while this push was in flight. Keep
          // the newer optimistic state but rebase it on the version just applied.
          final baseVersion = result.version ?? current.baseVersion;
          outbox[pushedEntry.key] = current.withBaseVersion(baseVersion);
        }
      } else if (result.entity == syncEntityNotification ||
          current == null ||
          current.token == pushedEntry.token) {
        // Conflicts and rejections are server-wins unless a newer local edit
        // was queued while this push was in flight.
        outbox.remove(pushedEntry.key);
      } else {
        // A newer local edit was queued while this push was in flight.
        // Preserve it and rebase it onto the authoritative server version.
        final authoritativeVersion = _authoritativeVersionFor(result, response);
        if (authoritativeVersion != null) {
          outbox[pushedEntry.key] =
              current.withBaseVersion(authoritativeVersion);
        } else {
          outbox[pushedEntry.key] = current.withBaseVersion(null);
        }
      }
    }

    // 2. Apply authoritative entities unless a newer local mutation is pending.
    final serverItemIds = {for (final item in response.items) item.id};
    final serverRuleIds = {for (final rule in response.rules) rule.id};
    final serverNotificationIds = {
      for (final n in response.notifications) n.id
    };

    for (final item in response.items) {
      if (outbox.containsKey(entityKey(syncEntityItem, item.id))) continue;
      items[item.id] = item;
    }
    for (final rule in response.rules) {
      if (outbox.containsKey(entityKey(syncEntityRule, rule.id))) continue;
      rules[rule.id] = rule;
    }
    for (final notification in response.notifications) {
      if (outbox
          .containsKey(entityKey(syncEntityNotification, notification.id))) {
        continue;
      }
      notifications[notification.id] = notification;
    }
    if (response.settings != null &&
        !outbox.containsKey(entityKey(syncEntitySettings, settingsEntityId))) {
      settings = response.settings;
    }

    // 3. Conflicts/rejections that have no server entity mean the entity does
    // not exist on the server (for example after a server database reset).
    for (final result in orderedResults) {
      if (result.outcome == SyncOutcome.applied) continue;
      if (outbox.containsKey(entityKey(result.entity, result.id))) continue;
      if (result.entity == syncEntityItem &&
          !serverItemIds.contains(result.id)) {
        items.remove(result.id);
      } else if (result.entity == syncEntityRule &&
          !serverRuleIds.contains(result.id)) {
        rules.remove(result.id);
      } else if (result.entity == syncEntityNotification &&
          !serverNotificationIds.contains(result.id)) {
        notifications.remove(result.id);
      } else if (result.entity == syncEntitySettings &&
          response.settings == null) {
        settings = null;
      }
    }

    // 4. Build a minimal persistence plan.
    final metaPut = <MetaEntry>[
      MetaEntry('cursor', response.cursor),
      MetaEntry('last_synced_at', response.serverTime),
    ];
    if (!identical(oldSettings, settings)) {
      metaPut.add(MetaEntry('settings', settings?.toJson()));
    }
    final plan = PersistPlan(
      metaPut: metaPut,
      itemsPut: [
        for (final entry in items.entries)
          if (!identical(oldItems[entry.key], entry.value)) entry.value
      ],
      itemsDelete: [
        for (final id in oldItems.keys)
          if (!items.containsKey(id)) id
      ],
      rulesPut: [
        for (final entry in rules.entries)
          if (!identical(oldRules[entry.key], entry.value)) entry.value
      ],
      rulesDelete: [
        for (final id in oldRules.keys)
          if (!rules.containsKey(id)) id
      ],
      notificationsPut: [
        for (final entry in notifications.entries)
          if (!identical(oldNotifications[entry.key], entry.value)) entry.value
      ],
      notificationsDelete: [
        for (final id in oldNotifications.keys)
          if (!notifications.containsKey(id)) id
      ],
      outboxPut: [
        for (final entry in outbox.entries)
          if (!identical(oldOutbox[entry.key], entry.value)) entry.value
      ],
      outboxDelete: [
        for (final key in oldOutbox.keys)
          if (!outbox.containsKey(key)) key
      ],
    );
    final nextOutbox = outbox.values.toList()
      ..sort((a, b) => a.queuedAt.compareTo(b.queuedAt));
    final writeFuture = _persist(plan);

    // 5. Update in-memory state immediately.
    _items = items.values.toList();
    _rules = rules.values.toList();
    _notifications = notifications.values.toList();
    _settings = settings;
    _outbox = nextOutbox;
    _cursor = response.cursor;
    _lastSyncedAt = response.serverTime;
    notifyListeners();

    await writeFuture;
  }

  int? _authoritativeVersionFor(SyncResult result, SyncResponse response) {
    if (result.version != null && result.version! > 0) return result.version;
    switch (result.entity) {
      case syncEntityItem:
        for (final item in response.items) {
          if (item.id == result.id) return item.version;
        }
        return null;
      case syncEntityRule:
        for (final rule in response.rules) {
          if (rule.id == result.id) return rule.version;
        }
        return null;
      case syncEntitySettings:
        return response.settings?.version;
      case syncEntityNotification:
        return null;
    }
  }

  // -------------------------------------------------------------------------
  // Internal outbox + persistence helpers
  // -------------------------------------------------------------------------

  OutboxEntry? _findOutbox(String key) {
    for (final entry in _outbox) {
      if (entry.key == key) return entry;
    }
    return null;
  }

  OutboxEntry _makeEntry(
    SyncEntity entity,
    String entityId,
    int? baseVersion,
    SyncMutation mutation, [
    OutboxEntry? existing,
  ]) {
    int queuedAt;
    if (existing != null) {
      queuedAt = existing.queuedAt;
    } else {
      var newest = 0;
      for (final entry in _outbox) {
        if (entry.queuedAt > newest) newest = entry.queuedAt;
      }
      final now = DateTime.now().millisecondsSinceEpoch;
      queuedAt = now > newest + 1 ? now : newest + 1;
    }
    return OutboxEntry(
      key: entityKey(entity, entityId),
      token: newId(),
      entity: entity,
      entityId: entityId,
      baseVersion: baseVersion,
      mutation: mutation,
      queuedAt: queuedAt,
    );
  }

  List<OutboxEntry> _outboxWith(List<OutboxEntry> newEntries) {
    final map = {for (final entry in _outbox) entry.key: entry};
    for (final entry in newEntries) {
      map[entry.key] = entry;
    }
    final result = map.values.toList()
      ..sort((a, b) => a.queuedAt.compareTo(b.queuedAt));
    return result;
  }

  void _setLocalOutbox(List<OutboxEntry> next) {
    _outbox = next;
    _outboxRevision++;
    notifyListeners();
  }

  Future<void> _persist(PersistPlan plan) async {
    try {
      await _db.write(plan);
    } catch (error) {
      debugPrint('Kernote: SQLite write failed. $error');
    }
  }
}
