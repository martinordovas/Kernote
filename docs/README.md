# 📖 Kernote documentation

> [!TIP]
> New to Kernote? Start with the [Quick start](getting-started.md), then open the [GitHub Wiki](https://github.com/martinordovas/Kernote/wiki) for visual guides to every part of the app.

## Choose your path

| I am… | I want to… | Read |
| :--- | :--- | :--- |
| 👤 **A user** | Capture notes, schedule reminders, create rules, use sync | [Kernote Wiki](https://github.com/martinordovas/Kernote/wiki) |
| 🚀 **Getting started** | Run the API, Mailpit and web app locally | [`getting-started.md`](getting-started.md) |
| ⚙️ **Configuring** | Set environment variables, SMTP, auth limits, CORS, storage | [`configuration.md`](configuration.md) |
| 🚢 **Deploying** | Set up preprod/production, Cloudflare Tunnel, Nginx, systemd | [`deployment.md`](deployment.md) · [`ci-cd.md`](ci-cd.md) |
| 🧑‍💻 **Developing** | Run tests, regenerate the OpenAPI contract, debug in VS Code | [`development.md`](development.md) |
| 📱 **Mobile** | Build and run the Flutter client (Android/iOS) | [`../mobile/README.md`](../mobile/README.md) |
| 🏗️ **Architecture** | Understand modules, SQLite schema, sync and frontend state | [`architecture.md`](architecture.md) |
| 🔄 **Sync & rules** | Deep dive into sync protocol, conflicts, reminders and rule DSL | [`sync-and-rules.md`](sync-and-rules.md) |

## System map

```mermaid
flowchart TB
  subgraph Client["🌐 Browser · Angular PWA"]
    Views["Notes · Due · Labels · Rules · Settings"]
    Store["KernoteStore<br/>optimistic signals + outbox"]
    Sync["SyncService"]
    IDB[("IndexedDB<br/>items · rules · notifications · outbox")]
    SW["Service worker<br/>app shell cache only"]
    Views --> Store
    Store <--> IDB
    Store --> Sync
    SW -.-> Views
  end

  subgraph Mobile["📱 Flutter · Android + iOS"]
    MStore["KernoteStore port<br/>optimistic state + outbox"]
    MSync["SyncService port"]
    SQLite[("Drift/SQLite<br/>same stores + meta")]
    Alerts["Local reminders<br/>scheduled on device"]
    MStore <--> SQLite
    MStore --> MSync
    MStore --> Alerts
  end

  subgraph Backend["🦀 Server · Rust + Axum"]
    API["REST + /api/sync"]
    Core["kernote-core<br/>validation · rule engine"]
    Repo["repo + sync"]
    DB[("SQLite WAL<br/>kernote.db")]
    Scheduler["Scheduler<br/>reminders · due rules · schedules"]
    Mail["Mailer<br/>SMTP / Mailpit"]
    API --> Core
    API --> Repo --> DB
    Scheduler --> Repo
    API --> Mail
  end

  Sync <-->|"JSON + bearer token"| API
  MSync <-->|"same contract"| API
```

## Documentation source map

| Area | Files |
| :--- | :--- |
| User guides (Wiki) | [`wiki/`](../wiki) in this repo · [GitHub Wiki](https://github.com/martinordovas/Kernote/wiki) |
| Local setup & development | `getting-started.md`, `development.md`, [`web/README.md`](../web/README.md), [`mobile/README.md`](../mobile/README.md) |
| Configuration & deployment | `configuration.md`, `deployment.md`, `ci-cd.md`, [`scripts/deploy-preprod.sh`](../scripts/deploy-preprod.sh) |
| Technical reference | `architecture.md`, `sync-and-rules.md`, [`openapi.json`](../openapi.json) |
| Agent/contributor rules | [`AGENTS.md`](../AGENTS.md), [`.agents/skills/`](../.agents/skills) |

> [!NOTE]
> The wiki pages are versioned in [`wiki/`](../wiki) so they can be reviewed in pull requests and mirrored to the GitHub Wiki.
