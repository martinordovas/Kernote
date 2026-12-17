import { Injectable, computed, inject, signal } from '@angular/core';

import type {
  AccentColor,
  Item,
  ItemWrite,
  LabelColor,
  Notification,
  Rule,
  RuleWrite,
  SyncMutation,
  SyncResponse,
  SyncResult,
  ThemePreference,
  UserSettings,
  UserSettingsWrite,
} from './api.models';
import {
  itemWriteHasContent,
  newId,
  normalizeItemWrite,
  normalizeRuleWrite,
  optimisticItemFromWrite,
  optimisticRuleFromWrite,
  writeFromItem,
  writeFromRule,
} from './item-utils';
import { KernoteDb, type EntityKind, type OutboxEntry, type PersistPlan } from './kernote-db';

const ITEM = 'item';
const RULE = 'rule';
const NOTIFICATION = 'notification';
const SETTINGS = 'settings';
const SETTINGS_ID = 'settings';

/**
 * Optimistic, offline-first application store.
 *
 * Signals hold the current in-memory state. Every local action updates signals
 * and writes the entity plus a coalesced outbox mutation atomically to
 * IndexedDB before any network request. The sync service later pushes the
 * outbox and feeds the server response back through `applySync`.
 */
@Injectable({ providedIn: 'root' })
export class KernoteStore {
  private readonly db = inject(KernoteDb);

  private readonly _items = signal<Item[]>([]);
  private readonly _rules = signal<Rule[]>([]);
  private readonly _notifications = signal<Notification[]>([]);
  private readonly _outbox = signal<OutboxEntry[]>([]);
  private readonly _cursor = signal(0);
  private readonly _lastSyncedAt = signal<string | null>(null);
  private readonly _settings = signal<UserSettings | null>(null);

  readonly ready = signal(false);
  readonly persistenceAvailable = signal(false);
  /** Incremented only for local outbox changes, to debounce sync pushes. */
  readonly outboxRevision = signal(0);

  /** Non-deleted items (archived items are included; views filter them). */
  readonly items = computed(() => this._items().filter((item) => !item.deleted_at));
  /**
   * Most recently updated color per lowercase label name. Items remain the
   * source of truth so colors sync offline alongside notes.
   */
  readonly labelColors = computed<Record<string, LabelColor>>(() => {
    const colors: Record<string, LabelColor> = {};
    const sorted = [...this.items()].sort(
      (a, b) => a.updated_at.localeCompare(b.updated_at) || a.id.localeCompare(b.id),
    );
    for (const item of sorted) {
      for (const label of item.labels ?? []) {
        const key = label.toLowerCase();
        const color = item.label_colors?.[key];
        if (color) colors[key] = color;
      }
    }
    return colors;
  });
  /** Non-deleted rules in creation order. */
  readonly rules = computed(() =>
    this._rules()
      .filter((rule) => !rule.deleted_at)
      .sort((a, b) => a.created_at.localeCompare(b.created_at) || a.id.localeCompare(b.id)),
  );
  /** Non-deleted notifications, newest first. */
  readonly notifications = computed(() =>
    this._notifications()
      .filter((notification) => !notification.deleted_at)
      .sort((a, b) => b.created_at.localeCompare(a.created_at) || b.id.localeCompare(a.id)),
  );
  readonly unreadNotifications = computed(
    () => this.notifications().filter((notification) => !notification.read_at).length,
  );
  readonly outboxCount = computed(() => this._outbox().length);
  readonly lastSyncedAt = this._lastSyncedAt.asReadonly();
  readonly cursor = this._cursor.asReadonly();
  /** Account-synced appearance settings, or local optimistic settings when signed out. */
  readonly settings = this._settings.asReadonly();

  async init(): Promise<void> {
    try {
      const available = await this.db.init();
      this.persistenceAvailable.set(available);
      if (available) {
        const loaded = await this.db.loadAll();
        this._items.set(loaded.items);
        this._rules.set(loaded.rules);
        this._notifications.set(loaded.notifications);
        const outbox = [...loaded.outbox].sort((a, b) => a.queuedAt - b.queuedAt);
        this._outbox.set(outbox);
        this._cursor.set(loaded.cursor);
        this._lastSyncedAt.set(loaded.lastSyncedAt);
        this._settings.set(loaded.settings ?? null);
        if (outbox.length > 0) {
          this.outboxRevision.set(1);
        }
      }
    } catch (error) {
      console.warn(
        'Kernote: could not hydrate local state; starting with an empty in-memory store.',
        error,
      );
      this.persistenceAvailable.set(false);
    } finally {
      this.ready.set(true);
    }
  }

  // -------------------------------------------------------------------------
  // Read helpers
  // -------------------------------------------------------------------------

  itemById(id: string): Item | undefined {
    return this._items().find((item) => item.id === id && !item.deleted_at);
  }

  ruleById(id: string): Rule | undefined {
    return this._rules().find((rule) => rule.id === id && !rule.deleted_at);
  }

  /** Pending mutations ordered by local enqueue time. */
  outboxSnapshot(): OutboxEntry[] {
    return [...this._outbox()].sort((a, b) => a.queuedAt - b.queuedAt);
  }

  // -------------------------------------------------------------------------
  // Item actions
  // -------------------------------------------------------------------------

  createItem(write: ItemWrite): string | null {
    const normalized = normalizeItemWrite(write);
    if (!itemWriteHasContent(normalized)) return null;
    const id = newId();
    const now = new Date().toISOString();
    const item = optimisticItemFromWrite(id, normalized, null, now);
    const entry = this.makeEntry(ITEM, id, null, {
      op: 'upsert_item',
      id,
      base_version: null,
      item: normalized,
    });
    const nextItems = [...this._items(), item];
    const nextOutbox = this.outboxWith([entry]);
    this.persist({ itemsPut: [item], outboxPut: [entry] });
    this._items.set(nextItems);
    this.setLocalOutbox(nextOutbox);
    return id;
  }

  replaceItem(id: string, write: ItemWrite): Item | null {
    const existing = this._items().find((item) => item.id === id);
    if (!existing || existing.deleted_at) return null;
    const normalized = normalizeItemWrite(write);
    if (!itemWriteHasContent(normalized)) return null;
    const now = new Date().toISOString();
    const updated = optimisticItemFromWrite(id, normalized, existing, now);
    const key = this.entityKey(ITEM, id);
    const pending = this._outbox().find((entry) => entry.key === key);
    const baseVersion = pending
      ? pending.baseVersion
      : existing.version > 0
        ? existing.version
        : null;
    const entry = this.makeEntry(
      ITEM,
      id,
      baseVersion,
      { op: 'upsert_item', id, base_version: baseVersion, item: normalized },
      pending,
    );
    const nextOutbox = this.outboxWith([entry]);
    this.persist({ itemsPut: [updated], outboxPut: [entry] });
    this._items.set(this._items().map((item) => (item.id === id ? updated : item)));
    this.setLocalOutbox(nextOutbox);
    return updated;
  }

  deleteItem(id: string): void {
    const existing = this._items().find((item) => item.id === id);
    if (!existing || existing.deleted_at) return;
    const key = this.entityKey(ITEM, id);
    const pending = this._outbox().find((entry) => entry.key === key);
    const baseVersion = pending
      ? pending.baseVersion
      : existing.version > 0
        ? existing.version
        : null;

    if (baseVersion === null) {
      // Never reached the server: drop it locally and cancel its queued create.
      const nextOutbox = this._outbox().filter((entry) => entry.key !== key);
      this.persist({ itemsDelete: [id], outboxDelete: [key] });
      this._items.set(this._items().filter((item) => item.id !== id));
      this.setLocalOutbox(nextOutbox);
      return;
    }

    const now = new Date().toISOString();
    const tombstone: Item = { ...existing, deleted_at: now, updated_at: now };
    const entry = this.makeEntry(
      ITEM,
      id,
      baseVersion,
      { op: 'delete_item', id, base_version: baseVersion },
      pending,
    );
    const nextOutbox = this.outboxWith([entry]);
    this.persist({ itemsPut: [tombstone], outboxPut: [entry] });
    this._items.set(this._items().map((item) => (item.id === id ? tombstone : item)));
    this.setLocalOutbox(nextOutbox);
  }

  toggleDone(id: string): void {
    const item = this.itemById(id);
    if (!item) return;
    const write = writeFromItem(item);
    write.status = item.status === 'done' ? 'todo' : 'done';
    this.replaceItem(id, write);
  }

  togglePin(id: string): void {
    const item = this.itemById(id);
    if (!item) return;
    const write = writeFromItem(item);
    write.pinned = !item.pinned;
    this.replaceItem(id, write);
  }

  setArchived(id: string, archived: boolean): void {
    const item = this.itemById(id);
    if (!item) return;
    const write = writeFromItem(item);
    write.archived = archived;
    this.replaceItem(id, write);
  }

  toggleChecklistEntry(id: string, entryId: string): void {
    const item = this.itemById(id);
    if (!item) return;
    const write = writeFromItem(item);
    write.checklist = (write.checklist ?? []).map((entry) =>
      entry.id === entryId ? { ...entry, done: !entry.done } : entry,
    );
    this.replaceItem(id, write);
  }

  /**
   * Apply a label color to every local item carrying that label. Passing null
   * clears the color from those items. This keeps derived badges consistent
   * across devices and offline items.
   */
  applyLabelColor(label: string, color: LabelColor | null): void {
    const key = label.toLowerCase();
    for (const item of [...this.items()]) {
      if (!(item.labels ?? []).some((existing) => existing.toLowerCase() === key)) continue;
      const current = item.label_colors?.[key] ?? null;
      if (current === color) continue;
      const write = writeFromItem(item);
      const colors = { ...(write.label_colors ?? {}) };
      if (color) colors[key] = color;
      else delete colors[key];
      write.label_colors = colors;
      this.replaceItem(item.id, write);
    }
  }

  // -------------------------------------------------------------------------
  // Rule actions
  // -------------------------------------------------------------------------

  createRule(write: RuleWrite): string | null {
    const normalized = normalizeRuleWrite(write);
    if (!normalized.name) return null;
    const id = newId();
    const now = new Date().toISOString();
    const rule = optimisticRuleFromWrite(id, normalized, null, now);
    const entry = this.makeEntry(RULE, id, null, {
      op: 'upsert_rule',
      id,
      base_version: null,
      rule: normalized,
    });
    const nextOutbox = this.outboxWith([entry]);
    this.persist({ rulesPut: [rule], outboxPut: [entry] });
    this._rules.set([...this._rules(), rule]);
    this.setLocalOutbox(nextOutbox);
    return id;
  }

  updateRule(id: string, write: RuleWrite): Rule | null {
    const existing = this._rules().find((rule) => rule.id === id);
    if (!existing || existing.deleted_at) return null;
    const normalized = normalizeRuleWrite(write);
    if (!normalized.name) return null;
    const now = new Date().toISOString();
    const updated = optimisticRuleFromWrite(id, normalized, existing, now);
    const key = this.entityKey(RULE, id);
    const pending = this._outbox().find((entry) => entry.key === key);
    const baseVersion = pending
      ? pending.baseVersion
      : existing.version > 0
        ? existing.version
        : null;
    const entry = this.makeEntry(
      RULE,
      id,
      baseVersion,
      { op: 'upsert_rule', id, base_version: baseVersion, rule: normalized },
      pending,
    );
    const nextOutbox = this.outboxWith([entry]);
    this.persist({ rulesPut: [updated], outboxPut: [entry] });
    this._rules.set(this._rules().map((rule) => (rule.id === id ? updated : rule)));
    this.setLocalOutbox(nextOutbox);
    return updated;
  }

  toggleRuleEnabled(id: string): void {
    const rule = this.ruleById(id);
    if (!rule) return;
    const write = writeFromRule(rule);
    write.enabled = !rule.enabled;
    this.updateRule(id, write);
  }

  deleteRule(id: string): void {
    const existing = this._rules().find((rule) => rule.id === id);
    if (!existing || existing.deleted_at) return;
    const key = this.entityKey(RULE, id);
    const pending = this._outbox().find((entry) => entry.key === key);
    const baseVersion = pending
      ? pending.baseVersion
      : existing.version > 0
        ? existing.version
        : null;

    if (baseVersion === null) {
      const nextOutbox = this._outbox().filter((entry) => entry.key !== key);
      this.persist({ rulesDelete: [id], outboxDelete: [key] });
      this._rules.set(this._rules().filter((rule) => rule.id !== id));
      this.setLocalOutbox(nextOutbox);
      return;
    }

    const now = new Date().toISOString();
    const tombstone: Rule = { ...existing, deleted_at: now, updated_at: now };
    const entry = this.makeEntry(
      RULE,
      id,
      baseVersion,
      { op: 'delete_rule', id, base_version: baseVersion },
      pending,
    );
    const nextOutbox = this.outboxWith([entry]);
    this.persist({ rulesPut: [tombstone], outboxPut: [entry] });
    this._rules.set(this._rules().map((rule) => (rule.id === id ? tombstone : rule)));
    this.setLocalOutbox(nextOutbox);
  }

  // -------------------------------------------------------------------------
  // Notification actions
  // -------------------------------------------------------------------------

  setNotificationRead(id: string, read: boolean): void {
    const existing = this._notifications().find((notification) => notification.id === id);
    if (!existing || existing.deleted_at) return;
    if ((read && existing.read_at) || (!read && !existing.read_at)) return;
    const now = new Date().toISOString();
    const updated: Notification = { ...existing, read_at: read ? now : null };
    const key = this.entityKey(NOTIFICATION, id);
    const pending = this._outbox().find((entry) => entry.key === key);
    const entry = this.makeEntry(
      NOTIFICATION,
      id,
      null,
      { op: 'mark_notification_read', id, read },
      pending,
    );
    const nextOutbox = this.outboxWith([entry]);
    this.persist({ notificationsPut: [updated], outboxPut: [entry] });
    this._notifications.set(
      this._notifications().map((notification) =>
        notification.id === id ? updated : notification,
      ),
    );
    this.setLocalOutbox(nextOutbox);
  }

  markAllNotificationsRead(): void {
    for (const notification of this.notifications()) {
      if (!notification.read_at) {
        this.setNotificationRead(notification.id, true);
      }
    }
  }

  // -------------------------------------------------------------------------
  // Account settings
  // -------------------------------------------------------------------------

  /** Update appearance settings locally and queue one coalesced account sync. */
  setSettings(theme: ThemePreference, accent: AccentColor): void {
    const current = this._settings();
    if (current && current.theme === theme && current.accent === accent) return;
    const key = this.entityKey(SETTINGS, SETTINGS_ID);
    const pending = this._outbox().find((entry) => entry.key === key);
    const baseVersion = pending
      ? pending.baseVersion
      : current && current.version > 0
        ? current.version
        : null;
    const now = new Date().toISOString();
    const settings: UserSettings = {
      theme,
      accent,
      version: current?.version ?? 0,
      updated_at: now,
    };
    const write: UserSettingsWrite = { theme, accent };
    const entry = this.makeEntry(
      SETTINGS,
      SETTINGS_ID,
      baseVersion,
      { op: 'upsert_settings', base_version: baseVersion, settings: write },
      pending,
    );
    const nextOutbox = this.outboxWith([entry]);
    this.persist({
      metaPut: [{ key: 'settings', value: settings }],
      outboxPut: [entry],
    });
    this._settings.set(settings);
    this.setLocalOutbox(nextOutbox);
  }

  // -------------------------------------------------------------------------
  // Sync state transitions
  // -------------------------------------------------------------------------

  /** Ask the next sync to start from scratch (used when the server cursor is behind). */
  async resetCursorForResync(): Promise<void> {
    this._cursor.set(0);
    await this.db.write({ metaPut: [{ key: 'cursor', value: 0 }] });
  }

  /**
   * Transition from guest (local-only) mode into a freshly signed-in account:
   * every non-deleted local note/rule is queued as a new-account upsert
   * (`base_version: null`) so it is uploaded, local appearance settings are
   * queued the same way, notifications are dropped (they are account/server
   * generated), and the cursor restarts at 0.
   */
  async adoptLocalDataForAccount(localSettings?: {
    theme: ThemePreference;
    accent: AccentColor;
  }): Promise<void> {
    let queue = Date.now();
    for (const existing of this._outbox()) {
      queue = Math.max(queue, existing.queuedAt + 1);
    }

    const items = this._items()
      .filter((item) => !item.deleted_at)
      .map((item) => ({ ...item, version: 0 }));
    const rules = this._rules()
      .filter((rule) => !rule.deleted_at)
      .map((rule) => ({ ...rule, version: 0 }));
    const deletedItemIds = this._items()
      .filter((item) => Boolean(item.deleted_at))
      .map((item) => item.id);
    const deletedRuleIds = this._rules()
      .filter((rule) => Boolean(rule.deleted_at))
      .map((rule) => rule.id);
    const now = new Date().toISOString();
    const existingSettings = this._settings();
    const settingsSource =
      existingSettings ??
      (localSettings
        ? {
            theme: localSettings.theme,
            accent: localSettings.accent,
            version: 0,
            updated_at: now,
          }
        : null);
    const settings: UserSettings | null = settingsSource
      ? { ...settingsSource, version: 0, updated_at: now }
      : null;

    const nextOutbox = new Map<string, OutboxEntry>();
    for (const item of items) {
      const write = normalizeItemWrite(writeFromItem(item));
      const key = this.entityKey(ITEM, item.id);
      nextOutbox.set(key, {
        key,
        token: newId(),
        entity: ITEM,
        entityId: item.id,
        baseVersion: null,
        mutation: { op: 'upsert_item', id: item.id, base_version: null, item: write },
        queuedAt: queue++,
      });
    }
    for (const rule of rules) {
      const write = normalizeRuleWrite(writeFromRule(rule));
      const key = this.entityKey(RULE, rule.id);
      nextOutbox.set(key, {
        key,
        token: newId(),
        entity: RULE,
        entityId: rule.id,
        baseVersion: null,
        mutation: { op: 'upsert_rule', id: rule.id, base_version: null, rule: write },
        queuedAt: queue++,
      });
    }
    if (settings) {
      const key = this.entityKey(SETTINGS, SETTINGS_ID);
      nextOutbox.set(key, {
        key,
        token: newId(),
        entity: SETTINGS,
        entityId: SETTINGS_ID,
        baseVersion: null,
        mutation: {
          op: 'upsert_settings',
          base_version: null,
          settings: { theme: settings.theme, accent: settings.accent },
        },
        queuedAt: queue++,
      });
    }

    const notificationIds = this._notifications().map((notification) => notification.id);
    const outboxDelete = this._outbox()
      .map((entry) => entry.key)
      .filter((key) => !nextOutbox.has(key));
    const nextOutboxArray = [...nextOutbox.values()].sort((a, b) => a.queuedAt - b.queuedAt);

    const metaPut: Array<{ key: string; value: unknown }> = [
      { key: 'cursor', value: 0 },
      { key: 'last_synced_at', value: null },
    ];
    if (settings) metaPut.push({ key: 'settings', value: settings });

    const writePromise = this.persist({
      itemsPut: items,
      itemsDelete: deletedItemIds,
      rulesPut: rules,
      rulesDelete: deletedRuleIds,
      notificationsDelete: notificationIds,
      outboxPut: nextOutboxArray,
      outboxDelete,
      metaPut,
    });

    this._items.set(items);
    this._rules.set(rules);
    this._notifications.set([]);
    this._settings.set(settings);
    this._outbox.set(nextOutboxArray);
    this._cursor.set(0);
    this._lastSyncedAt.set(null);
    this.outboxRevision.update((value) => value + 1);
    await writePromise;
  }

  /** Clear cached account data after sign-out; starts with a clean guest store. */
  async resetForAnonymous(): Promise<void> {
    const plan: PersistPlan = {
      itemsDelete: this._items().map((item) => item.id),
      rulesDelete: this._rules().map((rule) => rule.id),
      notificationsDelete: this._notifications().map((notification) => notification.id),
      outboxDelete: this._outbox().map((entry) => entry.key),
      metaPut: [
        { key: 'cursor', value: 0 },
        { key: 'last_synced_at', value: null },
        { key: 'settings', value: null },
      ],
    };
    const writePromise = this.persist(plan);
    this._items.set([]);
    this._rules.set([]);
    this._notifications.set([]);
    this._settings.set(null);
    this._outbox.set([]);
    this._cursor.set(0);
    this._lastSyncedAt.set(null);
    await writePromise;
  }

  /**
   * Apply a server sync response and resolve the pushed outbox snapshot.
   * Runs synchronously up to the IndexedDB write, then updates signals before
   * awaiting transaction completion so UI actions cannot interleave with stale
   * state.
   */
  async applySync(response: SyncResponse, pushed: OutboxEntry[]): Promise<void> {
    const oldItems = new Map(this._items().map((item) => [item.id, item]));
    const oldRules = new Map(this._rules().map((rule) => [rule.id, rule]));
    const oldNotifications = new Map(
      this._notifications().map((notification) => [notification.id, notification]),
    );
    const oldOutbox = new Map(this._outbox().map((entry) => [entry.key, entry]));
    const oldSettings = this._settings();

    const items = new Map(oldItems);
    const rules = new Map(oldRules);
    const notifications = new Map(oldNotifications);
    const outbox = new Map(oldOutbox);
    let settings = oldSettings;
    let queueClock = Date.now();
    for (const entry of oldOutbox.values()) {
      queueClock = Math.max(queueClock, entry.queuedAt + 1);
    }

    // 1. Resolve push results against the current (possibly newer) outbox.
    const orderedResults = [...response.results].sort(
      (a, b) => a.mutation_index - b.mutation_index,
    );
    for (const result of orderedResults) {
      const pushedEntry = pushed[result.mutation_index];
      if (!pushedEntry) continue;
      const current = outbox.get(pushedEntry.key);

      if (result.outcome === 'applied') {
        if (!current) {
          // The entity was hard-deleted locally while its create was in flight.
          // Compensate by queueing a delete against the version just created.
          if (pushedEntry.mutation.op === 'upsert_item' && result.version != null) {
            const mutation: SyncMutation = {
              op: 'delete_item',
              id: result.id,
              base_version: result.version,
            };
            outbox.set(pushedEntry.key, {
              key: pushedEntry.key,
              token: newId(),
              entity: ITEM,
              entityId: result.id,
              baseVersion: result.version,
              mutation,
              queuedAt: queueClock++,
            });
          } else if (pushedEntry.mutation.op === 'upsert_rule' && result.version != null) {
            const mutation: SyncMutation = {
              op: 'delete_rule',
              id: result.id,
              base_version: result.version,
            };
            outbox.set(pushedEntry.key, {
              key: pushedEntry.key,
              token: newId(),
              entity: RULE,
              entityId: result.id,
              baseVersion: result.version,
              mutation,
              queuedAt: queueClock++,
            });
          }
        } else if (current.token === pushedEntry.token) {
          outbox.delete(pushedEntry.key);
        } else {
          // A newer local edit was queued while this push was in flight. Keep
          // the newer optimistic state but rebase it on the version just applied.
          outbox.set(pushedEntry.key, {
            ...current,
            baseVersion: result.version ?? current.baseVersion,
            mutation: this.rebaseMutation(current.mutation, result.version ?? null),
          });
        }
      } else if (
        result.entity === NOTIFICATION ||
        !current ||
        current.token === pushedEntry.token
      ) {
        // Conflicts and rejections are server-wins unless a newer local edit was
        // queued while this push was in flight (notifications have no versions).
        outbox.delete(pushedEntry.key);
      } else {
        // A newer local edit was queued while this push was in flight. Preserve
        // it and rebase it onto the authoritative server version so the next
        // sync can apply the newer intent instead of silently losing it.
        const authoritativeVersion = this.authoritativeVersionFor(result, response);
        if (authoritativeVersion !== null) {
          outbox.set(pushedEntry.key, {
            ...current,
            baseVersion: authoritativeVersion,
            mutation: this.rebaseMutation(current.mutation, authoritativeVersion),
          });
        } else {
          outbox.set(pushedEntry.key, {
            ...current,
            baseVersion: null,
            mutation: this.clearMutationBaseVersion(current.mutation),
          });
        }
      }
    }

    // 2. Apply authoritative entities unless a newer local mutation is pending.
    const serverItemIds = new Set(response.items.map((item) => item.id));
    const serverRuleIds = new Set(response.rules.map((rule) => rule.id));
    const serverNotificationIds = new Set(
      response.notifications.map((notification) => notification.id),
    );

    for (const item of response.items) {
      if (outbox.has(this.entityKey(ITEM, item.id))) continue;
      items.set(item.id, item);
    }
    for (const rule of response.rules) {
      if (outbox.has(this.entityKey(RULE, rule.id))) continue;
      rules.set(rule.id, rule);
    }
    for (const notification of response.notifications) {
      if (outbox.has(this.entityKey(NOTIFICATION, notification.id))) continue;
      notifications.set(notification.id, notification);
    }
    if (response.settings && !outbox.has(this.entityKey(SETTINGS, SETTINGS_ID))) {
      settings = response.settings;
    }

    // 3. Conflicts/rejections that have no server entity mean the entity does
    // not exist on the server (for example after a server database reset).
    for (const result of orderedResults) {
      if (result.outcome === 'applied') continue;
      if (outbox.has(this.entityKey(result.entity, result.id))) continue;
      if (result.entity === ITEM && !serverItemIds.has(result.id)) {
        items.delete(result.id);
      } else if (result.entity === RULE && !serverRuleIds.has(result.id)) {
        rules.delete(result.id);
      } else if (result.entity === NOTIFICATION && !serverNotificationIds.has(result.id)) {
        notifications.delete(result.id);
      } else if (result.entity === SETTINGS && !response.settings) {
        settings = null;
      }
    }

    // 4. Build a minimal IndexedDB write plan and start it synchronously.
    const metaPut: Array<{ key: string; value: unknown }> = [
      { key: 'cursor', value: response.cursor },
      { key: 'last_synced_at', value: response.server_time },
    ];
    if (oldSettings !== settings) metaPut.push({ key: 'settings', value: settings });
    const plan: PersistPlan = {
      itemsPut: [],
      itemsDelete: [],
      rulesPut: [],
      rulesDelete: [],
      notificationsPut: [],
      notificationsDelete: [],
      outboxPut: [],
      outboxDelete: [],
      metaPut,
    };
    for (const [id, value] of items) {
      if (oldItems.get(id) !== value) plan.itemsPut!.push(value);
    }
    for (const id of oldItems.keys()) {
      if (!items.has(id)) plan.itemsDelete!.push(id);
    }
    for (const [id, value] of rules) {
      if (oldRules.get(id) !== value) plan.rulesPut!.push(value);
    }
    for (const id of oldRules.keys()) {
      if (!rules.has(id)) plan.rulesDelete!.push(id);
    }
    for (const [id, value] of notifications) {
      if (oldNotifications.get(id) !== value) plan.notificationsPut!.push(value);
    }
    for (const id of oldNotifications.keys()) {
      if (!notifications.has(id)) plan.notificationsDelete!.push(id);
    }
    for (const [key, value] of outbox) {
      if (oldOutbox.get(key) !== value) plan.outboxPut!.push(value);
    }
    for (const key of oldOutbox.keys()) {
      if (!outbox.has(key)) plan.outboxDelete!.push(key);
    }

    const nextOutbox = [...outbox.values()].sort((a, b) => a.queuedAt - b.queuedAt);
    const writePromise = this.persist(plan);

    // 5. Update in-memory signals immediately.
    this._items.set([...items.values()]);
    this._rules.set([...rules.values()]);
    this._notifications.set([...notifications.values()]);
    this._settings.set(settings);
    this._outbox.set(nextOutbox);
    this._cursor.set(response.cursor);
    this._lastSyncedAt.set(response.server_time);

    await writePromise;
  }

  private authoritativeVersionFor(result: SyncResult, response: SyncResponse): number | null {
    if (result.version != null && result.version > 0) return result.version;
    switch (result.entity) {
      case ITEM:
        return response.items.find((item) => item.id === result.id)?.version ?? null;
      case RULE:
        return response.rules.find((rule) => rule.id === result.id)?.version ?? null;
      case SETTINGS:
        return response.settings?.version ?? null;
      default:
        return null;
    }
  }

  private clearMutationBaseVersion(mutation: SyncMutation): SyncMutation {
    switch (mutation.op) {
      case 'upsert_item':
      case 'delete_item':
      case 'upsert_rule':
      case 'delete_rule':
      case 'upsert_settings':
        return { ...mutation, base_version: null };
      default:
        return mutation;
    }
  }

  rebaseMutation(mutation: SyncMutation, version: number | null): SyncMutation {
    if (version == null) return mutation;
    switch (mutation.op) {
      case 'upsert_item':
      case 'delete_item':
      case 'upsert_rule':
      case 'delete_rule':
      case 'upsert_settings':
        return { ...mutation, base_version: version };
      default:
        return mutation;
    }
  }

  // -------------------------------------------------------------------------
  // Internal outbox + persistence helpers
  // -------------------------------------------------------------------------

  private entityKey(entity: EntityKind, id: string): string {
    return `${entity}:${id}`;
  }

  private makeEntry(
    entity: EntityKind,
    entityId: string,
    baseVersion: number | null,
    mutation: SyncMutation,
    existing?: OutboxEntry,
  ): OutboxEntry {
    let queuedAt: number;
    if (existing) {
      queuedAt = existing.queuedAt;
    } else {
      const newest = this._outbox().reduce((max, entry) => Math.max(max, entry.queuedAt), 0);
      queuedAt = Math.max(Date.now(), newest + 1);
    }
    return {
      key: this.entityKey(entity, entityId),
      token: newId(),
      entity,
      entityId,
      baseVersion,
      mutation,
      queuedAt,
    };
  }

  private outboxWith(newEntries: OutboxEntry[]): OutboxEntry[] {
    const map = new Map(this._outbox().map((entry) => [entry.key, entry]));
    for (const entry of newEntries) {
      map.set(entry.key, entry);
    }
    return [...map.values()].sort((a, b) => a.queuedAt - b.queuedAt);
  }

  private setLocalOutbox(next: OutboxEntry[]): void {
    this._outbox.set(next);
    this.outboxRevision.update((value) => value + 1);
  }

  private persist(plan: PersistPlan): Promise<void> {
    return this.db.write(plan).catch((error) => {
      console.error('Kernote: IndexedDB write failed', error);
    });
  }
}
