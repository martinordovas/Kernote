<div align="center">
  <img src="https://raw.githubusercontent.com/martinordovas/Kernote/develop/web/public/logo.svg" alt="Kernote logo" width="96" />

  # Kernote Wiki

  **Notes, tasks, reminders and automations — offline-first and self-hosted.**
</div>

> [!TIP]
> Use the sidebar (or the cards below) to jump straight to a guide. Every page is written for the current web app and Rust/SQLite server.

## 🧭 Guides

| | |
| :--- | :--- |
| 📝 **[Notes & Quick Capture](https://github.com/martinordovas/Kernote/wiki/Notes-and-Quick-Capture)** | Capture thoughts, tasks, checklists and reminders in one composer; search, pin, archive and filter. |
| ✅ **[Tasks, Checklists & Editor](https://github.com/martinordovas/Kernote/wiki/Tasks-Checklists-and-Editor)** | The full note editor: status, checklists, labels, colors, recurrence and delete. |
| 🔔 **[Due Dates, Reminders & Recurrence](https://github.com/martinordovas/Kernote/wiki/Due-Dates-Reminders-and-Recurrence)** | Due view, exact reminders, weekday repeats, notifications and repeating tasks. |
| 🏷️ **[Labels & Colors](https://github.com/martinordovas/Kernote/wiki/Labels-and-Colors)** | Organize notes with labels, colored badges and the Labels directory. |
| ⚡ **[Automation Rules](https://github.com/martinordovas/Kernote/wiki/Automation-Rules)** | Build `trigger → conditions → action` rules with ready-made recipes. |
| 🔄 **[Accounts & Sync](https://github.com/martinordovas/Kernote/wiki/Accounts-and-Sync)** | Guest mode, sign-in, email confirmation, offline outbox, conflicts and sessions. |
| 🎨 **[Settings, Appearance & Notifications](https://github.com/martinordovas/Kernote/wiki/Settings-Appearance-and-Notifications)** | Theme, accent palettes, browser notifications, export, version and developer tools. |
| 📱 **[Offline & PWA](https://github.com/martinordovas/Kernote/wiki/Offline-and-PWA)** | How offline reloads, service worker caching and installation work. |
| 🚢 **[Deployment](https://github.com/martinordovas/Kernote/wiki/Deployment)** | Preprod/production setup, Cloudflare Tunnel, Nginx, systemd and CI/CD. |
| ⚙️ **[Configuration](https://github.com/martinordovas/Kernote/wiki/Configuration)** | Environment variables, SMTP/Mailpit, auth limits, CORS and local storage. |
| 🛠️ **[Troubleshooting](https://github.com/martinordovas/Kernote/wiki/Troubleshooting)** | Fix email, sync, login, notification, picker and deployment issues. |

## ✨ Kernote in 30 seconds

```mermaid
flowchart LR
  Capture["📝 Quick capture"] --> Item["Unified item<br/>note · todo · reminder"]
  Item --> Due["🔔 Due & reminders"]
  Item --> Labels["🏷️ Labels & colors"]
  Item --> Rules["⚡ Automation rules"]
  Item --> Sync["🔄 Optional account sync"]
  Sync <--> Server["🦀 Rust + SQLite server"]
```

- **Guest mode works fully offline** — everything is saved in IndexedDB; no account required.
- **Optional accounts add sync** — notes, rules and appearance preferences sync incrementally with optimistic offline edits.
- **The server owns reminders and automation** — the scheduler fires reminders, due rules and periodic rules even when no tab is open.

## 🔗 Quick links

- [Repository README](https://github.com/martinordovas/Kernote#readme)
- [Documentation hub](https://github.com/martinordovas/Kernote/blob/develop/docs/README.md)
- [OpenAPI contract](https://github.com/martinordovas/Kernote/blob/develop/openapi.json)
- [Report an issue](https://github.com/martinordovas/Kernote/issues)
