# ⚙️ Configuration

> **TL;DR** — Local defaults need no configuration. Tune the server with `KERNOTE_*` environment variables; production preprod keeps its settings in `/etc/kernote-preprod.env`.

## 🦀 Server environment variables

| Variable | Default | Purpose |
| :--- | :--- | :--- |
| `KERNOTE_DB_PATH` | `kernote.db` | SQLite database file |
| `KERNOTE_BIND` | `127.0.0.1:8787` | Listen address |
| `KERNOTE_SCHEDULER_INTERVAL_SECS` | `15` | Scheduler tick interval (> 0) |
| `KERNOTE_SCHEDULER` | enabled | `off`, `false` or `0` disables ticks |
| `KERNOTE_SMTP_HOST` | `127.0.0.1` | SMTP server for confirmation emails |
| `KERNOTE_SMTP_PORT` | `1025` | SMTP port (Mailpit default) |
| `KERNOTE_SMTP_FROM` | `Kernote <no-reply@kernote.local>` | Sender header/envelope |
| `KERNOTE_PUBLIC_URL` | `http://localhost:4300` | Base URL for confirmation links (`http://`/`https://`) |
| `KERNOTE_CORS_ORIGINS` | unset | Exact comma-separated cross-origin allowlist; leave unset when using the same-origin Nginx proxy |
| `RUST_LOG` | `kernote_server=info,tower_http=info` | Tracing filter |

> [!NOTE]
> Legacy `KERNO_*` names and an existing sibling `kerno.db` are still supported. CLI: `--help`, `--version`, `--print-openapi`.

## 📬 Email & Mailpit

- Local default: plain SMTP on `127.0.0.1:1025`, web inbox `http://127.0.0.1:8026` (`docker compose up -d mailpit`).
- Confirmation emails are `multipart/alternative`: a branded HTML version (Kernote header, CTA button, fallback link, feature summary) plus a plain-text fallback.
- Confirmation links: `${KERNOTE_PUBLIC_URL}/verify-email#token=...` — token in URL fragment, single-use, hashed in SQLite, 24h expiry, removed from address bar on load.
- If mail delivery fails, registration still succeeds; use **Resend confirmation email** in the account dialog (surfaces 503 on delivery failure).
- Plain unauthenticated SMTP only for now; a TLS/auth relay is not supported yet.

## 🔐 Auth rate limits

| Endpoint | Limit per 15 minutes |
| :--- | :--- |
| Login | 10 per account + 30 per client IP |
| Register | 10 per client IP |
| Verify email | 30 per client IP |
| Resend confirmation | 3 per account + 10 per client IP |

Throttled responses are `429` JSON `{ code: "rate_limited", message: ... }` with `Retry-After`. Client IP comes from `X-Forwarded-For` first value / `X-Real-IP` (set by Nginx in production).

## 🗄️ Storage

| What | Where |
| :--- | :--- |
| Server database | `KERNOTE_DB_PATH` (WAL mode, auto-migrated) |
| Browser data | IndexedDB `kernote` (items, rules, notifications, outbox, cursor, settings) |
| Browser local prefs | `localStorage` keys `kernote.theme`, `kernote.accent`, `kernote.auth.token`, `kernote.auth.user` (legacy `kerno.*` migrated) |
| Theme pre-paint | `web/public/theme-init.js` (external for strict CSP) |

> [!WARNING]
> `kernote.db*` files contain private user data and password/session hashes. Never commit or share them. Back up with `sqlite3 kernote.db ".backup backup.db"`.

## 🛡️ Security defaults

- Browser CORS disabled unless `KERNOTE_CORS_ORIGINS` lists exact origins.
- Preprod Nginx adds CSP/security headers from `/etc/nginx/snippets/kernote-security-headers.conf`.
- Auth endpoints throttled; unknown-email login does dummy Argon2 work; Argon2 runs off the DB connection.
- Session tokens in `localStorage`; 30-day expiry; 401 preserves local data/outbox and asks to re-authenticate.

## 🔗 Next

- [Deployment](https://github.com/martinordovas/Kernote/wiki/Deployment)
- [Troubleshooting](https://github.com/martinordovas/Kernote/wiki/Troubleshooting)
- [Repo configuration guide](https://github.com/martinordovas/Kernote/blob/develop/docs/configuration.md)
