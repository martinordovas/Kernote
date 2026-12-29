/// Port of the web client's `kernote-store.spec.ts` core scenarios: offline
/// queue semantics, optimistic actions, and sync result resolution.
library;

import 'package:flutter_test/flutter_test.dart';
import 'package:kernote_mobile/core/db/kernote_db.dart';
import 'package:kernote_mobile/core/models/enums.dart';
import 'package:kernote_mobile/core/models/item.dart';
import 'package:kernote_mobile/core/models/notification.dart';
import 'package:kernote_mobile/core/models/rule.dart';
import 'package:kernote_mobile/core/models/settings.dart';
import 'package:kernote_mobile/core/models/sync.dart';
import 'package:kernote_mobile/core/store/kernote_store.dart';

const serverTime = '2026-12-16T10:00:00.000Z';

SyncResponse syncResponse({
  int cursor = 1,
  List<Item> items = const [],
  List<Rule> rules = const [],
  List<Notification> notifications = const [],
  UserSettings? settings,
  List<SyncResult> results = const [],
}) =>
    SyncResponse(
      cursor: cursor,
      serverTime: serverTime,
      items: items,
      rules: rules,
      notifications: notifications,
      settings: settings,
      results: results,
    );

Item baseItem({
  String id = '11111111-1111-4111-8111-111111111111',
  String? body,
  String? title,
  int version = 1,
}) =>
    Item(
      id: id,
      title: title,
      body: body,
      status: ItemStatus.note,
      version: version,
      createdAt: serverTime,
      updatedAt: serverTime,
    );

const ruleWrite = RuleWrite(
  name: 'Pin urgent',
  enabled: true,
  config: RuleConfig(
    trigger: LabelAddedTrigger(label: 'urgent'),
    action: PinAction(),
  ),
);

SyncResult appliedResult({
  required int mutationIndex,
  String entity = 'item',
  required String id,
  required int version,
}) =>
    SyncResult(
      mutationIndex: mutationIndex,
      entity: SyncEntity.parse(entity),
      id: id,
      outcome: SyncOutcome.applied,
      version: version,
    );

void main() {
  late KernoteDb db;
  late KernoteStore store;

  setUp(() async {
    db = KernoteDb.inMemory();
    store = KernoteStore(db: db);
    await store.init();
  });

  tearDown(() async {
    await db.drain();
    await db.close();
  });

  group('offline queue', () {
    test('creates optimistically and coalesces edits into one pending mutation',
        () {
      final id = store.createItem(const ItemWrite(body: 'hello'))!;
      expect(id, isNotEmpty);
      expect(store.items, hasLength(1));
      expect(store.items.single.version, 0);
      expect(store.outboxCount, 1);

      store.replaceItem(id, const ItemWrite(body: 'hello world'));
      expect(store.outboxCount, 1);
      final entry = store.outboxSnapshot().single;
      expect(entry.baseVersion, isNull);
      final mutation = entry.mutation as UpsertItemMutation;
      expect(mutation.item.body, 'hello world');
      expect(store.items.single.body, 'hello world');
      expect(store.items.single.version, 0);
    });

    test('rejects notes without content', () {
      expect(store.createItem(const ItemWrite()), isNull);
      expect(store.createItem(const ItemWrite(body: '   ')), isNull);
      expect(store.outboxCount, 0);
    });

    test('queues an idempotent delete for a never-synced item', () {
      final id = store.createItem(const ItemWrite(body: 'ephemeral'))!;
      store.deleteItem(id);
      expect(store.items, isEmpty);
      expect(store.outboxCount, 1);
      final entry = store.outboxSnapshot().single;
      expect(entry.mutation, isA<DeleteItemMutation>());
      expect((entry.mutation as DeleteItemMutation).baseVersion, isNull);
    });

    test('soft-deletes synced items using the server base version', () async {
      final id = store.createItem(const ItemWrite(body: 'note'))!;
      final pushed = store.outboxSnapshot();
      await store.applySync(
        syncResponse(
          cursor: 1,
          items: [baseItem(id: id, body: 'note')],
          results: [appliedResult(mutationIndex: 0, id: id, version: 1)],
        ),
        pushed,
      );
      expect(store.items.single.version, 1);
      store.deleteItem(id);
      final entry = store.outboxSnapshot().single;
      expect((entry.mutation as DeleteItemMutation).baseVersion, 1);
    });

    test('coalesces rule create/update/delete and applies rule tombstones',
        () async {
      final id = store.createRule(ruleWrite)!;
      store.updateRule(
          id,
          const RuleWrite(
            name: 'Pin urgent v2',
            enabled: false,
            config: RuleConfig(
                trigger: LabelAddedTrigger(label: 'urgent'),
                action: PinAction()),
          ));
      store.toggleRuleEnabled(id);
      expect(store.outboxCount, 1);
      final entry = store.outboxSnapshot().single;
      final mutation = entry.mutation as UpsertRuleMutation;
      expect(mutation.baseVersion, isNull);
      expect(mutation.rule.name, 'Pin urgent v2');
      expect(mutation.rule.enabled, isTrue);

      final serverRule = Rule(
        id: id,
        name: 'Pin urgent v2',
        enabled: true,
        config: mutation.rule.config,
        version: 1,
        createdAt: serverTime,
        updatedAt: serverTime,
      );
      await store.applySync(
        syncResponse(
          cursor: 3,
          rules: [serverRule],
          results: [
            SyncResult(
              mutationIndex: 0,
              entity: SyncEntity.rule,
              id: id,
              outcome: SyncOutcome.applied,
              version: 1,
            ),
          ],
        ),
        [entry],
      );
      expect(store.outboxCount, 0);
      expect(store.rules.single.version, 1);

      store.deleteRule(id);
      expect(store.rules, isEmpty);
      final delete =
          store.outboxSnapshot().single.mutation as DeleteRuleMutation;
      expect(delete.baseVersion, 1);
    });
  });

  group('applySync', () {
    test(
        'applies an acknowledged push, advances the cursor, and tracks version',
        () async {
      final id = store.createItem(const ItemWrite(body: 'hello'))!;
      final pushed = store.outboxSnapshot();
      final serverItem = baseItem(id: id, body: 'hello');
      await store.applySync(
        syncResponse(
          cursor: 5,
          items: [serverItem],
          results: [appliedResult(mutationIndex: 0, id: id, version: 1)],
        ),
        pushed,
      );
      expect(store.outboxCount, 0);
      expect(store.cursor, 5);
      expect(store.lastSyncedAt, serverTime);
      expect(store.items.single.version, 1);
    });

    test(
        'replaces optimistic state with the authoritative server item on conflict',
        () async {
      final id = store.createItem(const ItemWrite(body: 'mine'))!;
      final pushed = store.outboxSnapshot();
      final serverItem = baseItem(id: id, body: 'theirs', version: 2);
      await store.applySync(
        syncResponse(
          cursor: 2,
          items: [serverItem],
          results: [
            SyncResult(
              mutationIndex: 0,
              entity: SyncEntity.item,
              id: id,
              outcome: SyncOutcome.conflict,
              version: 2,
            ),
          ],
        ),
        pushed,
      );
      expect(store.outboxCount, 0);
      expect(store.items.single.body, 'theirs');
      expect(store.items.single.version, 2);
    });

    test(
        'rebases an edit queued while a push is in flight and keeps the optimistic value',
        () async {
      final id = store.createItem(const ItemWrite(body: 'first'))!;
      final pushed = store.outboxSnapshot();
      store.replaceItem(id, const ItemWrite(body: 'second'));
      final serverItem = baseItem(id: id, body: 'first');
      await store.applySync(
        syncResponse(
          cursor: 2,
          items: [serverItem],
          results: [appliedResult(mutationIndex: 0, id: id, version: 1)],
        ),
        pushed,
      );
      // Newer local edit wins; the entry is rebased on the applied version.
      expect(store.items.single.body, 'second');
      expect(store.outboxCount, 1);
      final mutation =
          store.outboxSnapshot().single.mutation as UpsertItemMutation;
      expect(mutation.baseVersion, 1);
    });

    test('keeps a newer local edit when an older in-flight push conflicts',
        () async {
      final id = store.createItem(const ItemWrite(body: 'first'))!;
      final pushed = store.outboxSnapshot();
      store.replaceItem(id, const ItemWrite(body: 'second'));
      final serverItem = baseItem(id: id, body: 'theirs', version: 4);
      await store.applySync(
        syncResponse(
          cursor: 2,
          items: [serverItem],
          results: [
            SyncResult(
              mutationIndex: 0,
              entity: SyncEntity.item,
              id: id,
              outcome: SyncOutcome.conflict,
              version: 4,
            ),
          ],
        ),
        pushed,
      );
      expect(store.items.single.body, 'second');
      final entry = store.outboxSnapshot().single;
      expect(entry.baseVersion, 4);
      expect((entry.mutation as UpsertItemMutation).baseVersion, 4);
    });

    test(
        'clears the base version of a newer local edit when the server has no entity',
        () async {
      final id = store.createItem(const ItemWrite(body: 'first'))!;
      final createPush = store.outboxSnapshot();
      await store.applySync(
        syncResponse(
          cursor: 1,
          items: [baseItem(id: id, body: 'first', version: 1)],
          results: [appliedResult(mutationIndex: 0, id: id, version: 1)],
        ),
        createPush,
      );

      store.replaceItem(id, const ItemWrite(body: 'second'));
      final pushed = store.outboxSnapshot();
      store.replaceItem(id, const ItemWrite(body: 'third'));
      final pending = store.outboxSnapshot().single;
      expect(pending.baseVersion, 1);
      expect((pending.mutation as UpsertItemMutation).baseVersion, 1);

      // Server was reset behind our cursor: conflict, no authoritative entity.
      await store.applySync(
        syncResponse(
          cursor: 2,
          results: [
            SyncResult(
              mutationIndex: 0,
              entity: SyncEntity.item,
              id: id,
              outcome: SyncOutcome.conflict,
              version: 0,
            ),
          ],
        ),
        pushed,
      );

      // The newer edit survives and is re-queued as a fresh create.
      expect(store.items.single.body, 'third');
      expect(store.outboxCount, 1);
      final rebased = store.outboxSnapshot().single;
      expect(rebased.baseVersion, isNull);
      expect((rebased.mutation as UpsertItemMutation).baseVersion, isNull);
    });

    test('deletes a brand-new item whose create is still in flight', () async {
      final id = store.createItem(const ItemWrite(body: 'ephemeral'))!;
      final pushed = store.outboxSnapshot();
      store.deleteItem(id);
      expect(store.items, isEmpty);
      expect(
          (store.outboxSnapshot().single.mutation as DeleteItemMutation)
              .baseVersion,
          isNull);

      await store.applySync(
        syncResponse(
          cursor: 2,
          items: [baseItem(id: id, body: 'ephemeral')],
          results: [appliedResult(mutationIndex: 0, id: id, version: 1)],
        ),
        pushed,
      );
      // The server item stays hidden and the pending delete is rebased on it.
      expect(store.items, isEmpty);
      expect(store.outboxCount, 1);
      expect(
          (store.outboxSnapshot().single.mutation as DeleteItemMutation)
              .baseVersion,
          1);
    });

    test('removes local entities that conflict but do not exist on the server',
        () async {
      final id = store.createItem(const ItemWrite(body: 'local only'))!;
      final pushed = store.outboxSnapshot();
      await store.applySync(
        syncResponse(
          cursor: 1,
          results: [
            SyncResult(
              mutationIndex: 0,
              entity: SyncEntity.item,
              id: id,
              outcome: SyncOutcome.conflict,
              version: 0,
            ),
          ],
        ),
        pushed,
      );
      expect(store.items, isEmpty);
      expect(store.outboxCount, 0);
    });
  });

  group('guest account transitions', () {
    test('adopts guest notes/rules into a fresh account and clears on logout',
        () async {
      final itemId = store
          .createItem(const ItemWrite(body: 'guest note', labels: ['home']))!;
      final ruleId = store.createRule(ruleWrite)!;
      await store.applySync(
        syncResponse(cursor: 9, notifications: [
          Notification(
              id: 'dddddddd-dddd-4ddd-8ddd-dddddddddddd',
              title: 'Old',
              createdAt: serverTime),
        ]),
        const [],
      );
      expect(store.cursor, 9);
      expect(store.unreadNotifications, 1);

      await store.adoptLocalDataForAccount();

      expect(store.cursor, 0);
      expect(store.lastSyncedAt, isNull);
      expect(store.notifications, isEmpty);
      expect(store.outboxCount, 2);
      final snapshot = store.outboxSnapshot();
      final itemEntry =
          snapshot.firstWhere((entry) => entry.entity == SyncEntity.item);
      final ruleEntry =
          snapshot.firstWhere((entry) => entry.entity == SyncEntity.rule);
      expect(itemEntry.entityId, itemId);
      expect((itemEntry.mutation as UpsertItemMutation).baseVersion, isNull);
      expect((ruleEntry.mutation as UpsertRuleMutation).baseVersion, isNull);
      expect(store.itemById(itemId)?.version, 0);
      expect(store.ruleById(ruleId)?.version, 0);

      await store.resetForAnonymous();
      expect(store.items, isEmpty);
      expect(store.rules, isEmpty);
      expect(store.notifications, isEmpty);
      expect(store.outboxCount, 0);
      expect(store.cursor, 0);
    });
  });

  group('notifications and settings', () {
    test(
        'marks notifications read/unread optimistically and syncs the mutation',
        () async {
      await store.applySync(
        syncResponse(cursor: 1, notifications: [
          Notification(
              id: 'cccccccc-cccc-4ccc-8ccc-cccccccccccc',
              title: 'Reminder',
              createdAt: serverTime),
        ]),
        const [],
      );
      const id = 'cccccccc-cccc-4ccc-8ccc-cccccccccccc';
      expect(store.unreadNotifications, 1);

      store.setNotificationRead(id, true);
      expect(store.unreadNotifications, 0);
      var entry = store.outboxSnapshot().single;
      expect((entry.mutation as MarkNotificationReadMutation).read, isTrue);

      store.setNotificationRead(id, false);
      expect(store.unreadNotifications, 1);
      entry = store.outboxSnapshot().single;
      expect((entry.mutation as MarkNotificationReadMutation).read, isFalse);
      expect(store.outboxCount, 1);
    });

    test('syncs account settings optimistically with strict base versions',
        () async {
      store.setSettings(ThemePreference.dark, AccentColor.violet);
      expect(store.settings?.theme, ThemePreference.dark);
      expect(store.outboxCount, 1);
      var entry = store.outboxSnapshot().single;
      expect(entry.entity, SyncEntity.settings);
      expect((entry.mutation as UpsertSettingsMutation).baseVersion, isNull);

      // Coalesced second edit keeps the null base version.
      store.setSettings(ThemePreference.dark, AccentColor.rose);
      expect(store.outboxCount, 1);
      entry = store.outboxSnapshot().single;
      expect((entry.mutation as UpsertSettingsMutation).baseVersion, isNull);

      // Server-wins settings conflict resolves to the authoritative value.
      final pushed = store.outboxSnapshot();
      final serverSettings = UserSettings(
        theme: ThemePreference.system,
        accent: AccentColor.emerald,
        version: 3,
        updatedAt: serverTime,
      );
      await store.applySync(
        syncResponse(
          cursor: 4,
          settings: serverSettings,
          results: [
            SyncResult(
              mutationIndex: 0,
              entity: SyncEntity.settings,
              id: 'settings',
              outcome: SyncOutcome.conflict,
              version: 3,
            ),
          ],
        ),
        pushed,
      );
      expect(store.settings?.theme, ThemePreference.system);
      expect(store.outboxCount, 0);
    });
  });

  group('persistence', () {
    test('hydrates entities, outbox, cursor, and settings from SQLite',
        () async {
      final id = store.createItem(const ItemWrite(body: 'persisted'))!;
      store.setSettings(ThemePreference.light, AccentColor.blue);
      await Future<void>.delayed(const Duration(milliseconds: 20));

      final second = KernoteStore(db: db);
      await second.init();
      expect(second.items.single.id, id);
      expect(second.outboxCount, 2);
      expect(second.settings?.accent, AccentColor.blue);
      expect(second.outboxRevision, 1);
    });
  });
}
