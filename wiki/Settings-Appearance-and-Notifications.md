# 🎨 Settings, Appearance & Notifications

> **TL;DR** — Settings is the single home for sync status, theme/accent, browser notifications, language, backup export, developer tools and the version line.

## 🧭 Settings sections

| Section | What it shows / does |
| :--- | :--- |
| 🔄 **Synchronization** | Signed-in: debounced sync tone (`Synced`, `Syncing…`, `Offline`, `pending`, `error`), last-synced/error detail and **Sync now**. Guest: **Sign in** prompt. |
| 🎨 **Appearance** | Theme: **System**, **Light**, **Dark**. Accent: **Emerald**, **Ocean**, **Violet**, **Rose**, **Amber**. |
| 🔔 **Browser notifications** | Permission badge (`Off`, `Enabled`, `Blocked`, `Not supported`), **Enable notifications** or **Send test notification**. |
| 🌐 **Language** | Shows the active language (English today; dictionary-driven). |
| 🧰 **Developer tools** | Hidden behind a collapsible disclosure: storage stats, IndexedDB persistence status, **Export local backup**, OpenAPI contract link. |
| ℹ️ **Version line** | `Kernote · Version X.Y.Z` generated at build time (exact git tag `vX.Y.Z`, `release|hotfix/X.Y.Z` branch, or `package.json` version). |

## 🎨 Appearance

- **System** follows `prefers-color-scheme` automatically; CSS uses `light-dark()` tokens.
- Choosing **Light** or **Dark** sets a per-device override stored in `localStorage` (`kernote.theme`); the external `theme-init.js` applies it before first paint to avoid a flash.
- Accent palettes retint surfaces, cards, inputs, primary/secondary/tertiary tokens and the browser `theme-color` (`kernote.accent`).
- When signed in, theme + accent are also queued in the sync outbox and synced per account (`user_settings` singleton). An existing account value wins over a device default on first sync.

## 🔔 Browser notifications

Native Web Notifications are **opt-in**:

1. Open **Settings → Browser notifications**.
2. Click **Enable notifications** and allow permission in your browser.
3. Use **Send test notification** to verify.

How notifications work:

- The in-app **bell panel** always works: reminders and rule notifications arrive through sync, with unread badge and read/unread toggles.
- Native notifications are shown for **fresh unread notifications** arriving while the app is running (5-minute recency window), using the service worker `showNotification` API with `new Notification` fallback.
- Permission is never requested on page load — only from the Settings button.
- If permission is **Blocked**, allow notifications for the site in browser settings; if **Not supported**, use the in-app bell.

> [!NOTE]
> Because notifications depend on sync polling, native notifications require the app to be open and its tab visible (or refocused) for reminders to arrive. There is no Web Push while the app is closed.

## 💾 Export local backup

**Developer tools → Export local backup** downloads a JSON file:

```json
{
  "exported_at": "...",
  "items": [],
  "rules": [],
  "notifications": []
}
```

> [!WARNING]
> The export contains your notes/rules/notifications (and item history metadata) in plain JSON. Store it securely. There is no import/restore UI yet.

## 🧰 Developer tools details

- **Storage cards:** note/task count, distinct labels, rules, notifications (current local state).
- **Persistence status:** green check when IndexedDB is available; warning when running in memory (changes last only until the tab closes).
- **OpenAPI contract:** opens `/api/openapi.json` in a new tab.

## 🔗 Next

- [Accounts & Sync](https://github.com/martinordovas/Kernote/wiki/Accounts-and-Sync)
- [Offline & PWA](https://github.com/martinordovas/Kernote/wiki/Offline-and-PWA)
- [Configuration](https://github.com/martinordovas/Kernote/wiki/Configuration)
