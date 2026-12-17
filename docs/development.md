# 🧑‍💻 Development

> [!NOTE]
> Daily commands, repository layout, tests, OpenAPI contract workflow and debugging tips. Deep internals live in [`architecture.md`](architecture.md) and [`sync-and-rules.md`](sync-and-rules.md).

## 🗂️ Repository layout

```text
Kernote/
├── crates/
│   ├── core/                 # domain models, validation, pure rule engine
│   ├── server/               # Axum API, SQLite/sqlx, scheduler, mail, OpenAPI
│   ├── desktop-core/         # headless desktop SQLite store, outbox, sync, HTTP client
│   └── desktop/              # GTK4 + libadwaita native client
├── web/                      # Angular 22 + Tailwind 4 + IndexedDB PWA
├── docs/                     # guides, architecture, sync/rules, CI/CD
├── wiki/                     # GitHub Wiki source pages
├── scripts/                  # contract generator + preprod deploy script
├── .github/workflows/        # CI, preprod/production deploy, releases
├── AGENTS.md                 # contributor/agent rules
└── .agents/skills/           # task skills: api-contract, migrations, rules, sync, UI
```

| Path | Responsibility |
| :--- | :--- |
| `crates/core/src/models.rs` | Wire models + utoipa schemas |
| `crates/core/src/validation.rs` | Normalization + bounds shared by REST and sync |
| `crates/core/src/rules.rs` | Pure trigger/condition evaluation, recurrence math |
| `crates/server/src/repo.rs` | SQLite reads/writes + `change_log` |
| `crates/server/src/sync.rs` | Upserts/deletes, sync pull/push, conflict handling |
| `crates/server/src/automations.rs` | Reminder/due/schedule scheduler + rule actions |
| `crates/server/src/routes/` | Axum handlers with `#[utoipa::path]` |
| `web/src/app/core/` | IndexedDB, optimistic store/outbox, sync, auth, i18n, theme |
| `web/src/app/features/` | Notes/editor, Due, Labels, Rules, Notifications, Settings, Auth |
| `web/src/app/ui/` | Custom select/date pickers, weekday picker, label colors, icons |
| `crates/desktop-core/src/` | Local SQLite store/outbox, sync application, API/auth client, token storage |
| `crates/desktop/src/` | libadwaita views, dialogs, theme CSS, background sync worker |

## ⚡ Fast commands

```bash
# Desktop builds need system GTK4/libadwaita headers:
#   Debian/Ubuntu: sudo apt-get install -y libgtk-4-dev libadwaita-1-dev libdbus-1-dev pkg-config
cargo test --workspace                         # core + server + desktop-core tests (includes contract freshness)
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
./scripts/install-desktop.sh                   # install GNOME entry/icon (fixes dock name/icon)
cargo run -p kernote-desktop                   # native libadwaita client
./scripts/generate-contract.sh                 # regenerate openapi.json + web/src/app/core/api.types.ts

cd web
npm test                                       # Vitest unit/component tests
npm run build                                  # Angular production typecheck/build
npm run check:api                              # generated TS types must match openapi.json
npm run format:check                           # Prettier check
```

## 🔌 OpenAPI contract workflow

> [!WARNING]
> Never hand-edit `openapi.json` or `web/src/app/core/api.types.ts`. Change Rust models/handlers, then regenerate.

```mermaid
flowchart LR
  A["Rust models + #[utoipa::path]"] --> B["cargo run -- --print-openapi"]
  B --> C["scripts/generate-contract.sh<br/>validates JSON → openapi.json"]
  C --> D["npm run generate:api<br/>openapi-typescript"]
  D --> E["web/src/app/core/api.types.ts"]
  E --> F["api.models.ts aliases → components"]
```

Freshness checks:

```bash
cargo test --workspace        # openapi.json must equal generated document
cd web && npm run check:api   # api.types.ts must match openapi.json
```

Notes:
- `web/.npmrc` sets `legacy-peer-deps=true` because `openapi-typescript@7.13` declares TypeScript 5 peer range while Angular 22 uses TypeScript 6.
- `web/src/app/core/api.models.ts` is a small alias layer over `components['schemas']`; add aliases there for new schemas.
- Follow `.agents/skills/kernote-api-contract/SKILL.md` when adding endpoints or models.

## 🧪 Tests & coverage

| Suite | What it covers |
| :--- | :--- |
| `cargo test --workspace` | REST CRUD/validation, sync roundtrips/conflicts/tombstones/cursor resets, partial batch/malformed sync rejection, reminders, due/schedule rules, recurrence, auth/email verification/rate limiting, Argon2 concurrency, SMTP wire, WAL persistence, OpenAPI freshness, desktop local store/outbox/sync-conflict behavior and a real-server desktop client sync roundtrip |
| `web` Vitest | Normalization/Unicode, IndexedDB store/outbox/applySync, auth session expiry, sync batching/retry classification, theme/i18n, browser notifications, pickers/verify token helper |
| CI | Runs Rust fmt/clippy/tests + Web Prettier/contract check/tests/build on PRs and long-lived branches |

## 🐛 Debug in VS Code

Open the repository root and pick a **Run and Debug** configuration:

| Configuration | What it starts |
| :--- | :--- |
| `Kernote: Full stack (Backend + Web Firefox/Chrome)` | Rust server under CodeLLDB + Angular dev server + browser |
| `Kernote: Backend (debug)` | API on `127.0.0.1:8787`, 5s scheduler tick, debug logs |
| `Kernote: Backend (scheduler off)` | API with background ticks disabled |
| `Kernote: Web (Firefox/Chrome)` | `npm --prefix web start` and opens `http://localhost:4300/` |

Recommended extensions in `.vscode/extensions.json`: **CodeLLDB** and **Firefox Debugger** (Chrome debugging is built in). Root tasks also include contract generation and backend/web test runs.

## 🧭 Frontend conventions

- Angular 22 standalone + zoneless signals + `OnPush`; templates live in sibling `.html` files.
- Components call `KernoteStore` / `EditorService`, never HTTP or IndexedDB directly.
- The only network path for data is `SyncService` → `/api/sync`; guests never send data requests.
- All visible text lives in `web/src/app/i18n/en.json`; sync messages appear only in Settings.
- Custom Angular controls replace native `<select>`/date-time inputs (Popover API top layer, viewport-aware mobile keyboard handling).
- Theme tokens live in `web/src/styles.css`; no fixed palette classes.
- Mobile-first Material 3 layout: top bar + desktop tabs / mobile 5-tab bottom bar, floating desktop search dock, FAB on Notes/Due/Labels.

See [`.agents/skills/kernote-frontend-ui/SKILL.md`](../.agents/skills/kernote-frontend-ui/SKILL.md) for the full UI contract.

## 📚 Documentation & GitHub Wiki

- Repo docs live in `docs/` (this hub, guides, deployment and internal references).
- User-facing Wiki source lives in [`wiki/`](../wiki) and is mirrored to the [GitHub Wiki](https://github.com/martinordovas/Kernote/wiki). Edit pages in `wiki/` so changes can be reviewed in pull requests, then copy them into a clone of `https://github.com/martinordovas/Kernote.wiki.git` and push. The Wiki repository must have its first page created once in the web UI before git pushes are accepted.
- Keep `README.md` short and visual; put detailed instructions in the appropriate `docs/` page or wiki guide.

## 🔗 Related

- [Architecture](architecture.md) · [Sync & rules](sync-and-rules.md) · [CI/CD](ci-cd.md) · [Configuration](configuration.md)
