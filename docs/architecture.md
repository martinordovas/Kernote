# Kernote architecture

> [!NOTE]
> Part of the [documentation hub](README.md). For user guides see the [Kernote Wiki](https://github.com/martinordovas/Kernote/wiki).

Kernote is a local-first system split into three layers:

```text
┌──────────────────────────── Browser (Angular 22, zoneless, Tailwind 4) ────────────────────────────┐
│  Views (Notes, Due, Labels, Rules, Notifications)                                                  │
│        │ inject signals / call actions only (never HTTP or IndexedDB directly)                     │
│  KernoteStore ── optimistic signals ── outbox (1 coalesced mutation per entity)                     │
│        │ atomic PersistPlan                 │ outboxRevision effect                               │
│  IndexedDB (items, rules, notifications,    ▼                                                      │
│             outbox, meta)             SyncService ── ApiClient ── /api/sync (GET pull / POST push) │
│  Service Worker (prod): app shell cache only; /api is never cached                                 │
└────────────────────────────────────────────────────────────────────────────────────────────────────┘
                                                   │ HTTP + JSON
┌──────────────────────────────────────────────────▼─────────────────────────────────────────────────┐
│  Axum API (kernote-server)                                                                           │
│   /api/sync  /api/items  /api/rules  /api/notifications  /api/health  /api/openapi.json           │
│        │ routes validate via kernote-core, then call shared write services in sync.rs               │
│  sync.rs ──► repo.rs ──► SQLite (single file, WAL)                                                │
│     │           ▲                                                                                  │
│     └── automations.rs (direct event rules, recurrence spawn)                                      │
│  scheduler loop ──► reminders, item_due rules, schedule rules ──► rule_runs / notifications       │
│  kernote-core: models + utoipa schemas, validation/normalization, pure rule engine                   │
└────────────────────────────────────────────────────────────────────────────────────────────────────┘
```

## Workspace layout

| Path | Responsibility |
| --- | --- |
| `Cargo.toml` | Virtual workspace with `crates/core` and `crates/server`. Future `gtk-client` / `android` crates can be added as members without touching the server crate. |
| `crates/core` | No Axum/SQLx dependencies. Shared wire models (`ToSchema`), validation/normalization, pure automation evaluation, schedule bucket math, recurrence arithmetic, message rendering. Reusable by future native clients or tooling. |
| `crates/server` | Axum router, optional-account auth (Argon2 + bearer sessions + SMTP email confirmation), SQLx SQLite pool + embedded migrations, user-scoped repositories, sync services, scheduler, background loop, OpenAPI generation, binary entrypoint. |
| `web` | Angular 22 standalone app with signals, IndexedDB, outbox sync, service worker app shell, component tests. |
| `mobile` | Flutter client (Android + iOS) speaking the same `/api/sync` protocol: hand-written Dart wire models guarded by `test/contract_test.dart`, Drift SQLite persistence, a line-for-line port of the optimistic store/outbox/`applySync` engine, sync loop, optional accounts, local reminder scheduling, Material 3 UI. |
| `openapi.json` | Generated OpenAPI 3.1 contract; served at `/api/openapi.json`. |
| `docs` | Docs hub, getting started, configuration, development, deployment, architecture, sync/rules and CI/CD references. |
| `wiki` | GitHub Wiki source pages (user guides + deployment/configuration/troubleshooting). |
| `.agents/skills` | Concise agent skills keyed to recurring changes. |
| `scripts/generate-contract.sh` | Rust → `openapi.json` → generated TypeScript types. |
| `scripts/deploy-preprod.sh` | Server-side preprod deploy (pulls a `release/**` branch, builds, swaps release atomically, runs health checks). |
| `.github/workflows/` + `.github/dependabot.yml` | GitHub Actions CI, preprod/production deploy, tagged release packaging, and dependency updates (see `docs/ci-cd.md`). |

## Backend modules

### `crates/core`

- `models.rs`: wire types for `Item`, `ItemWrite`, `Rule`, `RuleWrite`, `RuleConfig` (`RuleTrigger`, `RuleCondition`, `RuleAction`), `Notification`, `UserSettings`/`UserSettingsWrite` (`ThemePreference`, `AccentColor`), `SyncRequest`, `SyncResponse`, `SyncMutation`, `SyncResult`, errors, health. All derive `utoipa::ToSchema`.
- `validation.rs`: `normalize_and_validate()` on `ItemWrite`, `RuleWrite`, `RuleConfig`. Normalizes titles/bodies/labels/checklists, prunes label colors to labels on the item, validates/aligned weekday reminders, enforces bounds and cross-field rules. Returns normalized values so persistence and rule matching share one definition of clean data.
- `rules.rs`: pure `trigger_matches`, `condition_matches`, `evaluate_rule`, `schedule_bucket`, `due_from_now`, `next_occurrence`, `render_message`. Unit tested without a database.

### `crates/server`

- `main.rs`: CLI (`--print-openapi`, `--help`, `--version`), env config, tracing, DB connect/migrate, scheduler spawn, TCP listener, graceful `SIGINT`/`SIGTERM` shutdown (aborts scheduler and closes the SQLite pool).
- `lib.rs`: `AppState { pool, mailer, rate_limiter }` and `build_app` (routes + HTTP tracing; browser CORS is disabled by default and only enabled for exact origins listed in `KERNOTE_CORS_ORIGINS`).
- `auth.rs`: registration/login/session lifecycle, single-use hashed 24-hour email verification tokens, resend handling. Auth endpoints are throttled by `rate_limit.rs` (in-memory bounded sliding window per client IP and per account, reporting `429` + `Retry-After` via `AppError::RateLimited`). Login performs a dummy Argon2 verification for unknown emails so timing does not distinguish unknown accounts from wrong passwords. Argon2 hashing/verification runs via `tokio::task::spawn_blocking` outside database transactions, so password work never holds the single SQLite connection. Duplicate-email registration still returns `409` (documented enumeration trade-off: registration auto-signs-in new accounts, so there is no safe neutral `AuthResponse`; mitigated by rate limiting).
- `mail.rs`: `MailConfig` (environment SMTP settings), `Mailer` transports (`Smtp`, `Disabled`, in-memory test outbox), verification email template, and a small plain-SMTP client targeting Mailpit (`127.0.0.1:1025`, web UI `http://127.0.0.1:8026` via `compose.yaml`). Registration logs delivery failures instead of failing account creation; resend surfaces them as `503 email_delivery_failed`.
- `db.rs`: file pool with WAL, `synchronous=NORMAL`, foreign keys, 5s busy timeout, max one connection; in-memory helper for tests; `sqlx::migrate!("./migrations")`.
- `repo.rs`: row mapping, SELECT/INSERT/UPDATE helpers. Mutation helpers (`insert_item`, `update_item`, `soft_delete_item`, `insert_rule`, `update_rule`, `soft_delete_rule`, `insert_notification`, `set_notification_read`, `insert_settings`, `update_settings`) own `version`/timestamp bumps and `change_log` insertion. Also hosts `claim_rule_run` and `changed_settings`.
- `sync.rs`: transaction-scoped write services shared by REST and sync:
  - `upsert_item_in_tx`: conflict checks, update/insert, fire label-added rules, spawn next recurring occurrence on `-> done`, fire completion rules.
  - `delete_item_in_tx`, `upsert_rule_in_tx`, `delete_rule_in_tx`: version-checked upserts/soft deletes, idempotent deletes.
  - `upsert_settings_in_tx`: strict version-checked singleton upsert (`base_version` required whenever account settings already exist).
  - `pull`: read-only cursor snapshot + changed entities including settings.
  - `push`: validates/pushes mutations in order inside one transaction, aggregates per-mutation results, force-includes authoritative entities for conflicts/rejections (including settings), returns changes after `since`.
- `automations.rs`: `run_scheduler_tick` (reminders → due rules → schedule rules in one transaction), `spawn_next_occurrence`, direct hooks (`fire_item_completed`, `fire_labels_added`), and `execute_action` for all seven actions. Reminders with `remind_weekdays` advance `remind_at` to the next selected local weekday/time (via `next_weekday_reminder`) inside the same tick and bump the item version/change log. `spawn_scheduler` ticks immediately then every interval (`MissedTickBehavior::Skip`).
- `routes/`: `system.rs`, `auth.rs`, `items.rs`, `rules.rs`, `notifications.rs`, `sync.rs`. Each handler carries its `#[utoipa::path]` annotation next to the code. Public auth endpoints are register/login/`verify-email`; `resend-verification`, `me`, and `logout` require a bearer token. `routes/mod.rs` provides `ApiJson`/`ApiQuery` extractors that turn Axum rejections into `ApiError` JSON responses.
- `openapi.rs`: `ApiDoc` listing all paths/schemas/tags; `openapi_json()` renders once via `OnceLock`; tests verify core paths and freshness against `openapi.json`.
- `util.rs`: UTC timestamp truncation to milliseconds, fixed-width formatting `YYYY-MM-DDTHH:MM:SS.mmmZ`, parsing. Fixed-width storage strings make SQLite text comparisons chronological.

## SQLite schema

One local file (`kernote.db`, WAL mode). Five tables in `0001_initial.sql`:

### `items`

Typed columns: `id` (UUID PK), `kind` (`item`), `title`, `body`, `status` (`note|todo|done`), `pinned`, `archived`, `due_at`, `remind_at`, `remind_utc_offset_minutes`, `recurrence` (`none|daily|weekly|monthly`), `version`, `created_at`, `updated_at`, `deleted_at`.

Bound JSON columns:
- `labels_json`: array, byte bound 8192, max 20 labels × 32 chars.
- `label_colors_json`: object mapping lowercase label names to `LabelColor` (`red|orange|amber|green|teal|blue|violet|rose`), byte bound 8192, keys pruned to labels on the item.
- `remind_weekdays_json`: array of `sun|mon|tue|wed|thu|fri|sat`, byte bound 2048. `remind_utc_offset_minutes` (-840..840, local = UTC + offset) lets the scheduler preserve local weekdays and wall-clock time, including near-midnight offsets.
- `checklist_json`: array, byte bound 524288, max 100 entries × (id ≤ 64, text ≤ 500 chars).

Checks enforce enum domains, boolean flags, title/body length, at least one content field (title/body/non-empty checklist), and JSON validity/type/bounds. Partial indexes cover open/dated queries; `updated_at` is indexed.

### `rules`

`id`, `name` (1–120), `enabled`, `rule_config_json` (object, byte bound 131072), `version`, `created_at`, `updated_at`, `deleted_at`.

### `notifications`

`id`, nullable `rule_id` / `item_id`, `title`, `body`, `dedupe_key UNIQUE`, `created_at`, `read_at`, `deleted_at`. Generated only by reminders or `notify` actions.

### `rule_runs`

At-most-once firing ledger: `UNIQUE(rule_id, item_id, event_key)` with `item_id = ''` for schedule runs (SQLite treats NULLs as distinct in UNIQUE indexes).

### `users` and `sessions` (migration `0002_auth_and_ownership.sql`)

- `users`: `id` (UUID), unique lowercase `email`, optional `name`, Argon2 `password_hash`, `created_at`, `updated_at`.
- `sessions`: hashed bearer `token_hash` (PK), `user_id` (FK cascade), `created_at`, `expires_at` (30 days).
- `items`, `rules`, `notifications`, `change_log`, and `rule_runs` gained `user_id TEXT NOT NULL DEFAULT ''`; pre-account rows keep `''` and are invisible to every account. All repository functions take `user_id` and filter/check ownership.

### Label colors and weekday reminders (migration `0003_label_colors_and_weekday_reminders.sql`)

Adds `label_colors_json`, `remind_weekdays_json`, and `remind_utc_offset_minutes` to `items`. Existing items default to `{}` / `[]` / `NULL`, preserving previous behavior.

### Email confirmation (migration `0004_email_verification.sql`)

Adds `users.email_verified_at` (existing accounts backfilled to `created_at` so they stay confirmed) and `email_verification_tokens(token_hash PK, user_id FK cascade, created_at, expires_at)`. New accounts start unverified; registering issues a single-use 24-hour token, stores only its SHA-256 hash, and emails the link `${KERNOTE_PUBLIC_URL}/verify-email#token=...`. The token is in the URL fragment so browsers never send it to servers, Nginx access logs, or Referer headers (the page also clears the fragment/legacy query token from the address bar, and Nginx disables access logging for `/verify-email`). Confirming sets `email_verified_at` and deletes the user's tokens; resending replaces pending tokens. Sign-in remains allowed while unconfirmed, and `UserPublic.email_verified` drives the pending/confirmed UI.

### Account settings (migration `0005_user_settings.sql`)

Adds `user_settings(user_id PK FK cascade, theme, accent, version, updated_at)` as a per-account singleton for synced appearance preferences. The migration also rebuilds `change_log` to allow `entity = 'settings'` while preserving existing `seq` values and the `sqlite_sequence` counter.

### `change_log`

`seq INTEGER PRIMARY KEY AUTOINCREMENT`, `entity` (`item|rule|notification|settings`), `entity_id`, `changed_at`. Indexed by `(entity, entity_id, seq)` and `seq`. All mutation helpers append one row per change; sync pulls rows whose `entity_id` has any log entry with `seq > since`. Settings uses the fixed `entity_id = 'settings'`.

### Connection model

The server pool uses **one connection**. HTTP handlers and the scheduler therefore serialize at the connection; there is no `SQLITE_BUSY_SNAPSHOT` upgrade race within the process, and a batch sync transaction cannot interleave with a scheduler tick. WAL still provides crash-safe durability and lets external read-only tools inspect the file. For a personal local app this is simpler and fast (microseconds–low milliseconds per transaction).

### Schema evolution

Migrations are embedded in the binary. Never edit a migration that has been applied to a real database; add `NNNN_name.sql`. `sqlx` records checksums in `_sqlx_migrations`. See `.agents/skills/kernote-migrations/SKILL.md`.

## OpenAPI contract flow

```text
Rust models + handler annotations
        │  cargo run -p kernote-server -- --print-openapi
        ▼
openapi.json  ──►  GET /api/openapi.json
        │  npm run generate:api  (openapi-typescript)
        ▼
web/src/app/core/api.types.ts   (generated, never hand-edited)
        │  type aliases
        ▼
web/src/app/core/api.models.ts  (hand-written aliases)  ──►  ApiClient, store, components
```

- `scripts/generate-contract.sh` does the whole pipeline and validates JSON before replacing `openapi.json`.
- `crates/server/src/openapi.rs` test fails if `openapi.json` differs from the generated document.
- `web npm run check:api` fails if `api.types.ts` is stale.
- `SyncRequest`/`SyncResponse`/`SyncMutation` and rule payloads are typed from the generated schemas; no duplicated contract interfaces exist in the frontend.

## Scheduler and automation runtime

`spawn_scheduler(pool, interval)` runs one tick immediately and then each interval. One tick is one transaction:

1. **Reminders**: open, non-archived items with `remind_at <= now` get a notification keyed `reminder:<item_id>:<remind_at>`, so each reminder timestamp notifies once. When `remind_weekdays` is non-empty, the same tick advances `remind_at` to the next selected local weekday/time (strictly after `now`) and updates the item (new version + change-log entry) so the next occurrence is synced to clients; weekly reminders repeat indefinitely until cleared/completed/archived. Moving `remind_at` later enables a new notification; completing/archiving suppresses it.
2. **Due rules**: open, non-archived items with `due_at <= now`, evaluated against enabled `item_due` rules in rule creation order. Each firing claims `rule_runs(rule_id, item_id, "due:<due_at>")`. A `reschedule` action changes `due_at`, so subsequent due rules for that item in the same pass see it as no longer due.
3. **Schedule rules**: for each enabled `schedule` rule, bucket = `floor(unix_seconds / (every_minutes * 60))`; claim `schedule:<bucket>` with `item_id = ''`; execute. A rule fires at most once per bucket, and missed buckets are not replayed.

Completion and label-added rules execute inside the direct write transaction (`upsert_item_in_tx`), not in the scheduler, so clients receive rule side effects in the same sync response. Actions never recursively fire completion/label triggers. See `docs/sync-and-rules.md` for the rule DSL and dedupe keys.

## Frontend architecture (`web/`)

### Runtime bootstrap

`app.config.ts`:
- `provideHttpClient()`, `provideRouter(routes, withComponentInputBinding(), withInMemoryScrolling(...))`, and `{ provide: TitleStrategy, useClass: KernoteTitleStrategy }` (route `title` values are dictionary keys such as `titles.notes`).
- `provideServiceWorker('ngsw-worker.js', { enabled: !isDevMode(), registrationStrategy: 'registerWhenStable:30000' })`.
- `provideAppInitializer`: resolves `ThemeService`, `I18nService`, `BrowserNotificationService`, `AuthService`, `KernoteStore`, `SyncService`, and `SettingsSyncService` synchronously; sets `<html lang>` and the meta description from the dictionary; awaits `store.init()` (IndexedDB hydration), then calls `settingsSync.start()`, `sync.start()`, and validates any stored session (`AuthService.validateSession()`).
- DM Sans Variable (SIL OFL) is self-hosted from `web/public/fonts/dm-sans-latin*.woff2` with explicit `@font-face` rules at the top of `src/styles.css` (license in `web/public/fonts/DM-SANS-LICENSE.txt`); `font-family` is set on `html`, `body`, and inherited by form controls. `angular.json` only loads `src/styles.css`.

### Core services (`web/src/app/core`)

| File | Role |
| --- | --- |
| `api.types.ts` | Generated from `openapi.json`. |
| `api.models.ts` | Type aliases over generated schemas. |
| `api.client.ts` | `pull(since)` / `push(request)` via `HttpClient`; maps `HttpErrorResponse` to `ApiRequestError` with localized status/code/message. |
| `kernote-db.ts` | IndexedDB `kernote` v1: `items`, `rules`, `notifications` (keyPath `id`), `outbox` (keyPath `key`), `meta` (keyPath `key`, including `cursor`, `last_synced_at`, and cached account `settings`). Atomic `write(PersistPlan)` starts IDB requests synchronously. On first open it copies any legacy `kerno` IndexedDB once (marker in `meta`) and deletes the old DB. Falls back to in-memory if IndexedDB is unavailable. |
| `i18n.service.ts` + `src/app/i18n/en.json` | Flat-key JSON dictionary for all UI strings, `t(key, params)` interpolation, localized date/duration/rule summaries. New languages = another JSON dictionary registered in `DICTIONARIES`. Route `title` values are keys resolved by `title.strategy.ts`. |
| `theme.service.ts` | System-first light/dark preference (`system` writes no `data-theme`; `light`/`dark` override stored in `localStorage` under `kernote.theme`) and dynamic `theme-color` meta. Exposes `onChange` for local user edits and `applySynced` for account settings without echo-queueing. |
| `settings-sync.service.ts` | Bridges `ThemeService` and `KernoteStore`: local theme/accent edits call `setSettings()` (optimistic meta write + coalesced `upsert_settings` outbox mutation); synced account settings are applied to the UI/localStorage; seeds local preferences on first authenticated launch. |
| `search.service.ts` | Global notes/labels search query shared by the top app bar and Notes page. |
| `auth.service.ts` | Optional accounts: cached user + bearer token, register/login/logout, email verification/resend, `validateSession`, 401 handling (preserves local cache/outbox and remembers the account for re-authentication), auth dialog state, guest-data adoption on first sign-in. |
| `browser-notification.service.ts` | Opt-in Web Notifications API bridge: permission signal, `enable()`, `sendTest()`, and an effect that shows native notifications for fresh unread notifications arriving via sync (service worker `showNotification` with `new Notification` fallback). |
| `kernote-store.ts` | Signals + optimistic actions + outbox coalescing + `applySync(response, pushed)`. |
| `sync.service.ts` | Single-flight sync loop, 350ms debounce after local mutations, 15s visible-tab poll, focus/visibility/online triggers, exponential retry for transient failures only (2s→30s cap; permanent 4xx errors stop auto-retry/polling and surface error detail in Settings), cursor-ahead auto full-resync, and outbox batching by 500 mutations/~1 MiB UTF-8 bytes under the 16 MiB server body limit. |
| `item-utils.ts` | Normalization mirroring Rust validation (including code-point truncation and well-formed Unicode sanitization), local datetime input helpers, schedule anchors, action/trigger helpers. All display formatting and rule summaries live in `I18nService`. |
| `editor.service.ts` | Global item editor state (`openNew(prefill)`, `openEdit(item snapshot)`, `close()`). |

### IndexedDB stores and signals

- Signals (`_items`, `_rules`, `_notifications`, `_outbox`, `_cursor`, `_lastSyncedAt`) are the reactive UI source after boot; IndexedDB is the durable source across reloads.
- Every local action computes new optimistic state and calls `db.write(plan)` atomically for entity + outbox (and possibly deletes/meta) before any network request. `db.write` opens the transaction and issues requests synchronously; signals update immediately after.
- `outbox` has one entry per entity key (`item:<uuid>`, `rule:<uuid>`, `notification:<uuid>`, `settings:settings`) with a random `token`, entity, entityId, `baseVersion`, generated `SyncMutation`, and monotonic `queuedAt` (preserves push order).
- `outboxRevision` increments only on local outbox changes, driving `SyncService` debounce. `applySync` never bumps it (avoids sync loops); `SyncService` schedules a follow-up pass if pending entries remain after a push.

### Local actions

- `createItem`/`replaceItem`/`deleteItem`, convenience actions `toggleDone`, `togglePin`, `toggleChecklistEntry`, `setArchived`. Creating/editing normalizes locally, sets `version: 0` for new items (server version otherwise), updates `updated_at`, and queues `upsert_item` with `base_version` from the existing outbox entry or the item's server version (`null` for new).
- Deleting any entity writes a local tombstone and queues `delete_item`/`delete_rule` with the stored base version, or `base_version: null` for never-acknowledged creates (the server treats this as an idempotent delete, preventing resurrection after a lost create response).
- Rule actions mirror items (`createRule`, `updateRule`, `toggleRuleEnabled`, `deleteRule`).
- Notifications mark read/unread locally and queue `mark_notification_read`; mark-all loops the unread list (each entry coalesces independently).
- `setSettings(theme, accent)` updates cached `UserSettings` in meta and queues/coalesces `upsert_settings` with the server `base_version` (or `null` for local-only settings). On sign-in, `adoptLocalDataForAccount()` also seeds the local device preferences with `base_version: null`; strict server conflict resolution lets existing account settings win.

### Applying a sync response (`applySync`)

1. Snapshot current maps from signals.
2. Resolve `response.results` by `mutation_index` against the pushed snapshot and the *current* outbox:
   - `applied` + matching token → remove pending entry; response entity applies.
   - `applied` + token mismatch (edited during flight) → keep newer optimistic entity, rebase pending mutation's `base_version` to `result.version`, response entity is skipped.
   - `applied` + pending missing (new local entity hard-deleted during flight) → queue a compensating delete at `result.version`; response entity is skipped.
   - `conflict`/`rejected` + same token (or notification) → drop pending entry; server state wins.
   - `conflict`/`rejected` + newer token → keep the newer optimistic entity and pending entry, rebase `base_version`/mutation onto the authoritative server version (or `null` if the entity is absent), and push the newer edit on the next pass.
3. Apply response arrays and `response.settings` unless an outbox entry remains for that entity key.
4. For conflict/rejected results whose entity is absent from response arrays, delete the local entity (server does not have it) unless a newer pending outbox entry is preserved for that entity; a settings rejection without authoritative settings clears the cached singleton.
5. Diff old vs new maps, write only changed entries/deletes + outbox + meta (`cursor`, `last_synced_at`) in one IndexedDB readwrite transaction.
6. Update signals; await IDB completion.

### Views and components

- `app.html` / `app.ts` (Keep-inspired Material 3 shell): brand uses `web/public/logo.svg` (same mark as `favicon.svg` and the manifest icon).
  - Slim single-row top app bar: brand, centered horizontal navigation tabs on desktop (Notes, Due & reminders, Labels, Automation rules, Settings; short labels between `md` and `lg`), notification bell with unread badge, and account control (guest “Sign in” button or avatar opening the account dialog). **No sync state or sync button in the chrome**; sync lives only in Settings.
  - Desktop search is a **floating pill dock** at the bottom center (`#global-search`), like the bottom-right “New note” FAB; mobile uses a search icon that expands into a top-bar search row. No lateral sidebar, so all pages share a centered `max-w-6xl` column and symmetric padding. Mobile keeps the 5-tab bottom navigation bar.
  - Motion: `.page-enter`, staggered `.notes-grid > *` card entrances, `.backdrop-enter` / `.dialog-enter` / `.sheet-enter` overlays with matching `.backdrop-exit` / `.dialog-exit` / `.sheet-exit` closing animations, `.fab` entrance, check/badge pops, `.list-enter` for inserted rows, `.collapse`/`.collapse-open` animated expanding sections (grid-row interpolation), `.collapse-enter` for conditional editor fields, `.menu-closing` for select/date popovers, and `prefers-reduced-motion` overrides. Shared JS unmount timings live in `ui/motion.ts`; dialogs delay parent removal until their exit animation completes.
  - Global extended FAB “New note” (`ItemEditorService.openNew()`) shown only on note-list routes (`/notes`, `/due`, `/labels`), hidden on Rules and Settings.
- `features/notes/notes-page.ts`: URL-driven filters (`?label=`, `?archived=1`), horizontally scrollable filter chips, active notes pinned-first then updated desc in a masonry/column grid (`.notes-grid`: 1 column mobile, 2 from `md`, 3 from `2xl`), animated collapsible Completed section (`.collapse`), tonal empty states. Search comes from the global search dock on desktop or the expanding top-bar search on mobile.
- `features/notes/quick-capture.ts`: elevated rounded composer; textarea + action row that becomes a clean 2×2 chip grid above a full-width Save button on mobile and a single chip row with right-aligned Save from `sm` up; animated inline tonal panels for Task, Reminder, Checklist, Labels. Uses `app-date-time-field` plus `app-weekday-picker` for reminders and `app-label-color-picker` rows for label colors. Ctrl/Cmd+Enter saves. Pending labels/checklist drafts fold into the payload. No title required; new notes start as notes unless marked Task/Reminder/dated.
- `features/notes/item-card.ts`: Keep-style tonal card. Checkbox only for `todo|done`; title/body button opens editor; inline checklist preview (4 + more); rounded badges for due/reminder (with weekday repetition summary)/recurrence/labels; label badges use the derived per-label color; pin button.
- `features/notes/item-editor.ts`: Material dialog/bottom sheet (`rounded-[28px]`) for new and existing notes, editing title, body, status (segmented), due, reminder, weekday-repetition toggles, recurrence (`app-select-field`), colored labels (`app-label-color-picker`), checklist entries, pin, archive, and delete confirmation. Auto-promotes to `todo` when a date is set, disables Note while dates exist, clears recurrence when dates are cleared. Saving a changed label color propagates it to every local item with that label via `KernoteStore.applyLabelColor`.
- `ui/select-field.ts`: Material select trigger + listbox rendered with the native Popover API (`popover="manual"`) in the top layer so menus are never clipped by dialog scroll containers or transformed ancestors. Supports keyboard arrows/Home/End/Enter/Escape, outside-click, and viewport-aware placement.
- `ui/date-time-field.ts`: custom Material date/time picker (calendar month navigation, today shortcut, 24h hour/minute inputs, clear/done actions) using the local `YYYY-MM-DDTHH:mm` string value format. Replaces all native `datetime-local` inputs on desktop and mobile.
- `ui/weekday-picker.ts`: seven weekday toggle chips for repeating reminders; used with the `remind_weekdays` item field.
- `ui/label-color-picker.ts`: colored label badge plus inline 8-color palette + "No color" option; emits `LabelColor | null`.
- `features/due/due-page.ts`: open dated notes grouped Overdue / Today / Upcoming, earliest first, 30s clock refresh. Grouping uses `due_at ?? remind_at`, so a reminder that already fired does not make a task due tomorrow look overdue; items with only a past reminder are overdue.
- `features/labels/labels-page.ts`: label cards (2-column grid on `sm+`) derived from non-archived notes with counts and colored label badges; links to `/notes?label=...`.
- `features/rules/rules-page.ts` + `rule-editor.ts`: tonal rule cards with summaries from `I18nService.ruleConfigSummary`, Material switch, edit/delete confirmation; Material dialog editor covers all triggers/conditions/actions with schedule-aware action options and validation using the custom `app-select-field` listbox.
- `features/notifications/notifications-panel.ts`: Material side sheet listing notifications newest first, unread styling, per-item toggle and “Mark all read”.
- `features/settings/settings-page.ts` (`/settings`): the only place sync messages are shown. For signed-in users: debounced sync tone (`SYNC_STATUS_DELAY_MS = 1500ms`, so fast syncs never flash “Syncing…”), last-synced/error detail, and “Sync now”; for guests: a sign-in prompt. Also Appearance (System/Light/Dark theme + five accent palettes persisted via `ThemeService` and synced to signed-in accounts through the outbox; theme segmented control and accent row span the full card content width), Browser notifications (Off/Enabled/Blocked/Not supported, Enable/Test actions), Language row, and a collapsed **Developer tools** disclosure (storage stat tiles, IndexedDB status, local JSON backup export, OpenAPI contract link). A minimal version line sits at the bottom, generated at build time by `web/scripts/generate-version.mjs` from an exact git tag, a `release/X.Y.Z` branch, or `package.json`; no developer/architecture explanations appear in normal UI.
- `features/auth/auth-dialog.ts`: bottom-sheet/dialog with Sign in / Create account tabs, client-side validation, localized error mapping, and (when signed in) account summary with email confirmation status + resend action + Sign out (flushes pending sync first, refuses to discard unsynced changes). After registration the dialog stays on the account view so the pending confirmation notice is visible. The optional name field and inline error are persistent `.collapse` panels so the card grows/shrinks smoothly when switching to Create account; login/sign-out close keeps the initiating view visible during the exit animation. Rendered from the app root (not inside animated page containers) so fixed positioning is never affected by page transforms.
- `features/auth/verify-email-page.ts` (`/verify-email#token=...`): landing page for confirmation links; reads the token from the fragment (legacy query-string fallback), strips it from the address bar, posts it to `/api/auth/verify-email`, refreshes the session when signed in, and shows loading/success/invalid/error states with a link back to notes.
- `ui/icon.ts`: inline rounded 24×24 stroke icon component, including new icons for settings, theme, language, storage, download, info, search navigation, and contrast.

### Styling and accessibility

- Tailwind CSS 4 via `.postcssrc.json` (`@tailwindcss/postcss`) and `@import 'tailwindcss'` in `styles.css`.
- **Material 3 tokens**: CSS custom properties in `:root` use `light-dark()` with `color-scheme: light dark`; `@theme inline` exposes semantic utilities (`bg-surface`, `bg-surface-lowest`, `bg-surface-low`, `bg-surface-container`, `text-on-surface`, `text-on-surface-variant`, `bg-primary`, `bg-primary-container`, `bg-secondary-container`, `bg-error-container`, `border-outline-variant`, …). Components never use fixed stone/emerald/red palette classes. Fixed label-badge palette tokens (`--label-red-bg/fg`, etc.) are accent-independent so label colors stay distinguishable; `.label-chip[data-label-color]` and `.label-color-swatch[data-label-color]` consume them.
- **Custom controls**: `.select-menu`, `.date-picker-panel`, `.select-option`, `.calendar-day`, `.time-input`, `.label-color-option`/`.label-color-swatch` styles live in `styles.css`; pickers/menus use native `popover="manual"` and inline fixed positioning computed from the trigger rect, with `menu-enter` animation and `prefers-reduced-motion` overrides.
- **Automatic dark mode + accents**: `system` preference leaves `data-theme` unset so `prefers-color-scheme` selects the dark values; `ThemeService` can set `data-theme="light"|"dark"` (`kernote.theme`) and `data-accent="blue|violet|rose|amber"` (`kernote.accent`, removed for default emerald) to override primary/secondary/tertiary tokens plus the full surface ramp (`surface`, `surface-lowest/low/container/high/highest`), on-surface/outline tones, and card/input/badge backgrounds per device. Both are pre-applied before first paint by the external `public/theme-init.js` script loaded from `index.html` (external so CSP can use `script-src 'self'` without inline-script exceptions). Elevation shadows adapt for dark surfaces; the status bar `theme-color` meta tracks the effective theme and active accent.
- **DM Sans Variable** (open-source geometric sans, SIL OFL, chosen for a friendly Keep-like feel instead of Roboto) is self-hosted from `web/public/fonts/dm-sans-latin*.woff2` via explicit `@font-face` rules in `styles.css`; no font package or external CDN. `html`, `body`, and form controls all use `var(--app-font)` so the bundled font overrides system fonts. The service worker precaches `/fonts/*` alongside the app shell so offline reloads keep the typography.
- Shared component classes: rounded-full Material buttons (`btn-primary`, `btn-tonal`, `btn-secondary`, `btn-ghost`, `btn-text`, `btn-danger`), `icon-btn`, filled `field`/`search-field`, `card`/tonal surfaces, Material filter `chip-*`, rounded `badge-*`, `label-chip`, top-nav/tab navigation (`top-nav-link*`, `tab-link*`), `fab`, `icon-tile*`, `elevation-*`.
- Layout/responsive: header and main share a centered `max-w-6xl` container with `px-4 sm:px-6`; the header is a single 64px row `1fr / auto / 1fr` (brand, centered tabs on desktop, actions). Desktop floating search dock is bottom-centered at `min(32rem, calc(100% - 22rem))`, leaving room for the FAB; page columns (Due, Labels, Rules, Settings) are centered `max-w-3xl` containers and Notes fills the centered main width; cards use a masonry column grid on wide screens; mobile bottom nav reserves `pb-36` (desktop `md:pb-28`) for search/FAB clearance; dialogs become bottom sheets with 28px top radius.
- Keyboard/AT: skip link, semantic landmarks/headings, visible primary focus outlines, `aria-pressed` toggles, `role="switch"` rule switches, labeled icon buttons, `role="alert"` errors, Escape closes dialogs, body scroll lock while overlays are open.
- All visible text, aria-labels, placeholders, native dialog errors, sync error messages, browser titles, and empty states come from `src/app/i18n/en.json`. Only the brand name “Kernote” and the “99+” badge are literal.

## Key trade-offs and known limits

- **Server-wins conflicts.** Optimistic concurrency protects against silent overwrites; a conflicted local edit is discarded in favor of the server entity. There is no merge UI.
- **Production HTTP hardening.** `scripts/deploy-preprod.sh` generates `/etc/nginx/snippets/kernote-security-headers.conf` with a CSP (`script-src 'self'`; `style-src 'self' 'unsafe-inline'` for Angular component styles), `X-Content-Type-Options`, `X-Frame-Options`, `Referrer-Policy`, `Permissions-Policy`, and HSTS, and includes it in every Nginx location that sets its own `Cache-Control`. Angular production builds disable critical-CSS inlining (`optimization.styles.inlineCritical = false` in `web/angular.json`) because its generated stylesheet loader is an inline script that the CSP blocks; `npm run build` fails if `index.html` contains inline scripts. CORS is off unless `KERNOTE_CORS_ORIGINS` lists exact allowed origins (same-origin production behind Nginx needs none).
- **Rename compatibility (Kerno → Kernote).** Legacy `KERNO_*` env vars and a sibling `kerno.db` are accepted by the server; legacy localStorage keys (`kerno.theme`, `kerno.accent`, `kerno.auth.token`, `kerno.auth.user`) migrate on read in `legacy-storage.ts`/`theme-init.js`; IndexedDB `kerno` copies into `kernote` once. Migration `0001_initial.sql` is untouched for checksum compatibility (its header comment still says Kerno).
- **Optional accounts, not full identity.** Argon2 password hashing and opaque 30-day bearer sessions stored hashed in SQLite; email confirmation uses single-use hashed 24-hour tokens sent over SMTP (Mailpit locally), but sign-in is not blocked while unconfirmed. Auth endpoints are rate-limited in memory (per client IP from proxy headers and per account; defaults: login 10/15 min per account and 30 per IP, register 10 per IP, verify 30 per IP, resend 3 per account and 10 per IP). Login does a dummy Argon2 check for unknown emails, so wrong-password and unknown-account timings are comparable. Duplicate registration returns an explicit `409` (accepted trade-off while registration auto-signs-in; mitigated by rate limiting) — a neutral "check your email" flow would remove that oracle. No password reset or OAuth yet. Guests are local-only (zero anonymous rows on the server); sign-out clears local cached account data. Cross-origin browser access is disabled by default and restricted to the `KERNOTE_CORS_ORIGINS` allowlist; production Nginx adds CSP and security headers.
- **One action per rule.** Rules are intentionally simple (`trigger -> AND conditions -> one action`). Multiple rules can share a trigger to compose behavior.
- **Scheduler resolution.** Reminders/rules fire on the next tick (default 15s, configurable). Web notification visibility also depends on the 15s poll or focus/manual sync. There is no push/WebSocket channel yet.
- **At-most-once ledger growth.** `rule_runs` grows one row per schedule bucket or due timestamp; rows are tiny and never pruned automatically because due dedupe depends on them.
- **Schedule buckets are epoch-aligned**, not wall-clock aligned: an `every_minutes = 1440` rule fires at 00:00 UTC, not local midnight.
- **Recurrence is calendar-simple.** Daily = +24h, weekly = +7d, monthly = `checked_add_months(1)` (day clamping per chrono); next dates are always after both the previous base and now.
- **No offline shell in dev mode.** Service worker is disabled under `isDevMode`; test offline reload with the production build served over HTTP(S) (not `file://`).
- **API base URL is `/api`.** Dev uses `proxy.conf.json`; production needs a reverse proxy/static host forwarding `/api`.
- **API extractor errors** (malformed JSON, wrong query/body types, missing/unsupported Content-Type, oversized bodies) are wrapped by `ApiJson`/`ApiQuery` and return the documented `ApiError` JSON; `SyncMutation` entries are parsed individually so one malformed mutation is `rejected` without aborting the batch.

## Adding future clients

- Rust GTK client: add a workspace member (e.g. `crates/gtk-client`) depending on `kernote-core` for models/validation/rule summaries; talk to the same `/api/sync` protocol or share the database read-only. No server or contract breakage needed.
- Android/native client: implement the same cursor + outbox semantics against `openapi.json`; entity IDs are client-generated UUIDs, timestamps are UTC RFC 3339.
- New endpoints/models: follow `.agents/skills/kernote-api-contract/SKILL.md` and regenerate the contract.

## Flutter mobile client (`mobile/`)

The Flutter app is a second client for the same contract. It was built as a
faithful port of the web client's offline engine so both apps behave
identically against one server:

- **Wire models are hand-written Dart** (`mobile/lib/core/models/`), not code
  generated. `test/contract_test.dart` pins them to `openapi.json`: enum
  values, serialization key sets, required fields, mutation ops, and rule
  trigger/action type tags. A Rust contract change breaks `flutter test` until
  the Dart models catch up (the same freshness guarantee `npm run check:api`
  gives the web app). Generators for OpenAPI 3.1 → Dart were evaluated and
  rejected for their uneven 3.1 support; the sync surface is small enough that
  hand-written models plus the contract test are cheaper and more honest.
- **Persistence** mirrors IndexedDB with a Drift/SQLite database
  (`mobile/lib/core/db/`): one JSON row per entity (items, rules,
  notifications), one row per outbox entry keyed `entity:id`, and a meta
  key/value table for `cursor`, `last_synced_at`, and cached account settings.
  `KernoteDb.write(PersistPlan)` applies puts/deletes in one transaction.
- **`KernoteStore`** (`mobile/lib/core/store/`) is a line-for-line port of the
  web store: same optimistic actions, same outbox coalescing with `queuedAt`
  ordering and in-flight `token` checks, same `applySync` resolution (applied +
  token mismatch rebasing, compensating deletes, conflict/rejected server-wins,
  cursor reset recovery, guest adoption, sign-out reset). Store tests port the
  web `kernote-store.spec.ts` scenarios.
- **`SyncService`** (`mobile/lib/core/sync/`) ports the web sync loop:
  350 ms debounce on local mutations, 15 s poll while resumed, single-flight
  with reruns, 500-mutation / ~1 MiB push batches, transient-only exponential
  backoff (2 s → 30 s), cursor-ahead resync, and `connectivity_plus` /
  lifecycle triggers. Status is surfaced only in Settings.
- **Auth** (`mobile/lib/core/auth/`) stores the opaque bearer token and cached
  user in Keychain/Keystore (`flutter_secure_storage`), supports
  register/login/logout, guest adoption on first sign-in, account-mismatch
  rejection, and 401 recovery that preserves the cache and outbox. Email
  confirmation supports resend plus pasting the `#token=...` value from the
  web-style confirmation link (no mobile deep link is registered yet).
- **Reminders are scheduled on-device** (`mobile/lib/core/notifications/`):
  after every store change or sync, the next `remind_at` of each open,
  non-archived item becomes a local OS notification (weekly reminders repeat
  by weekday/time). Fresh server notifications arriving via sync are shown
  immediately. The planner (`planReminders`) is pure and unit-tested; plugin
  failures degrade to in-app behavior only.
- **Appearance** mirrors the web tokens: system/light/dark theme and the five
  accent palettes, stored in device preferences and synced through the account
  settings singleton (local edits queue `upsert_settings`; synced values are
  applied without echo).
- **Server URL** is user-editable in Settings (Kernote is self-hosted; the web
  app assumes same-origin `/api`). Defaults: `http://10.0.2.2:8787` on the
  Android emulator, `http://localhost:8787` elsewhere. Plain-HTTP local
  servers are allowed via `usesCleartextTraffic` (Android) and an ATS
  exception (iOS).
- **CI** adds a `mobile` job (`flutter analyze`, `flutter test`, debug APK
  build on ubuntu-latest). iOS builds need macOS/Xcode and are out of scope
  for CI; the Dart code and project files are platform-complete.
- Known v1 limits: no push channel (reminder delivery depends on on-device
  scheduling until the server gains one), no email deep link, and no iOS CI.
