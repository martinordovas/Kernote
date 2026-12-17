# 🖥️ Native desktop app (GTK4 + libadwaita)

> **TL;DR** — `crates/desktop` is a native Rust/GTK4/libadwaita client for Kernote. It shares `kernote-core` models/rules with the server, keeps an offline-first SQLite store + outbox in `crates/desktop-core`, and syncs through the existing `/api/sync` backend.

## 🧱 Architecture

```text
crates/
├── core/            # shared models, validation, rule engine, sync payload types
├── desktop-core/    # headless SQLite store, outbox, sync engine, HTTP/auth client
├── desktop/         # GTK4 + libadwaita views, dialogs, theme controller, service worker
└── server/          # Axum API, SQLite authority, scheduler, mail
```

- **`kernote-desktop-core`** mirrors the web `KernoteStore`/`SyncService` behavior: optimistic local SQLite writes, one coalesced outbox mutation per entity, `base_version` conflict handling, cursor reset recovery, guest-to-account adoption, 350 ms write debounce, 15 s visible poll, focus/online sync triggers, and capped exponential retry for transient failures.
- **`kernote-desktop`** is a native libadwaita app: `AdwViewSwitcher` top navigation (Notes, Due, Labels, Rules, Settings), quick capture, Keep-style cards, full note editor (schedule, weekday reminders, recurrence, labels with colors, checklist, pin/archive/delete), label directory, automation rule editor, notifications dialog, account dialog, and Settings. Appearance offers System/Light/Dark and lets libadwaita/GNOME provide the accent color automatically; custom CSS only styles Kernote cards, chips, badges, and label colors.
- Local database: `~/.local/share/kernote/kernote-desktop.db` (SQLite WAL).
- Session token: freedesktop Secret Service via `keyring`, with a `0600` fallback file (`~/.local/share/kernote/session-token`) when no keyring daemon is available.
- Server URL: configurable from Settings or the sign-in dialog, defaulting to `http://127.0.0.1:8787` (override the default with `KERNOTE_SERVER_URL`).

> [!IMPORTANT]
> The server URL must be reachable directly by the native HTTP client. If a deployment sits behind an interactive Cloudflare Access browser login (like the current preprod domain), point the desktop app at a directly reachable API endpoint/proxy or put a service-token-compatible path in front of it; the desktop client does not perform a browser Access login.

## ✨ Feature parity with the web client

| Area | Desktop support |
| :--- | :--- |
| Guest mode | Works entirely locally with SQLite; no account or server calls. First sign-in adopts local notes/rules/settings into the account. |
| Notes | Quick capture, search + label/archive filters, pinned first, completed section, inline done/checklist toggles, pin/unpin. |
| Note editor | Title, body, status, due date/time, reminder + weekday repeats, recurrence, labels + colors, checklist, pin, archive, delete confirmation. |
| Due & Labels | Grouped Overdue / Today / Upcoming view; label directory with counts and navigation into filtered Notes. |
| Automation rules | Create/edit/delete/enable rules with trigger, AND conditions, action-specific fields and the same validation as the server. Automations and reminders still execute on the server scheduler. |
| Notifications | In-app notifications dialog with unread badge and optimistic read/unread updates. |
| Accounts & sync | Sign in/register, resend confirmation email, sign out (refuses to discard unsynced changes), session-expiry re-auth preserving local data, sync status in Settings only. |
| Appearance | System/Light/Dark; accent color follows GNOME/libadwaita automatically (the existing synced account accent value is preserved when changing theme on desktop). |
| Developer tools | Local stats, SQLite path, and JSON backup export in Settings. |

## 🛠️ Build & run

System dependencies (Debian/Ubuntu):

```bash
sudo apt-get install -y build-essential pkg-config libgtk-4-dev libadwaita-1-dev libdbus-1-dev
```

Install the desktop entry + icon for your user (recommended):

```bash
./scripts/install-desktop.sh
```

This builds the release binary, installs `kernote-desktop` into `~/.local/bin`, and installs `org.kernote.Kernote.desktop`, the SVG app icon, and the AppStream metainfo into `~/.local/share`. GNOME Shell resolves the app name and dock icon from those installed XDG resources, so running the raw binary from `target/debug` without installing them shows `org.kernote.Kernote` and a generic gear icon. After installation, launch **Kernote** from the app grid or with `gtk-launch org.kernote.Kernote`; `cargo run -p kernote-desktop` also picks up the installed name/icon.

Run against a local API:

```bash
cargo run -p kernote-server          # http://127.0.0.1:8787
cargo run -p kernote-desktop
```

Useful installer options:

```bash
./scripts/install-desktop.sh --help
./scripts/install-desktop.sh --prefix /tmp/kernote-test --binary target/debug/kernote-desktop --no-build
./scripts/install-desktop.sh --uninstall
```

Production build:

```bash
cargo build --release -p kernote-desktop
```

Testing:

```bash
cargo test -p kernote-desktop-core
cargo test -p kernote-server --test desktop_sync
cargo clippy --workspace --all-targets -- -D warnings
```

Packaging metadata lives in `crates/desktop/resources/` (`org.kernote.Kernote.desktop`, AppStream metainfo, and icon).

## ⚠️ Known limits

- Automations, reminders, due rules, and recurrence spawning run on the server as in the web client; an offline desktop queues edits and syncs notifications when reconnected.
- The UI is English-only, matching the current `en.json` web dictionary.
- Native OS notifications are not wired yet; notifications are shown in-app.
- The desktop app intentionally does not expose the web's five accent palettes: libadwaita uses the GNOME/system accent color instead.
