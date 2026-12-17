# Kernote

Kernote is a lightweight, fast, **offline-first** app that unifies quick notes (zero-friction capture, like Google Keep) with exact reminders, tasks, and simple automation rules. It runs locally with a single SQLite file: no external APIs or cloud services. Optional accounts add sync, and account confirmation emails are delivered through a local Mailpit container (`compose.yaml`) by default.

Phase 1 contains the **Rust + SQLite backend** (with a generated OpenAPI contract) and the **Angular + Tailwind CSS** web client. Native GTK and Android clients are intentionally out of scope for now; the workspace and contract are laid out so they can be added as separate workspace members later.

All application code, SQL migrations, OpenAPI schemas, docs, and agent skills are in English.

## What works

- **One unified Item** — a note, todo, and reminder on the same record. No duplicated note/task copies. Quick capture by default; optional title, body, checklist, colored labels (8 badge colors), due date, reminder, weekday-repeating reminders, recurrence, pin, and archive.
- **True offline-first web client** — IndexedDB is the immediate source of truth; writes update the UI optimistically, are coalesced into one pending mutation per entity, and sync incrementally through `GET/POST /api/sync` (`since=<cursor>`).
- **Incremental sync with soft delete** — monotonic change cursor, per-entity `version` optimistic concurrency, tombstones, conflict resolution, and cursor-reset recovery when the server database is replaced.
- **Exact reminders + background automation** — the server scheduler fires in-app reminder notifications (including weekly reminders on chosen weekdays; after each firing it advances the item to the next selected weekday and syncs the new timestamp), `item_due` rules, and periodic `schedule` rules even when no browser tab is open. Completion and label rules run synchronously in the same transaction as the write.
- **Declarative rules** — `trigger -> condition -> action` stored as validated JSON, with a rule editor UI and human-readable summaries.
- **OpenAPI as contract** — `utoipa` generates `openapi.json`; `openapi-typescript` generates `web/src/app/core/api.types.ts`; a Rust test fails if the exported contract is stale.
- **Keep-inspired Material 3 UI** — custom SVG app mark (`web/public/logo.svg` + `favicon.svg`: minimal palette-colored notebook card with a bold K), rounded composer, masonry note grid, tonal emerald palette, centered top navigation bar (tabs) + centered search on desktop, 5-tab navigation bar on mobile, extended “New note” FAB, and 44px touch targets. Custom Material date/time pickers, select menus, weekday toggles, and label color pickers replace native browser controls. **DM Sans Variable** (SIL OFL) is served from bundled `/fonts/*.woff2` files with explicit `@font-face` rules so it always overrides system fonts and works offline.
- **Browser notifications (opt-in)** — Settings → Browser notifications requests Web Notifications permission and shows native notifications for reminders/rule notifications that arrive while the app runs, plus a “Send test notification” button. The in-app bell panel keeps working regardless.
- **Automatic dark mode + accent palettes + Settings** — follows the system `prefers-color-scheme` automatically, with optional System / Light / Dark override and five accent palettes (Emerald, Ocean, Violet, Rose, Amber) in Settings — each palette retints surfaces/background, cards, input containers, primary/secondary/tertiary tokens, badges, and the browser `theme-color`. Appearance preferences are synced to the signed-in account through the same offline outbox as notes/rules. Settings is also the single home for sync status/errors (debounced so fast syncs never flash), browser notifications, language, and a collapsed Developer tools section. Sync messages never appear in the main chrome.
- **Optional accounts with email confirmation** — guests can use Kernote locally (IndexedDB only; nothing is written to the server). Sign in or create an account from the navbar to sync notes, rules, and appearance settings; guest data/preferences are adopted into the account on first sign-in, and signing out clears the local account cache. Creating an account sends a confirmation link (viewable in Mailpit at `http://127.0.0.1:8026`); opening it confirms the email via `/verify-email`, and the account dialog shows pending/confirmed status plus a resend action. Passwords use Argon2; sessions are opaque bearer tokens (30 days) and all data is isolated per account.
- **Keep-inspired layout with floating search** — slim single-row top bar with centered tabs, floating search dock at the bottom on desktop, mobile search in the top bar, 5-tab mobile navigation, and subtle page/card/dialog animations, smooth expand/collapse transitions for inline panels and disclosure cards, and `prefers-reduced-motion` overrides.
- **Dictionary-driven language** — every user-facing string lives in `web/src/app/i18n/en.json` and is rendered through `I18nService` (`t('key', params)`). Adding a language means adding another JSON dictionary with the same keys.

## CI/CD

GitHub Actions validates pushes and pull requests targeting `develop`, `main`,
and `release/**`, automatically deploys preprod after successful
`release/**` CI, prepares production deployment behind environment secrets, and
packages tagged `v*` releases. See [`docs/ci-cd.md`](docs/ci-cd.md) for workflow
triggers, required secrets/variables, and branch flow.

## Repository layout

```text
Kernote/
├── AGENTS.md                     # token-efficient guide for coding agents
├── Cargo.toml                    # Rust workspace: crates/core + crates/server
├── Cargo.lock
├── compose.yaml                  # local Mailpit (SMTP 1025 + web inbox 8026)
├── openapi.json                  # generated OpenAPI 3.1 contract
├── crates/
│   ├── core/                     # domain models, utoipa schemas, validation, rule engine
│   │   ├── Cargo.toml
│   │   └── src/{lib,models,validation,rules}.rs
│   └── server/                   # Axum API, SQLite/sqlx, scheduler, sync, mail
│       ├── Cargo.toml
│       ├── migrations/000{1,2,3,4,5}_*.sql
│       ├── src/
│       │   ├── main.rs           # CLI: serve, --print-openapi, env config
│       │   ├── lib.rs            # build_app + AppState { pool, mailer }
│       │   ├── db.rs             # WAL pool + embedded migrations
│       │   ├── error.rs          # JSON API errors
│       │   ├── mail.rs           # SMTP client, verification email template, Mailpit defaults
│       │   ├── repo.rs           # SQL + change_log bookkeeping
│       │   ├── sync.rs           # upserts/deletes, sync pull/push, shared write services
│       │   ├── automations.rs    # rule execution, reminders, scheduler loop
│       │   ├── openapi.rs        # ApiDoc + openapi_json()
│       │   ├── util.rs           # fixed-width UTC timestamps
│       │   └── routes/           # Axum handlers with #[utoipa::path]
│       └── tests/api.rs          # end-to-end API + scheduler tests
├── web/                          # Angular 22 standalone + Tailwind CSS 4 + IndexedDB
│   ├── angular.json
│   ├── proxy.conf.json           # /api -> http://127.0.0.1:8787
│   ├── ngsw-config.json          # production app-shell service worker (JS/CSS/HTML/fonts)
│   ├── public/logo.svg           # Custom Kernote SVG app mark (also favicon.svg)
│   ├── public/fonts/             # Bundled DM Sans Variable woff2 files + SIL OFL license
│   └── src/app/
│       ├── i18n/en.json          # single JSON language dictionary (all UI strings)
│       ├── core/                 # generated types, API client, IndexedDB, store, sync, i18n, theme, search, browser notifications
│       ├── features/             # notes/editor, due, labels, rules, notifications, settings
│       ├── ui/icon.ts
│       └── app.{ts,html,routes.ts,config.ts}
├── docs/
│   ├── architecture.md
│   └── sync-and-rules.md
├── .agents/skills/               # concise task skills (api contract, migrations, rules, sync, UI)
├── scripts/
│   ├── deploy-preprod.sh         # server-side preprod deploy (CI-callable)
│   └── generate-contract.sh      # Rust -> openapi.json -> api.types.ts
├── .github/workflows/            # CI, preprod/prod deploy, tagged releases
└── README.md
```

## Quick start

Prerequisites: stable Rust and Cargo (tested with Rust 1.100), Node.js 22.22+, 24.15+, or 26+ with npm (Angular 22 requirement; tested with Node 26), SQLite (bundled through SQLx; the `sqlite3` CLI is optional), and optionally Docker for Mailpit (confirmation emails).

### 1. Run Mailpit and the backend

```bash
# Terminal 1: local email inbox (SMTP 127.0.0.1:1025, web UI http://127.0.0.1:8026)
docker compose up -d mailpit
# Without the Compose plugin:
# docker run -d --rm --name kernote-mailpit -p 127.0.0.1:1025:1025 -p 127.0.0.1:8026:8025 axllent/mailpit:latest

# Terminal 2: API server
cargo run -p kernote-server
```

- API: `http://127.0.0.1:8787`
- OpenAPI document: `http://127.0.0.1:8787/api/openapi.json`
- Mailpit inbox: `http://127.0.0.1:8026` — every account registration sends a “Confirm your Kernote account” email whose link opens `http://localhost:4300/verify-email#token=...` (the token stays in the URL fragment so it is never sent to servers or written to access logs).
- Database: `./kernote.db` (SQLite, WAL mode; created and migrated automatically). Existing `kerno.db` files are picked up automatically when `kernote.db` does not exist yet.
- Health check: `curl http://127.0.0.1:8787/api/health`

Environment variables:

| Variable | Default | Purpose |
| --- | --- | --- |
| `KERNOTE_DB_PATH` | `kernote.db` | SQLite file path |
| `KERNOTE_BIND` | `127.0.0.1:8787` | Listen address |
| `KERNOTE_SCHEDULER_INTERVAL_SECS` | `15` | Scheduler tick interval in seconds |
| `KERNOTE_SCHEDULER` | enabled | `off`, `false`, or `0` disables background ticks |
| `KERNOTE_SMTP_HOST` | `127.0.0.1` | SMTP host used for confirmation emails |
| `KERNOTE_SMTP_PORT` | `1025` | SMTP port (Mailpit default) |
| `KERNOTE_SMTP_FROM` | `Kernote <no-reply@kernote.local>` | Sender address |
| `KERNOTE_PUBLIC_URL` | `http://localhost:4300` | Web app base URL used in confirmation links |
| `KERNOTE_CORS_ORIGINS` | unset | Comma-separated exact browser origins allowed to call the API cross-origin; leave unset for same-origin production |
| `RUST_LOG` | `kernote_server=info,tower_http=info` | Tracing filter |

The built-in mail client speaks plain unauthenticated SMTP, which is what Mailpit exposes locally. Registration still succeeds if mail delivery fails (the error is logged); the signed-in account dialog shows a “Confirm your email” notice with a resend action, which reports delivery failures. Confirmation links use single-use, hashed 24-hour tokens stored in SQLite; existing accounts are grandfathered as confirmed by migration `0004_email_verification.sql`. Sign-in is not blocked while an email is unconfirmed. Auth endpoints use an in-memory sliding-window limiter keyed by client IP (`X-Forwarded-For`/`X-Real-IP`) and account, returning `429` with `ApiError` and `Retry-After` (defaults per 15 minutes: login 10 per account/30 per IP, register 10 per IP, verify 30 per IP, resend 3 per account/10 per IP). Login performs a dummy Argon2 check for unknown emails so timing does not reveal whether an account exists; duplicate-email registration still returns `409` as an explicitly documented enumeration trade-off (registration auto-signs-in and is rate-limited).

Legacy `KERNO_*` environment variable names are still accepted as fallbacks. Browser preferences/sessions and the local IndexedDB are migrated once from their legacy `kerno` keys/name to `kernote`.

### 2. Run the web client

In a second terminal:

```bash
cd web
npm install
npm start
```

Open `http://localhost:4300`. The Angular dev server proxies `/api` to `http://127.0.0.1:8787` (see `web/proxy.conf.json`).

Production build:

```bash
cd web
npm run build
# static files: web/dist/web/browser
```

Serve `web/dist/web/browser` with any static host that:
1. falls back to `index.html` for client-side routes (`/notes`, `/due`, `/labels`, `/rules`, `/verify-email`);
2. forwards `/api/*` to the Kernote server;
3. sets security headers (CSP with `script-src 'self'`, `style-src 'self' 'unsafe-inline'`, nosniff, frame-ancestors/X-Frame-Options, Referrer-Policy, Permissions-Policy, HSTS); `scripts/deploy-preprod.sh` generates the reference Nginx snippet.

The production build registers an Angular service worker (`ngsw-worker.js`) that precaches only the app shell (HTML, JS, CSS, manifest, and bundled DM Sans `.woff2` files under `/fonts/`). IndexedDB holds the data, and `/api/**` is never cached by the worker, so the app opens offline (with its fonts) and queues changes until the server is reachable again. Sync status, pending counts, last-sync time, errors, and the manual “Sync now” button live in **Settings**.

### Language dictionary & dark mode

- All UI text is referenced through `I18nService.t(...)`; keys are compile-time checked against `web/src/app/i18n/en.json`. Route titles are dictionary keys resolved by `KernoteTitleStrategy`.
- `ThemeService` defaults to `system`: CSS uses `light-dark()` with `color-scheme: light dark`, so `prefers-color-scheme` switches the Material 3 palette automatically. The Settings Appearance card lets you override System/Light/Dark per device (`localStorage` key `kernote.theme`); the external `web/public/theme-init.js` script loaded from `index.html` applies the override before first paint without requiring inline-script CSP exceptions.
- Colors, typography, radii, and elevation are semantic Material tokens in `web/src/styles.css` (`surface*`, `on-surface*`, `primary*`, `secondary-container`, `error*`, `outline*`, `elevation-*`); components use those tokens rather than fixed light/dark colors.

### Debug in VS Code

Open the repository root and pick a configuration in **Run and Debug**:

- `Kernote: Full stack (Backend + Web Firefox)` / `Kernote: Full stack (Backend + Web Chrome)` — starts the Rust server under CodeLLDB plus the Angular dev server and browser.
- `Kernote: Backend (debug)` — backend on `127.0.0.1:8787` with a 5s scheduler tick and debug logs; breakpoints work in `crates/core` and `crates/server`. `Kernote: Backend (scheduler off)` disables background ticks for deterministic stepping.
- `Kernote: Web (Firefox)` / `Kernote: Web (Chrome)` — runs `npm --prefix web start` (`preLaunchTask`) and opens `http://localhost:4300/`.

Install the recommended extensions from `.vscode/extensions.json`: **CodeLLDB** (`vadimcn.vscode-lldb`) for Rust debugging and **Firefox Debugger** (`firefox-devtools.vscode-firefox-debug`) for the Firefox config; Chrome debugging is built into VS Code. If you open `web/` as its own folder instead of the repo root, `web/.vscode/launch.json` provides `Kernote Web: Firefox` and `Kernote Web: Chrome`. Root tasks also include contract generation and backend/web test runs (`Terminal → Run Task`).

## OpenAPI contract workflow

`openapi.json` and `web/src/app/core/api.types.ts` are generated. Never edit them by hand.

```bash
./scripts/generate-contract.sh
```

The script runs `cargo run -q -p kernote-server -- --print-openapi`, validates the JSON, writes `openapi.json`, then runs `npm run generate:api` (`openapi-typescript ../openapi.json -o src/app/core/api.types.ts`).

Freshness checks:

```bash
cargo test --workspace          # exported openapi.json must equal the generated document
cd web && npm run check:api     # generated TS must match openapi.json
```

Notes:
- `web/.npmrc` sets `legacy-peer-deps=true` because `openapi-typescript@7.13` declares a TypeScript 5 peer range while Angular 22 uses TypeScript 6. The CLI works correctly; `vite` is pinned as a dev dependency so Vitest resolves it from the project root.
- `web/src/app/core/api.models.ts` is a small hand-written alias layer over the generated `components['schemas']` types. Add new aliases there when consuming new schemas.

## Tests and checks

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

cd web
npm test            # Vitest: utility normalization + optimistic store/outbox/sync application
npm run build       # Angular production typecheck/build
npm run check:api   # generated client freshness
```

Backend coverage includes REST CRUD and validation, sync roundtrips with conflicts/tombstones/cursor resets, partial batch rejection, reminders firing once and being marked read via sync, due rules notifying/rescheduling, schedule rule buckets, recurring item completion, label/completion rules without recursion, registration confirmation emails/verification/resend/expiry, SMTP wire delivery, file persistence/WAL, and OpenAPI freshness.

## Quick API tour

```bash
BASE=http://127.0.0.1:8787

# Register an account and keep the bearer token (or use /api/auth/login)
TOKEN=$(curl -s -X POST "$BASE/api/auth/register" -H 'content-type: application/json' \
  -d '{"email":"me@example.com","password":"password123","name":"Me"}' | python3 -c 'import json,sys; print(json.load(sys.stdin)["token"])')

# Open the confirmation email in Mailpit (http://127.0.0.1:8026) or post its token:
curl -i -X POST "$BASE/api/auth/verify-email" -H 'content-type: application/json' \
  -d '{"token":"<token-from-email-link>"}'

# Full snapshot (also the first sync call)
curl "$BASE/api/sync?since=0" -H "authorization: Bearer $TOKEN"

# Create a note through sync (offline clients send the same mutation shape)
curl -X POST "$BASE/api/sync" -H "authorization: Bearer $TOKEN" -H 'content-type: application/json' -d '{
  "since": 0,
  "mutations": [{
    "op": "upsert_item",
    "id": "11111111-1111-4111-8111-111111111111",
    "base_version": null,
    "item": { "body": "Buy milk", "labels": ["errands"] }
  }]
}'

# REST is available for scripts
curl -X POST "$BASE/api/items" -H "authorization: Bearer $TOKEN" -H 'content-type: application/json' \
  -d '{"title":"Send invoice","status":"todo","due_at":"2026-12-20T10:00:00Z","labels":["work"]}'
```

The web client only uses `/api/sync`; the remaining REST endpoints (`/api/items`, `/api/rules`, `/api/notifications`, `/api/health`, `/api/openapi.json`) are documented in `openapi.json` for scripts and future clients.

## Key design decisions

- **Unified item, opt-in task semantics.** `status` is `note | todo | done`. Dated/reminded items are tasks; notes with no dates render without task clutter. Setting a due date or reminder in the UI promotes a note to `todo`.
- **Hybrid SQLite schema.** Typed columns for filtering, sorting, statuses, timestamps, and sync; bounded and `json_valid`-checked JSON columns only for variable nested data (`labels_json`, `checklist_json`, `rule_config_json`).
- **SQLite WAL + one connection.** WAL gives crash-safe local durability. The server uses a single pooled connection so HTTP handlers and the scheduler never hit `SQLITE_BUSY_SNAPSHOT`; SQLite is fast enough for a personal local database.
- **Change-log cursor, not timestamps.** A global `change_log(seq AUTOINCREMENT)` assigns a monotonic cursor to every mutation. Clients send `since=<cursor>`; clocks are never used for sync ordering.
- **Optimistic concurrency with server-wins conflicts.** Each entity has a `version`. Offline edits carry the last server version they saw; a mismatch returns `conflict` plus the authoritative server entity, which replaces local optimistic state. This avoids silent overwrites across devices at the cost of discarding the conflicting local edit. Single-user concurrent edits are rare; deterministic convergence is prioritized.
- **No recursive automations.** Rule actions never fire completion or label-added triggers, so rules cannot loop. The scheduler dedupes firings with `rule_runs` and `notifications.dedupe_key`.
- **Simple built-in recurrence.** `none | daily | weekly | monthly`. Completing a recurring item leaves it completed and creates the next open occurrence; missing RRULE support is deliberate for phase one.
- **Optional accounts with bearer sessions and email confirmation.** Guests stay local-only (nothing anonymous is written to the server). Register/login from the navbar; passwords are hashed with Argon2, session tokens are stored hashed in SQLite with a 30-day expiry, and every item/rule/notification/change-log/rule-run row is scoped by `user_id`. Registration emails a single-use 24-hour confirmation link through SMTP (Mailpit locally); confirmation status and resend live in the account dialog. Auth endpoints are rate-limited in memory and return `429` + `Retry-After` when throttled. Bind to localhost (default) or a trusted personal network; do not expose the server publicly without TLS/reverse-proxy hardening.

## Phase 1 scope

Included: Rust workspace (`kernote-core`, `kernote-server`), SQLite schema/migrations, REST + sync API, OpenAPI generation/serving, scheduler and rules, Angular web client with IndexedDB/outbox sync, service worker app shell, tests, docs, and agent skills.

Not included yet: GTK client, Android app, password reset/OAuth, Web Push when the app is closed, cloud hosting, external calendar sync, RRULE/cron expressions, undo history, attachments/images.

## Documentation

- [`docs/architecture.md`](docs/architecture.md) — components, data schema, modules, frontend structure, decisions, future clients.
- [`docs/sync-and-rules.md`](docs/sync-and-rules.md) — sync protocol, conflict/tombstone semantics, outbox algorithm, reminders, recurrence, rule DSL and examples.
- [`AGENTS.md`](AGENTS.md) and [`.agents/skills/`](.agents/skills) — concise agent skills with exact file paths and strict rules.
