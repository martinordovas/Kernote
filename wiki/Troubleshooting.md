# 🛠️ Troubleshooting

> **Quick fixes for the most common local, sync, email and deployment issues.**

## 📬 Email / Mailpit

| Symptom | Fix |
| :--- | :--- |
| No confirmation email appears | Check Mailpit is running on `127.0.0.1:1025`; open <http://127.0.0.1:8026>. Registration still succeeds if delivery fails — use **Resend confirmation email**. |
| Mailpit port conflict | `compose.yaml` binds `127.0.0.1:1025` and `127.0.0.1:8026`; stop any conflicting local mail service or change ports and set `KERNOTE_SMTP_PORT`. |
| Confirmation link says invalid/expired | Tokens are single-use and expire in 24h; sign in and resend a fresh one. Ensure `KERNOTE_PUBLIC_URL` matches the URL you open. |
| Resend returns “could not send” | SMTP is unreachable; check Mailpit/relay logs and server logs. Wait for rate-limit cooldown if 429. |

## 🔐 Accounts & login

| Symptom | Fix |
| :--- | :--- |
| “Too many attempts” (429) | Auth rate limits: login 10/15 min per account + 30 per IP; wait for `Retry-After` (or restart server for local dev; limiter is in-memory). |
| Session expired notice | Sign in again with the **same email**; local notes/outbox are preserved and sync resumes. Signing into a different account is blocked while preserved data exists. |
| “This browser has saved changes from another email” | Sign in with that account to sync them; explicit sign-out or clearing site data discards local preserved data. |
| Can’t sign out with pending changes | Connect to the server and retry; sign-out refuses to discard unsynced edits. |

## 🔄 Sync & offline

| Symptom | Fix |
| :--- | :--- |
| Pending count stays > 0 | Open **Settings → Synchronization** to see status/error; press **Sync now**. Check network/server availability and that `/api` is forwarded correctly by the reverse proxy. |
| Sync error after server DB reset | Client detects cursor-ahead and performs a full resync while keeping outbox; pending conflicts converge server-wins. |
| Offline reload fails | Service worker only runs in production builds (`npm run build` served over HTTP(S)), not `npm start` or `file://`. Load once online first. |
| Old UI after deploy | Reload once; service worker updates cached app shell. Check DevTools → Application → Service Workers. |
| Persistence warning in Settings | IndexedDB unavailable (private mode/restricted storage) — data lasts only for the tab session. |

## 🔔 Reminders & notifications

| Symptom | Fix |
| :--- | :--- |
| Reminder hasn’t fired yet | Scheduler ticks every 15s by default; ensure server is running and `KERNOTE_SCHEDULER` isn’t `off`; item must be open (not done/archived). |
| Browser notification didn’t show | Enable permission in **Settings → Browser notifications**; app must be open/syncing (no Web Push while closed); fresh unread notifications only (5 min window). |
| Notification appears in bell but not OS | Check OS/browser do-not-disturb and site notification permission (`Blocked` badge). |
| Repeating reminder drifted by 1h | Timestamps are UTC/fixed-offset; after a DST change, edit/save the reminder time or weekday selection. |

## 🧭 UI & mobile

| Symptom | Fix |
| :--- | :--- |
| Custom picker closes when keyboard opens | Expected fixed in recent builds; resize viewport via `visualViewport`; update production build. |
| Card overdue badge stale | Fixed in latest builds; reload if running an older cached app shell. |
| Search missing notes | Search covers title, body, labels and checklist; clear label/archive filters or use **Clear filters**. |
| Archived note disappeared | Switch to the **Archived** filter chip on Notes. |

## 🚢 Deployment

| Symptom | Fix |
| :--- | :--- |
| Deploy workflow skipped with warning | Configure `preprod` environment secrets `PREPROD_HOST`, `PREPROD_USER`, `PREPROD_SSH_KEY` (and recommended `PREPROD_SSH_KNOWN_HOSTS`). |
| Nginx fails to start | Check port `8088` is free and `/etc/nginx/conf.d/default.conf`/default site doesn’t conflict; run `nginx -t`; deploy script reloads/starts Nginx. |
| Health check fails | Inspect `journalctl -u kernote-preprod -n 80 --no-pager`; API must listen on `127.0.0.1:8788`, DB dir writable by user `kernote`. |
| Cloudflare Tunnel 502 | Ensure tunnel routes `pre.kernote.org` → `http://127.0.0.1:8088` and Nginx is running. |
| Email in preprod | Mailpit is loopback-only: `ssh -L 8026:127.0.0.1:8026 <user>@<server>` then open `http://127.0.0.1:8026`. |
| Backup | Use `sqlite3 /var/lib/kernote-preprod/kernote.db ".backup '/safe/path/backup.db'"`; never copy live `-wal`/`-shm` files alone. |

## 🆘 Still stuck?

Collect useful details before opening an issue:

- What you expected vs what happened (include exact error text from **Settings** or browser console).
- Whether you’re guest or signed in, and online/offline.
- Server logs (`journalctl -u kernote-preprod -n 80 --no-pager` in preprod).
- Do **not** share tokens, `.env`, private keys or `kernote.db`.

[Open an issue](https://github.com/martinordovas/Kernote/issues) · [Configuration](https://github.com/martinordovas/Kernote/wiki/Configuration) · [Deployment](https://github.com/martinordovas/Kernote/wiki/Deployment)
