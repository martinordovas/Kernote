---
name: kernote-offline-sync
description: Modify Kernote offline-first behavior: IndexedDB persistence, optimistic store, outbox coalescing, sync cursor/conflict handling, or service worker caching. Use when editing web/src/app/core/kernote-db.ts, kernote-store.ts, sync.service.ts, or server sync semantics.
---

# Kernote offline sync

Contract: IndexedDB is the immediate source for UI reads/writes. Signals are hydrated from it. Local mutations update signals and atomically write entity + coalesced outbox in one IndexedDB transaction. `SyncService` pushes the outbox and pulls changes after the last cursor via `/api/sync`.

## Files

- IndexedDB stores (`items`, `rules`, `notifications`, `outbox`, `meta` including cached `settings`): `web/src/app/core/kernote-db.ts`
- Optimistic state, outbox, `applySync`, `adoptLocalDataForAccount`, `resetForAnonymous`: `web/src/app/core/kernote-store.ts`
- Optional accounts / bearer token: `web/src/app/core/auth.service.ts`, `web/src/app/core/api.client.ts`
- Sync status UI (the only place sync messages appear): `web/src/app/features/settings/settings-page.ts`
- Debounce/poll/retry/backoff/cursor reset: `web/src/app/core/sync.service.ts` (transient errors retry with backoff; permanent 4xx errors stop auto-retry/polling and wait for manual Sync now, local edit, online, or re-auth)
- HTTP wrapper: `web/src/app/core/api.client.ts`
- Normalization/date helpers: `web/src/app/core/item-utils.ts`
- Server sync + write outcomes: `crates/server/src/sync.rs`
- Change feed + SQL: `crates/server/src/repo.rs`, migration `change_log` table
- Tests: `web/src/app/core/kernote-store.spec.ts`, `crates/server/tests/api.rs`
- Reference: `docs/sync-and-rules.md`
- Legacy rename compatibility: `core/legacy-storage.ts` (localStorage keys), `kernote-db.ts` (one-time copy from IndexedDB `kerno` to `kernote`), `crates/server/src/main.rs` (legacy `KERNO_*` env vars and `kerno.db` fallback).

## Sync protocol in one screen

- `GET /api/sync?since=<cursor>`: all changed items/rules/notifications/settings (latest state, including tombstones), new cursor, server time. Cursor ahead of server → 400 "cursor is ahead…" → client calls `store.resetCursorForResync()` and retries with `since=0` while keeping outbox.
- `POST /api/sync { since, mutations }`: applies mutations in order in one transaction, returns `results[mutation_index]` + pull of all changes after `since` + forced authoritative entities for conflicts/rejections.
- `base_version`: last server version the client saw; `null` for new offline entities. Mismatch/deleted/missing → `conflict` (server wins). Validation errors → `rejected` per mutation; other mutations still apply.
- Outbox key = `${entity}:${entityId}`: one pending mutation per entity. Each entry has a random `token`; edits replace the entry and token. Upsert sends the full `ItemWrite`/`RuleWrite`/`UserSettingsWrite` (settings is key `settings:settings`, strict version-checked singleton).
- Delete always writes a local tombstone + `delete_item`/`delete_rule`, using stored base version or `null` for never-acknowledged creates; the server treats null-base deletes as idempotent so a create whose response was lost cannot resurrect the entity.
- `applySync` order: resolve results against current outbox (token equality removes; token mismatch rebases base version; conflict/rejected with same token drops pending server-wins, while conflict/rejected with a newer token keeps the newer pending edit rebased onto the authoritative version or `null`; deleted-while-create-in-flight queues a compensating delete) → apply response entities unless a pending outbox entry remains → remove local entities for non-applied results with no server entity unless a newer entry is preserved → persist minimal diff to IndexedDB in one transaction → update signals immediately.
- Server single connection + transactions mean IDB writes must stay ordered: issue IDB requests synchronously before awaiting, update signals right after so UI edits cannot interleave with stale state.

## Rules for changes

1. Components never call HTTP or IndexedDB directly. They call `KernoteStore` actions or `ItemEditorService`; only `SyncService`/`AuthService` talk to `ApiClient`. Guests (no authenticated user) are local-only: never send data requests; outbox entries accumulate locally and are uploaded on first sign-in via `adoptLocalDataForAccount()` (all active notes/rules rebased to `base_version: null`, cursor reset to 0, notifications dropped). Explicit sign-out calls `resetForAnonymous()` and clears IndexedDB. `SyncService` pushes at most 500 mutations and ~1 MiB of serialized UTF-8 bytes per request (server hard limit `MAX_SYNC_REQUEST_BYTES = 16 MiB`) and follows up while the outbox is non-empty; a 401 triggers `AuthService.handleUnauthorized()`, which preserves the local cache/outbox and requires re-authentication of the same account (no re-adoption/reset) before sync resumes.
2. Every new syncable entity needs: IDB store or reuse, outbox entity kind, `applySync` handling, server change_log entry, pull arrays in `SyncResponse`, OpenAPI regeneration, docs.
3. Never mutate outbox entries in place without assigning a new `token` (in-flight detection depends on it).
4. Keep `outboxRevision` for local mutations only; `applySync` must not trigger an infinite sync loop (SyncService checks `outboxCount` after a push for follow-up).
5. Service worker (`web/ngsw-config.json`) caches only the app shell (including `/fonts/*`); never add `/api/**` to SW caching.
6. Update tests: token-mismatch rebase, conflict server-wins, tombstones, unsynced delete, compensation, and server integration sync tests.

## Verify

```bash
./scripts/generate-contract.sh      # only if API types changed
cargo test --workspace
cd web && npm test && npm run build
```
