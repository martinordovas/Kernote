import { Injectable, effect, inject, signal } from '@angular/core';

import { ApiClient, ApiRequestError } from './api.client';
import type { SyncResponse } from './api.models';
import { AuthService } from './auth.service';
import { I18nService } from './i18n.service';
import type { OutboxEntry } from './kernote-db';
import { KernoteStore } from './kernote-store';

export type SyncStatus = 'idle' | 'syncing' | 'offline' | 'error';

const DEBOUNCE_MS = 350;
const POLL_INTERVAL_MS = 15_000;
export const MAX_MUTATIONS_PER_PUSH = 500;
/** Keep client payloads well below the server's 16 MiB sync body limit. */
export const MAX_PUSH_BYTES = 1024 * 1024;

function utf8ByteLength(value: string): number {
  return new TextEncoder().encode(value).length;
}

/**
 * Select the oldest outbox entries that fit in one push request, bounded by
 * both mutation count and serialized UTF-8 payload size. The first entry is
 * always selected even if it alone exceeds the soft batch target so a single
 * large mutation can still be sent (up to the hard server limit).
 */
export function selectPushBatch(entries: readonly OutboxEntry[], since: number): OutboxEntry[] {
  const selected: OutboxEntry[] = [];
  let bytes = utf8ByteLength(JSON.stringify({ since, mutations: [] }));
  for (const entry of entries) {
    if (selected.length >= MAX_MUTATIONS_PER_PUSH) break;
    const entryBytes = utf8ByteLength(JSON.stringify(entry.mutation)) + 1;
    if (selected.length > 0 && bytes + entryBytes > MAX_PUSH_BYTES) break;
    selected.push(entry);
    bytes += entryBytes;
  }
  return selected;
}

/** Whether a sync failure is transient and worth automatic exponential retry. */
export function isRetryableSyncError(error: unknown): boolean {
  if (!(error instanceof ApiRequestError)) return false;
  return error.status === 0 || error.status === 408 || error.status === 429 || error.status >= 500;
}

/**
 * Coordinates incremental sync with the backend.
 *
 * - Local mutations trigger a short debounced push (`POST /api/sync`), so a
 *   burst of typing or checklist toggles becomes a single coalesced request.
 * - With an empty outbox it performs a lightweight cursor pull (`GET /api/sync`).
 * - One sync is in flight at a time; edits made during a push are rebased and
 *   pushed on a follow-up pass. Transient failures retry with capped
 *   exponential backoff; permanent 4xx failures stop automatic polling/retries
 *   until the user retries manually or changes/comes back online.
 * - Browser online/offline, focus, visibility, and a visible-tab poll keep the
 *   local database converging without tight polling.
 */
@Injectable({ providedIn: 'root' })
export class SyncService {
  private readonly api = inject(ApiClient);
  private readonly store = inject(KernoteStore);
  private readonly auth = inject(AuthService);
  private readonly i18n = inject(I18nService);

  private readonly _status = signal<SyncStatus>('idle');
  private readonly _online = signal(typeof navigator === 'undefined' ? true : navigator.onLine);
  private readonly _errorMessage = signal<string | null>(null);

  readonly status = this._status.asReadonly();
  readonly online = this._online.asReadonly();
  readonly errorMessage = this._errorMessage.asReadonly();
  readonly pendingCount = this.store.outboxCount;
  readonly lastSyncedAt = this.store.lastSyncedAt;

  private started = false;
  private inFlight = false;
  private rerun = false;
  private retryAttempt = 0;
  private debounceTimer: ReturnType<typeof setTimeout> | null = null;
  private retryTimer: ReturnType<typeof setTimeout> | null = null;
  private pollTimer: ReturnType<typeof setInterval> | null = null;

  constructor() {
    effect(() => {
      const revision = this.store.outboxRevision();
      if (revision > 0 && this.store.ready() && this.auth.isAuthenticated()) {
        this.scheduleSoon(DEBOUNCE_MS);
      }
    });
    // Signing in (or restoring a session) starts a sync pass; signing out stops timers.
    effect(() => {
      const userId = this.auth.user()?.id ?? null;
      if (!this.started) return;
      if (userId) {
        this.retryAttempt = 0;
        this._errorMessage.set(null);
        this.scheduleSoon(0);
      } else {
        this.clearDebounce();
        this.clearRetry();
        this.rerun = false;
        this._status.set('idle');
        this._errorMessage.set(null);
      }
    });
  }

  start(): void {
    if (this.started) return;
    this.started = true;
    if (typeof window !== 'undefined') {
      window.addEventListener('online', this.handleOnline);
      window.addEventListener('offline', this.handleOffline);
      window.addEventListener('focus', this.handleFocus);
      document.addEventListener('visibilitychange', this.handleVisibility);
      this.pollTimer = setInterval(() => {
        if (
          this._online() &&
          this._status() !== 'error' &&
          this.auth.isAuthenticated() &&
          document.visibilityState !== 'hidden'
        ) {
          void this.syncNow();
        }
      }, POLL_INTERVAL_MS);
    }
    void this.syncNow();
  }

  /** Request an immediate sync (manual button, retry, or background trigger). */
  async syncNow(): Promise<void> {
    if (!this.started) return;
    if (!this.auth.isAuthenticated()) {
      this._status.set('idle');
      return;
    }
    const userId = this.auth.user()?.id;
    if (!this._online()) {
      this._status.set('offline');
      return;
    }
    if (this.inFlight) {
      this.rerun = true;
      return;
    }
    this.clearDebounce();
    this.clearRetry();
    this.inFlight = true;
    this._status.set('syncing');

    try {
      let resyncAttempts = 0;
      for (;;) {
        if (!this.auth.isAuthenticated() || this.auth.user()?.id !== userId) {
          this._status.set('idle');
          return;
        }
        const since = this.store.cursor();
        const snapshot = selectPushBatch(this.store.outboxSnapshot(), since);
        let response: SyncResponse;
        try {
          response =
            snapshot.length > 0
              ? await this.api.push({
                  since,
                  mutations: snapshot.map((entry) => entry.mutation),
                })
              : await this.api.pull(since);
        } catch (error) {
          const cursorAhead =
            error instanceof ApiRequestError &&
            error.status === 400 &&
            /cursor/i.test(error.message) &&
            resyncAttempts === 0;
          if (cursorAhead) {
            // The server database was reset or restored behind our cursor.
            // Restart from a full snapshot while keeping the pending outbox.
            await this.store.resetCursorForResync();
            resyncAttempts += 1;
            continue;
          }
          throw error;
        }
        if (!this.auth.isAuthenticated() || this.auth.user()?.id !== userId) {
          this._status.set('idle');
          return;
        }
        await this.store.applySync(response, snapshot);
        break;
      }

      this.retryAttempt = 0;
      this._errorMessage.set(null);
      this._status.set('idle');
    } catch (error) {
      if (error instanceof ApiRequestError && error.status === 401) {
        await this.auth.handleUnauthorized();
        this._errorMessage.set(null);
        this._status.set('idle');
        return;
      }
      const message =
        error instanceof ApiRequestError ? error.message : this.i18n.t('settings.sync.syncFailed');
      console.warn('Kernote: sync failed', error);
      this._errorMessage.set(message);
      this._status.set('error');
      if (isRetryableSyncError(error)) {
        this.retryAttempt += 1;
        this.scheduleRetry();
      } else {
        // Permanent API errors (for example 413/422) cannot succeed by simply
        // resending the same outbox snapshot; wait for an explicit Sync now,
        // a local edit, reconnection, or re-authentication to retry.
        this.retryAttempt = 0;
        this.clearRetry();
      }
    } finally {
      this.inFlight = false;
      if (!this.auth.isAuthenticated()) {
        this.rerun = false;
        this._status.set('idle');
      } else if (this.rerun) {
        this.rerun = false;
        this.scheduleSoon(40);
      } else if (this._online() && this._errorMessage() === null && this.store.outboxCount() > 0) {
        // More than 500 queued mutations, edits during the push, a rebased
        // pending entry, or compensation deletes need one more pass.
        this.scheduleSoon(40);
      }
    }
  }

  private scheduleSoon(delay: number): void {
    if (!this.started || !this.auth.isAuthenticated()) return;
    if (!this._online()) {
      this._status.set('offline');
      return;
    }
    this.clearDebounce();
    this.debounceTimer = setTimeout(() => {
      this.debounceTimer = null;
      void this.syncNow();
    }, delay);
  }

  private scheduleRetry(): void {
    this.clearRetry();
    const delay = Math.min(30_000, 2_000 * 2 ** Math.min(this.retryAttempt - 1, 4));
    this.retryTimer = setTimeout(() => {
      this.retryTimer = null;
      void this.syncNow();
    }, delay);
  }

  private clearDebounce(): void {
    if (this.debounceTimer !== null) {
      clearTimeout(this.debounceTimer);
      this.debounceTimer = null;
    }
  }

  private clearRetry(): void {
    if (this.retryTimer !== null) {
      clearTimeout(this.retryTimer);
      this.retryTimer = null;
    }
  }

  private readonly handleOnline = (): void => {
    this._online.set(true);
    this._errorMessage.set(null);
    void this.syncNow();
  };

  private readonly handleOffline = (): void => {
    this._online.set(false);
    this._status.set('offline');
    this._errorMessage.set(null);
  };

  private readonly handleFocus = (): void => {
    if (this._online() && this._status() !== 'error') void this.syncNow();
  };

  private readonly handleVisibility = (): void => {
    if (document.visibilityState === 'visible' && this._online() && this._status() !== 'error') {
      void this.syncNow();
    }
  };
}
