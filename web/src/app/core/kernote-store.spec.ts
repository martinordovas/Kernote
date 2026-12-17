import { TestBed } from '@angular/core/testing';

import type { Item, RuleWrite, SyncResponse, UserSettings } from './api.models';
import { KernoteDb } from './kernote-db';
import { KernoteStore } from './kernote-store';

const ITEM_ID = '11111111-1111-4111-8111-111111111111';
const RULE_ID = 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa';
const SERVER_TIME = '2026-12-16T10:00:00.000Z';

function baseItem(overrides: Partial<Item> = {}): Item {
  return {
    id: ITEM_ID,
    kind: 'item',
    title: null,
    body: 'first',
    status: 'note',
    pinned: false,
    archived: false,
    labels: [],
    checklist: [],
    due_at: null,
    remind_at: null,
    recurrence: 'none',
    version: 1,
    created_at: SERVER_TIME,
    updated_at: SERVER_TIME,
    deleted_at: null,
    ...overrides,
  };
}

function syncResponse(overrides: Partial<SyncResponse> = {}): SyncResponse {
  return {
    cursor: 1,
    server_time: SERVER_TIME,
    items: [],
    rules: [],
    notifications: [],
    results: [],
    ...overrides,
  };
}

function baseSettings(overrides: Partial<UserSettings> = {}): UserSettings {
  return {
    theme: 'dark',
    accent: 'rose',
    version: 1,
    updated_at: SERVER_TIME,
    ...overrides,
  };
}

const ruleWrite: RuleWrite = {
  name: 'Pin urgent',
  enabled: true,
  config: {
    trigger: { type: 'label_added', label: 'urgent' },
    condition: {},
    action: { type: 'pin' },
  },
};

describe('KernoteStore offline queue and sync application', () => {
  let store: KernoteStore;
  let fakeDb: {
    init: ReturnType<typeof vi.fn>;
    loadAll: ReturnType<typeof vi.fn>;
    write: ReturnType<typeof vi.fn>;
  };

  beforeEach(async () => {
    fakeDb = {
      init: vi.fn().mockResolvedValue(false),
      loadAll: vi.fn(),
      write: vi.fn().mockResolvedValue(undefined),
    };
    TestBed.configureTestingModule({
      providers: [{ provide: KernoteDb, useValue: fakeDb }],
    });
    store = TestBed.inject(KernoteStore);
    await store.init();
  });

  it('creates optimistically and coalesces edits into one pending mutation', () => {
    const id = store.createItem({ body: 'buy milk', labels: ['#Errands'] });
    expect(id).toBeTruthy();
    expect(store.items()).toHaveLength(1);
    expect(store.items()[0].body).toBe('buy milk');
    expect(store.items()[0].labels).toEqual(['Errands']);
    expect(store.outboxCount()).toBe(1);
    expect(store.outboxSnapshot()[0].mutation).toMatchObject({
      op: 'upsert_item',
      base_version: null,
    });

    store.replaceItem(id!, { body: 'buy oat milk' });
    store.togglePin(id!);
    expect(store.outboxCount()).toBe(1);
    const entry = store.outboxSnapshot()[0];
    expect(entry.mutation).toMatchObject({ op: 'upsert_item', base_version: null });
    expect(entry.baseVersion).toBeNull();
    expect(store.items()[0].pinned).toBe(true);
    expect((store.items()[0] as Item & { body?: string }).body).toBe('buy oat milk');
  });

  it('queues an idempotent delete for a never-synced item', () => {
    const id = store.createItem({ body: 'temporary' })!;
    store.deleteItem(id);
    expect(store.items()).toHaveLength(0);
    expect(store.outboxCount()).toBe(1);
    expect(store.outboxSnapshot()[0].mutation).toEqual({
      op: 'delete_item',
      id,
      base_version: null,
    });
  });

  it('queues an idempotent delete after a create response was lost', async () => {
    const id = store.createItem({ body: 'ephemeral' })!;
    const pushedCreate = store.outboxSnapshot();
    expect(pushedCreate[0].mutation).toMatchObject({ op: 'upsert_item', base_version: null });

    // The create reached the server but its response was lost; the outbox still
    // holds upsert_item when the user deletes the item locally.
    store.deleteItem(id);
    expect(store.items()).toHaveLength(0);
    const snapshot = store.outboxSnapshot();
    expect(snapshot).toHaveLength(1);
    expect(snapshot[0].mutation).toEqual({ op: 'delete_item', id, base_version: null });

    await store.applySync(
      syncResponse({
        cursor: 2,
        items: [baseItem({ id, version: 2, deleted_at: SERVER_TIME, updated_at: SERVER_TIME })],
        results: [{ mutation_index: 0, entity: 'item', id, outcome: 'applied', version: 2 }],
      }),
      snapshot,
    );
    expect(store.outboxCount()).toBe(0);
    expect(store.items()).toHaveLength(0);
  });

  it('queues an idempotent delete for a rule whose create response was lost', () => {
    const id = store.createRule(ruleWrite)!;
    store.deleteRule(id);
    expect(store.rules()).toHaveLength(0);
    expect(store.outboxCount()).toBe(1);
    expect(store.outboxSnapshot()[0].mutation).toEqual({
      op: 'delete_rule',
      id,
      base_version: null,
    });
  });

  it('applies an acknowledged push, advances the cursor, and tracks version', async () => {
    const id = store.createItem({ body: 'first' })!;
    const pushed = store.outboxSnapshot();
    const serverItem = baseItem({ id });
    await store.applySync(
      syncResponse({
        cursor: 7,
        items: [serverItem],
        results: [{ mutation_index: 0, entity: 'item', id, outcome: 'applied', version: 1 }],
      }),
      pushed,
    );

    expect(store.outboxCount()).toBe(0);
    expect(store.cursor()).toBe(7);
    expect(store.items()[0]).toEqual(serverItem);
    expect(store.lastSyncedAt()).toBe(SERVER_TIME);
    expect(fakeDb.write).toHaveBeenLastCalledWith(
      expect.objectContaining({
        metaPut: expect.arrayContaining([{ key: 'cursor', value: 7 }]),
      }),
    );
  });

  it('replaces optimistic state with the authoritative server item on conflict', async () => {
    // Seed a synced item with version 1 via a pull.
    await store.applySync(syncResponse({ cursor: 1, items: [baseItem()] }), []);
    store.replaceItem(ITEM_ID, { body: 'local stale edit' });
    expect(store.outboxSnapshot()[0].baseVersion).toBe(1);
    const pushed = store.outboxSnapshot();

    const authoritative = baseItem({ body: 'server wins', version: 2 });
    await store.applySync(
      syncResponse({
        cursor: 2,
        items: [authoritative],
        results: [
          {
            mutation_index: 0,
            entity: 'item',
            id: ITEM_ID,
            outcome: 'conflict',
            version: 2,
            error: 'version conflict',
          },
        ],
      }),
      pushed,
    );

    expect(store.outboxCount()).toBe(0);
    expect(store.items()[0].body).toBe('server wins');
    expect(store.items()[0].version).toBe(2);
  });

  it('soft-deletes synced items using the server base version', async () => {
    await store.applySync(syncResponse({ cursor: 1, items: [baseItem()] }), []);
    store.deleteItem(ITEM_ID);
    expect(store.items()).toHaveLength(0);
    const snapshot = store.outboxSnapshot();
    expect(snapshot).toHaveLength(1);
    expect(snapshot[0].mutation).toEqual({
      op: 'delete_item',
      id: ITEM_ID,
      base_version: 1,
    });

    const tombstone = baseItem({ version: 2, deleted_at: SERVER_TIME, updated_at: SERVER_TIME });
    await store.applySync(
      syncResponse({
        cursor: 2,
        items: [tombstone],
        results: [
          { mutation_index: 0, entity: 'item', id: ITEM_ID, outcome: 'applied', version: 2 },
        ],
      }),
      snapshot,
    );
    expect(store.outboxCount()).toBe(0);
    expect(store.items()).toHaveLength(0);
  });

  it('rebases an edit queued while a push is in flight and keeps the optimistic value', async () => {
    await store.applySync(syncResponse({ cursor: 1, items: [baseItem()] }), []);
    store.replaceItem(ITEM_ID, { body: 'first edit' });
    const pushed = store.outboxSnapshot();

    // User edits again before the server response arrives (new token).
    store.replaceItem(ITEM_ID, { body: 'second edit' });
    expect(store.outboxSnapshot()[0].token).not.toBe(pushed[0].token);

    await store.applySync(
      syncResponse({
        cursor: 2,
        items: [baseItem({ body: 'first edit', version: 2 })],
        results: [
          { mutation_index: 0, entity: 'item', id: ITEM_ID, outcome: 'applied', version: 2 },
        ],
      }),
      pushed,
    );

    expect(store.outboxCount()).toBe(1);
    expect(store.items()[0].body).toBe('second edit');
    const pending = store.outboxSnapshot()[0];
    expect(pending.baseVersion).toBe(2);
    expect(pending.mutation).toMatchObject({
      op: 'upsert_item',
      base_version: 2,
      item: { body: 'second edit' },
    });
  });

  it('keeps a newer local edit when an older in-flight push conflicts', async () => {
    await store.applySync(syncResponse({ cursor: 1, items: [baseItem()] }), []);
    store.replaceItem(ITEM_ID, { body: 'first edit' });
    const pushed = store.outboxSnapshot();

    store.replaceItem(ITEM_ID, { body: 'second edit' });
    expect(store.outboxSnapshot()[0].token).not.toBe(pushed[0].token);

    const authoritative = baseItem({ body: 'server edit', version: 2 });
    await store.applySync(
      syncResponse({
        cursor: 2,
        items: [authoritative],
        results: [
          {
            mutation_index: 0,
            entity: 'item',
            id: ITEM_ID,
            outcome: 'conflict',
            version: 2,
            error: 'version conflict',
          },
        ],
      }),
      pushed,
    );

    expect(store.outboxCount()).toBe(1);
    expect(store.items()[0].body).toBe('second edit');
    const pending = store.outboxSnapshot()[0];
    expect(pending.baseVersion).toBe(2);
    expect(pending.mutation).toMatchObject({
      op: 'upsert_item',
      base_version: 2,
      item: { body: 'second edit' },
    });
  });

  it('keeps a newer local edit when an older in-flight push is rejected', async () => {
    await store.applySync(syncResponse({ cursor: 1, items: [baseItem()] }), []);
    store.replaceItem(ITEM_ID, { body: 'first edit' });
    const pushed = store.outboxSnapshot();
    store.replaceItem(ITEM_ID, { body: 'second edit' });

    await store.applySync(
      syncResponse({
        cursor: 2,
        items: [baseItem({ body: 'server edit', version: 3 })],
        results: [
          {
            mutation_index: 0,
            entity: 'item',
            id: ITEM_ID,
            outcome: 'rejected',
            version: null,
            error: 'validation failed',
          },
        ],
      }),
      pushed,
    );

    expect(store.outboxCount()).toBe(1);
    expect(store.items()[0].body).toBe('second edit');
    const pending = store.outboxSnapshot()[0];
    expect(pending.baseVersion).toBe(3);
    expect(pending.mutation).toMatchObject({
      op: 'upsert_item',
      base_version: 3,
      item: { body: 'second edit' },
    });
  });

  it('keeps a newer local edit when an older conflict has no server entity', async () => {
    await store.applySync(syncResponse({ cursor: 1, items: [baseItem()] }), []);
    store.replaceItem(ITEM_ID, { body: 'first edit' });
    const pushed = store.outboxSnapshot();
    store.replaceItem(ITEM_ID, { body: 'second edit' });

    await store.applySync(
      syncResponse({
        cursor: 0,
        items: [],
        results: [
          {
            mutation_index: 0,
            entity: 'item',
            id: ITEM_ID,
            outcome: 'conflict',
            version: null,
            error: 'item does not exist on the server',
          },
        ],
      }),
      pushed,
    );

    expect(store.outboxCount()).toBe(1);
    expect(store.items()[0].body).toBe('second edit');
    const pending = store.outboxSnapshot()[0];
    expect(pending.baseVersion).toBeNull();
    expect(pending.mutation).toMatchObject({ op: 'upsert_item', base_version: null });
  });

  it('deletes a brand-new item whose create is still in flight', async () => {
    const id = store.createItem({ body: 'ephemeral' })!;
    const pushed = store.outboxSnapshot();
    store.deleteItem(id);
    expect(store.items()).toHaveLength(0);
    expect(store.outboxCount()).toBe(1);
    expect(store.outboxSnapshot()[0].mutation).toEqual({
      op: 'delete_item',
      id,
      base_version: null,
    });

    await store.applySync(
      syncResponse({
        cursor: 2,
        items: [baseItem({ id, body: 'ephemeral', version: 1 })],
        results: [{ mutation_index: 0, entity: 'item', id, outcome: 'applied', version: 1 }],
      }),
      pushed,
    );

    // The server item stays hidden and the pending delete is rebased on it.
    expect(store.items()).toHaveLength(0);
    expect(store.outboxCount()).toBe(1);
    expect(store.outboxSnapshot()[0].mutation).toEqual({
      op: 'delete_item',
      id,
      base_version: 1,
    });
  });

  it('coalesces rule create/update/delete and applies rule tombstones', async () => {
    const id = store.createRule(ruleWrite)!;
    expect(store.rules()).toHaveLength(1);
    store.updateRule(id, { ...ruleWrite, name: 'Pin urgent v2' });
    store.toggleRuleEnabled(id);
    expect(store.outboxCount()).toBe(1);
    const entry = store.outboxSnapshot()[0];
    expect(entry.mutation).toMatchObject({
      op: 'upsert_rule',
      base_version: null,
      rule: { name: 'Pin urgent v2', enabled: false },
    });
    const pushed = [entry];
    const serverRule = {
      id,
      name: 'Pin urgent v2',
      enabled: false,
      config: ruleWrite.config,
      version: 1,
      created_at: SERVER_TIME,
      updated_at: SERVER_TIME,
      deleted_at: null,
    };
    await store.applySync(
      syncResponse({
        cursor: 3,
        rules: [serverRule],
        results: [{ mutation_index: 0, entity: 'rule', id, outcome: 'applied', version: 1 }],
      }),
      pushed,
    );
    expect(store.outboxCount()).toBe(0);
    expect(store.rules()[0]).toEqual(serverRule);

    store.deleteRule(id);
    expect(store.rules()).toHaveLength(0);
    expect(store.outboxSnapshot()[0].mutation).toEqual({
      op: 'delete_rule',
      id,
      base_version: 1,
    });
  });

  it('adopts guest notes/rules into a fresh account and clears account data on logout', async () => {
    const itemId = store.createItem({ body: 'guest note', labels: ['home'] })!;
    const ruleId = store.createRule(ruleWrite)!;
    const notification = {
      id: 'dddddddd-dddd-4ddd-8ddd-dddddddddddd',
      title: 'Old reminder',
      body: 'From a previous session',
      created_at: SERVER_TIME,
      read_at: null,
      deleted_at: null,
    };
    await store.applySync(syncResponse({ cursor: 9, notifications: [notification] }), []);
    expect(store.cursor()).toBe(9);
    expect(store.unreadNotifications()).toBe(1);

    await store.adoptLocalDataForAccount();

    expect(store.cursor()).toBe(0);
    expect(store.lastSyncedAt()).toBeNull();
    expect(store.notifications()).toHaveLength(0);
    expect(store.outboxCount()).toBe(2);
    const snapshot = store.outboxSnapshot();
    const itemEntry = snapshot.find((entry) => entry.entity === 'item')!;
    const ruleEntry = snapshot.find((entry) => entry.entity === 'rule')!;
    expect(itemEntry.entityId).toBe(itemId);
    expect(itemEntry.mutation).toMatchObject({
      op: 'upsert_item',
      id: itemId,
      base_version: null,
      item: { body: 'guest note', labels: ['home'] },
    });
    expect(ruleEntry.entityId).toBe(ruleId);
    expect(ruleEntry.mutation).toMatchObject({
      op: 'upsert_rule',
      id: ruleId,
      base_version: null,
    });
    expect(store.itemById(itemId)?.version).toBe(0);
    expect(store.ruleById(ruleId)?.version).toBe(0);

    await store.resetForAnonymous();
    expect(store.items()).toHaveLength(0);
    expect(store.rules()).toHaveLength(0);
    expect(store.notifications()).toHaveLength(0);
    expect(store.outboxCount()).toBe(0);
    expect(store.cursor()).toBe(0);
  });

  it('marks notifications read/unread optimistically and syncs the mutation', async () => {
    const notification = {
      id: 'cccccccc-cccc-4ccc-8ccc-cccccccccccc',
      title: 'Reminder',
      body: 'Call Ada',
      created_at: SERVER_TIME,
      read_at: null,
      deleted_at: null,
    };
    await store.applySync(syncResponse({ cursor: 1, notifications: [notification] }), []);
    expect(store.unreadNotifications()).toBe(1);

    store.setNotificationRead(notification.id, true);
    expect(store.unreadNotifications()).toBe(0);
    expect(store.outboxSnapshot()[0].mutation).toEqual({
      op: 'mark_notification_read',
      id: notification.id,
      read: true,
    });

    // Toggling back before a push coalesces to a single mutation.
    store.setNotificationRead(notification.id, false);
    expect(store.outboxCount()).toBe(1);
    expect(store.outboxSnapshot()[0].mutation).toMatchObject({ read: false });
  });

  it('syncs account settings optimistically and resolves server-wins conflicts', async () => {
    store.setSettings('dark', 'rose');
    expect(store.settings()).toMatchObject({ theme: 'dark', accent: 'rose', version: 0 });
    expect(store.outboxCount()).toBe(1);
    const pushed = store.outboxSnapshot();
    expect(pushed[0]).toMatchObject({
      entity: 'settings',
      entityId: 'settings',
      baseVersion: null,
    });
    expect(pushed[0].mutation).toEqual({
      op: 'upsert_settings',
      base_version: null,
      settings: { theme: 'dark', accent: 'rose' },
    });

    const server = baseSettings();
    await store.applySync(
      syncResponse({
        cursor: 2,
        settings: server,
        results: [
          { mutation_index: 0, entity: 'settings', id: 'settings', outcome: 'applied', version: 1 },
        ],
      }),
      pushed,
    );
    expect(store.outboxCount()).toBe(0);
    expect(store.settings()).toEqual(server);

    store.setSettings('light', 'blue');
    expect(store.outboxSnapshot()[0].baseVersion).toBe(1);
    const stalePush = store.outboxSnapshot();
    const authoritative = baseSettings({ theme: 'dark', accent: 'amber', version: 2 });
    await store.applySync(
      syncResponse({
        cursor: 3,
        settings: authoritative,
        results: [
          {
            mutation_index: 0,
            entity: 'settings',
            id: 'settings',
            outcome: 'conflict',
            version: 2,
            error: 'version conflict',
          },
        ],
      }),
      stalePush,
    );
    expect(store.outboxCount()).toBe(0);
    expect(store.settings()).toEqual(authoritative);
  });

  it('adopts guest settings on sign-in and clears them on sign-out', async () => {
    await store.adoptLocalDataForAccount({ theme: 'light', accent: 'blue' });
    let settingsEntry = store.outboxSnapshot().find((entry) => entry.entity === 'settings')!;
    expect(settingsEntry.baseVersion).toBeNull();
    expect(settingsEntry.mutation).toEqual({
      op: 'upsert_settings',
      base_version: null,
      settings: { theme: 'light', accent: 'blue' },
    });
    expect(store.settings()).toMatchObject({ theme: 'light', accent: 'blue', version: 0 });

    store.setSettings('dark', 'violet');
    await store.adoptLocalDataForAccount({ theme: 'light', accent: 'blue' });
    settingsEntry = store.outboxSnapshot().find((entry) => entry.entity === 'settings')!;
    expect(settingsEntry.mutation).toEqual({
      op: 'upsert_settings',
      base_version: null,
      settings: { theme: 'dark', accent: 'violet' },
    });

    await store.resetForAnonymous();
    expect(store.settings()).toBeNull();
    expect(store.outboxCount()).toBe(0);
  });

  it('removes local entities that conflict but do not exist on the server', async () => {
    await store.applySync(syncResponse({ cursor: 1, items: [baseItem()] }), []);
    store.replaceItem(ITEM_ID, { body: 'edited after reset' });
    const pushed = store.outboxSnapshot();
    await store.applySync(
      syncResponse({
        cursor: 0,
        items: [],
        results: [
          { mutation_index: 0, entity: 'item', id: ITEM_ID, outcome: 'conflict', version: null },
        ],
      }),
      pushed,
    );
    expect(store.outboxCount()).toBe(0);
    expect(store.items()).toHaveLength(0);
    expect(store.cursor()).toBe(0);
  });
});
