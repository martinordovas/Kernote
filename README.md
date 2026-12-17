<div align="center">
  <img src="web/public/logo.svg" alt="Kernote logo" width="104" />

  # Kernote

  **A lightweight, offline-first notebook for quick notes, tasks, reminders and automations.**

  [![CI](https://github.com/martinordovas/Kernote/actions/workflows/ci.yml/badge.svg?branch=develop)](https://github.com/martinordovas/Kernote/actions/workflows/ci.yml)
  ![Rust](https://img.shields.io/badge/backend-Rust%20%2B%20SQLite-000000?logo=rust&logoColor=white)
  ![Angular](https://img.shields.io/badge/frontend-Angular%2022%20%2B%20Tailwind%204-DD0031?logo=angular&logoColor=white)
  ![PWA](https://img.shields.io/badge/web-offline--first%20PWA-006B52?logo=pwa&logoColor=white)
  ![GTK4](https://img.shields.io/badge/desktop-GTK4%20%2B%20libadwaita%20Rust-006B52?logo=gnome&logoColor=white)

  [⚡ Quick start](#-quick-start) · [📖 Docs](docs/README.md) · [🧭 Wiki](https://github.com/martinordovas/Kernote/wiki) · [🔌 OpenAPI](openapi.json)
</div>

> [!TIP]
> **Local-first by design.** Notes, tasks, reminders, labels, rules and appearance settings live in IndexedDB and sync incrementally when you sign in and the server is reachable. Guests can use the entire app without an account.

## ✨ What is Kernote?

Kernote blends the zero-friction capture of a Keep-style notebook with **real tasks, exact reminders and simple automation rules** in one unified item model. It is a Rust + SQLite API with a Material 3 Angular PWA and a native GTK4 + libadwaita desktop client, packaged as a single self-hosted stack.

| | | |
| :--- | :--- | :--- |
| 📝 **Quick capture** | Capture a thought, task, checklist or reminder in one composer. No title required. | ✅ **Tasks & checklists** | Toggle done inline, pin, archive, add colored labels and nested checklist previews. |
| 🔔 **Exact reminders** | Server-side scheduler with weekday repeats, due dates and daily/weekly/monthly recurrence. | ⚡ **Automation rules** | `trigger → AND conditions → action`: pin, label, reschedule, clone, create, notify. |
| 📶 **Offline-first sync** | IndexedDB source of truth, coalesced outbox, incremental cursor sync, soft-delete tombstones. | 🎨 **Material 3 UI** | Automatic dark mode, five accent palettes, custom pickers, mobile bottom navigation and a PWA shell. |
| 🔐 **Optional accounts** | Local guest mode or bearer sessions with email confirmation, per-user isolation and sync. | 🐳 **Self-hosted** | One SQLite file, embedded migrations, SMTP/Mailpit defaults and GitHub Actions CI/CD. |

## 🚀 Quick start

**Prerequisites:** stable Rust, Node.js 22/24/26 with npm, and optionally Docker for Mailpit.

```bash
# 1. Local email inbox → http://127.0.0.1:8026
docker compose up -d mailpit

# 2. API server → http://127.0.0.1:8787
cargo run -p kernote-server

# 3. Web client (new terminal) → http://localhost:4300
cd web && npm install && npm start

# 4. Native desktop client (optional, needs GTK4 + libadwaita dev packages)
./scripts/install-desktop.sh   # installs app entry + icon for GNOME, then launch "Kernote"
cargo run -p kernote-desktop
```

| Service | Default URL | Notes |
| :--- | :--- | :--- |
| Web app | `http://localhost:4300` | Angular dev server, proxies `/api` to the backend |
| API | `http://127.0.0.1:8787` | Health `/api/health`, contract `/api/openapi.json` |
| Mailpit inbox | `http://127.0.0.1:8026` | Local confirmation emails (SMTP `127.0.0.1:1025`) |

## 🧭 Documentation map

| I want to… | Start here |
| :--- | :--- |
| 🧑‍💻 **Use the app** — notes, reminders, rules, labels, sync, settings | [GitHub Wiki](https://github.com/martinordovas/Kernote/wiki) |
| 🛠️ **Run it locally** — prerequisites, first start, production build | [`docs/getting-started.md`](docs/getting-started.md) |
| ⚙️ **Configure it** — env vars, SMTP, auth limits, CORS, storage | [`docs/configuration.md`](docs/configuration.md) |
| 🚢 **Deploy it** — preprod/production, Cloudflare Tunnel, Nginx, systemd | [`docs/deployment.md`](docs/deployment.md) |
| 🤖 **CI/CD** — workflows, environments, secrets, branch flow | [`docs/ci-cd.md`](docs/ci-cd.md) |
| 🧑‍💻 **Develop it** — commands, tests, contract workflow, VS Code | [`docs/development.md`](docs/development.md) |
| 🖥️ **Use the desktop app** — GTK4/libadwaita client, offline store, sync | [`docs/desktop.md`](docs/desktop.md) |
| 🏗️ **Understand internals** — modules, schema, sync protocol, rule DSL | [`docs/architecture.md`](docs/architecture.md) · [`docs/sync-and-rules.md`](docs/sync-and-rules.md) |

## 🗺️ Architecture at a glance

```mermaid
flowchart LR
  subgraph Browser["Angular PWA · offline-first"]
    UI["Views"] --> Store["KernoteStore<br/>signals + outbox"]
    Store <--> IDB[("IndexedDB")]
    Store --> Sync["SyncService"]
  end

  Sync <-->|"GET / POST /api/sync"| API

  subgraph Server["Rust · Axum · SQLite"]
    API --> Core["kernote-core<br/>validation · rules"]
    API --> Repo["repo + sync"] --> DB[("SQLite WAL")]
    Scheduler["Scheduler<br/>reminders · due · schedules"] --> Repo
  end
```

## 📌 Project scope

- **Included:** Rust workspace (`kernote-core`, `kernote-server`, `kernote-desktop-core`, `kernote-desktop`), SQLite schema/migrations, REST + incremental sync API, OpenAPI contract, scheduler/automation rules, Angular PWA with IndexedDB, GTK4/libadwaita desktop client with local SQLite + outbox sync, tests, CI/CD and deployment tooling.
- **Not yet:** Android client, password reset/OAuth, Web Push while the app is closed, native OS desktop notifications, external calendar sync, RRULE/cron expressions, attachments/images or undo history.
- **Conventions:** all code, migrations, docs and skills are written in English. See [`AGENTS.md`](AGENTS.md) and [`.agents/skills/`](.agents/skills) for contributor/agent rules.
