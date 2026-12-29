/// Sync loop tests: batch selection, retry classification, and the full
/// push/pull flow against fake API/auth services.
library;

import 'package:dio/dio.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:kernote_mobile/core/api/api_client.dart';
import 'package:kernote_mobile/core/api/api_config.dart';
import 'package:kernote_mobile/core/auth/auth_service.dart';
import 'package:kernote_mobile/core/auth/session_storage.dart';
import 'package:kernote_mobile/core/db/kernote_db.dart';
import 'package:kernote_mobile/core/db/outbox_entry.dart';
import 'package:kernote_mobile/core/models/auth.dart';
import 'package:kernote_mobile/core/models/enums.dart';
import 'package:kernote_mobile/core/models/item.dart';
import 'package:kernote_mobile/core/models/sync.dart';
import 'package:kernote_mobile/core/store/kernote_store.dart';
import 'package:kernote_mobile/core/sync/sync_service.dart';
import 'package:kernote_mobile/core/theme/theme_controller.dart';

SyncResponse emptyResponse({int cursor = 1}) => SyncResponse(
      cursor: cursor,
      serverTime: '2026-12-16T10:00:00.000Z',
      items: const [],
      rules: const [],
      notifications: const [],
      results: const [],
    );

class FakeApiClient extends ApiClient {
  FakeApiClient()
      : super(
          config: ApiConfig.forTest('http://test.local'),
          dio: Dio(),
        );

  Future<SyncResponse> Function(int since)? onPull;
  Future<SyncResponse> Function(SyncRequest request)? onPush;
  final List<SyncRequest> pushes = [];

  @override
  Future<SyncResponse> pull(int since) async {
    final handler = onPull;
    if (handler == null) return emptyResponse();
    return handler(since);
  }

  @override
  Future<SyncResponse> push(SyncRequest request) async {
    pushes.add(request);
    final handler = onPush;
    if (handler == null) return emptyResponse();
    return handler(request);
  }
}

class FakeAuthService extends AuthService {
  FakeAuthService({
    required super.api,
    required super.store,
    required super.storage,
  }) : super(theme: ThemeController.forTest());

  UserPublic? _fakeUser;
  int unauthorizedCalls = 0;

  @override
  bool get isAuthenticated => _fakeUser != null;

  @override
  UserPublic? get user => _fakeUser;

  @override
  Future<void> handleUnauthorized() async {
    unauthorizedCalls += 1;
    _fakeUser = null;
    notifyListeners();
  }

  void setUser(UserPublic? user) {
    _fakeUser = user;
    notifyListeners();
  }
}

void main() {
  const user = UserPublic(id: 'user-1', email: 'a@b.c', emailVerified: true);

  group('selectPushBatch', () {
    test('bounded by mutation count (500)', () {
      final entries = [
        for (var index = 0; index < 600; index++)
          OutboxEntry(
            key: 'item:$index',
            token: 't$index',
            entity: SyncEntity.item,
            entityId: '$index',
            baseVersion: null,
            mutation: DeleteItemMutation(id: '$index', baseVersion: null),
            queuedAt: index,
          ),
      ];
      expect(selectPushBatch(entries, 0), hasLength(maxMutationsPerPush));
    });

    test('bounded by payload bytes but always keeps the first entry', () {
      final bigBody = 'x' * (maxPushBytes ~/ 2);
      final entries = [
        OutboxEntry(
          key: 'item:1',
          token: 't1',
          entity: SyncEntity.item,
          entityId: '1',
          baseVersion: null,
          mutation: UpsertItemMutation(
              id: '1', baseVersion: null, item: ItemWrite(body: bigBody)),
          queuedAt: 1,
        ),
        OutboxEntry(
          key: 'item:2',
          token: 't2',
          entity: SyncEntity.item,
          entityId: '2',
          baseVersion: null,
          mutation: UpsertItemMutation(
              id: '2', baseVersion: null, item: ItemWrite(body: bigBody)),
          queuedAt: 2,
        ),
        OutboxEntry(
          key: 'item:3',
          token: 't3',
          entity: SyncEntity.item,
          entityId: '3',
          baseVersion: null,
          mutation: UpsertItemMutation(
              id: '3', baseVersion: null, item: ItemWrite(body: bigBody)),
          queuedAt: 3,
        ),
      ];
      final selected = selectPushBatch(entries, 0);
      expect(selected.length, lessThan(3));
      expect(selected.first.key, 'item:1');
    });
  });

  group('isRetryableSyncError', () {
    test('classifies transient vs permanent failures', () {
      expect(
        isRetryableSyncError(
            const ApiRequestError(status: 0, code: 'x', message: 'm')),
        isTrue,
      );
      expect(
        isRetryableSyncError(
            const ApiRequestError(status: 408, code: 'x', message: 'm')),
        isTrue,
      );
      expect(
        isRetryableSyncError(
            const ApiRequestError(status: 429, code: 'x', message: 'm')),
        isTrue,
      );
      expect(
        isRetryableSyncError(
            const ApiRequestError(status: 503, code: 'x', message: 'm')),
        isTrue,
      );
      expect(
        isRetryableSyncError(
            const ApiRequestError(status: 422, code: 'x', message: 'm')),
        isFalse,
      );
      expect(isRetryableSyncError(Exception('other')), isFalse);
    });
  });

  group('SyncService', () {
    late KernoteDb db;
    late KernoteStore store;
    late FakeApiClient api;
    late FakeAuthService auth;
    late SyncService sync;

    setUp(() async {
      db = KernoteDb.inMemory();
      store = KernoteStore(db: db);
      await store.init();
      api = FakeApiClient();
      auth = FakeAuthService(
        api: api,
        store: store,
        storage: MemorySessionStorage(),
      );
      sync = SyncService(api: api, store: store, auth: auth);
      sync.started = true;
      auth.setUser(user);
    });

    tearDown(() async {
      sync.dispose();
      store.dispose();
      await db.drain();
      await db.close();
    });

    test('pushes the outbox and applies the response', () async {
      store.createItem(const ItemWrite(body: 'hello'));
      final since = store.cursor;
      final pushed = store.outboxSnapshot();
      final item = Item(
        id: pushed.single.entityId,
        body: 'hello',
        version: 1,
        createdAt: '2026-12-16T10:00:00.000Z',
        updatedAt: '2026-12-16T10:00:00.000Z',
      );
      api.onPush = (request) async {
        expect(request.since, since);
        expect(request.mutations, hasLength(1));
        return SyncResponse(
          cursor: 2,
          serverTime: '2026-12-16T10:00:01.000Z',
          items: [item],
          rules: const [],
          notifications: const [],
          results: [
            SyncResult(
              mutationIndex: 0,
              entity: SyncEntity.item,
              id: item.id,
              outcome: SyncOutcome.applied,
              version: 1,
            ),
          ],
        );
      };

      await sync.syncNow();

      expect(api.pushes, hasLength(1));
      expect(store.outboxCount, 0);
      expect(store.items.single.version, 1);
      expect(store.cursor, 2);
      expect(sync.status, SyncStatus.idle);
    });

    test('polls with a lightweight pull when the outbox is empty', () async {
      var pulls = 0;
      api.onPull = (since) async {
        pulls += 1;
        expect(since, 0);
        return emptyResponse(cursor: 3);
      };
      await sync.syncNow();
      expect(pulls, 1);
      expect(store.cursor, 3);
      expect(api.pushes, isEmpty);
    });

    test('recovers from a cursor-ahead server with a full resync', () async {
      // Seed a cursor ahead of the fake server.
      await store.applySync(emptyResponse(cursor: 42), const []);
      expect(store.cursor, 42);

      var calls = 0;
      api.onPull = (since) async {
        calls += 1;
        if (calls == 1) {
          throw const ApiRequestError(
            status: 400,
            code: 'bad_request',
            message:
                'sync cursor is ahead of server state; resync with since=0',
          );
        }
        expect(since, 0,
            reason: 'cursor must have been reset before the retry');
        return emptyResponse(cursor: 5);
      };

      await sync.syncNow();

      expect(calls, 2);
      expect(store.cursor, 5);
      expect(sync.status, SyncStatus.idle);
    });

    test('handles 401 by delegating to auth and stays idle', () async {
      api.onPull = (_) => throw const ApiRequestError(
          status: 401, code: 'unauthorized', message: 'nope');
      await sync.syncNow();
      expect(auth.unauthorizedCalls, 1);
      expect(sync.status, SyncStatus.idle);
    });

    test('surfaces permanent failures without clearing the outbox', () async {
      store.createItem(const ItemWrite(body: 'keep me'));
      api.onPush = (_) => throw const ApiRequestError(
          status: 422, code: 'validation_error', message: 'bad');
      await sync.syncNow();
      expect(sync.status, SyncStatus.error);
      expect(store.outboxCount, 1);
    });

    test('single-flight: concurrent requests coalesce into reruns', () async {
      var inFlight = 0;
      var maxInFlight = 0;
      api.onPull = (since) async {
        inFlight += 1;
        if (inFlight > maxInFlight) maxInFlight = inFlight;
        await Future<void>.delayed(const Duration(milliseconds: 20));
        inFlight -= 1;
        return emptyResponse(cursor: 1);
      };
      await Future.wait([sync.syncNow(), sync.syncNow()]);
      expect(maxInFlight, 1);
    });
  });
}
