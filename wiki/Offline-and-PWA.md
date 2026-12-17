# 📱 Offline & PWA

> **TL;DR** — Production builds register an Angular service worker that caches the app shell and local fonts. All user data lives in IndexedDB; `/api/**` is never cached, so you can reload or keep editing offline and sync later.

## 🧱 What is cached

| Asset | Cached? | Notes |
| :--- | :---: | :--- |
| `index.html`, hashed JS/CSS, `theme-init.js` | ✅ | App shell prefetched by `ngsw-worker.js` |
| `/fonts/*` (DM Sans woff2) | ✅ | Works offline with bundled typography |
| `/favicon.svg`, `/logo.svg`, `manifest.webmanifest` | ✅ | PWA install metadata |
| `/api/**` | ❌ | Always network; API never served stale by SW |
| User data | IndexedDB | Source of truth on device |

## ✈️ Working offline

1. Load the production app once while online so the service worker installs.
2. Go offline (airplane mode / disabled network):
   - Reload the page → app shell boots from cache and hydrates IndexedDB.
   - Create/edit/complete/delete notes, rules and settings → UI updates optimistically.
   - Changes are atomically written to IndexedDB + the coalesced outbox with a pending count in **Settings**.
3. Reconnect:
   - `online` event / focus / 15s visible-tab poll triggers sync.
   - Outbox pushes via `POST /api/sync`; server changes pull via the same response.

> [!NOTE]
> In **development (`npm start`)** the service worker is disabled by `isDevMode()`. To test offline reload, build production (`npm run build`) and serve `web/dist/web/browser` over HTTP(S) — not `file://`.

## 📲 Installing as an app

Kernote ships `manifest.webmanifest` with `display: standalone`, `start_url: /notes`, theme colors and icons. Use your browser's **Install app / Add to Home Screen** action. On iOS, use Safari's **Share → Add to Home Screen**.

## 🔄 Updates

- The service worker checks for a new app shell when the app is opened; new hashed bundles replace old caches.
- If you just deployed a new build and see an old UI, reload the page once (or close/reopen the installed PWA).
- `ngsw-worker.js` and `ngsw.json` are served with `Cache-Control: no-cache` by the reference Nginx config.

## 🔐 Local data & privacy

- As a guest, nothing is sent to the server — all notes/rules/settings stay in IndexedDB on this device.
- Signing in uploads adopted guest data and begins sync. Signing out clears local account data after flushing pending changes.
- Clearing site data / browser storage deletes local IndexedDB data (export a backup first from **Settings → Developer tools**).
- Never share `kernote.db` or browser storage backups; they contain personal notes and account hashes.

## 🧯 Troubleshooting offline behavior

| Symptom | Fix |
| :--- | :--- |
| Offline reload shows browser error page | Serve production build over HTTP(S); revisit once online to let the SW install |
| Old UI after deploy | Reload once; check DevTools → Application → Service Workers |
| Pending count never drops offline | Expected — reconnect and/or open Settings to see status/error |
| Changes vanished after reload | IndexedDB was unavailable (private mode/restricted browser) or site data was cleared; check **Developer tools → persistence status** |

## 🔗 Next

- [Accounts & Sync](https://github.com/martinordovas/Kernote/wiki/Accounts-and-Sync)
- [Settings, Appearance & Notifications](https://github.com/martinordovas/Kernote/wiki/Settings-Appearance-and-Notifications)
- [Deployment](https://github.com/martinordovas/Kernote/wiki/Deployment)
