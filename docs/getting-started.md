# 🚀 Getting started

> [!NOTE]
> This guide gets the full stack running locally in a few minutes. For every user-facing feature, see the [Kernote Wiki](https://github.com/martinordovas/Kernote/wiki).

## ✅ Prerequisites

| Tool | Version / notes |
| :--- | :--- |
| 🦀 Rust + Cargo | Stable toolchain (tested with Rust 1.100) |
| 🟢 Node.js + npm | Node 22.22+, 24.15+ or 26+ (Angular 22 requirement; CI uses 24) |
| 🗄️ SQLite | Bundled through SQLx; `sqlite3` CLI is optional |
| 📬 Docker | Optional — runs local Mailpit for confirmation emails |
| 🐙 Git | Clone the repository |

## 🧱 Run the stack locally

### 1. Start Mailpit (local email inbox)

```bash
docker compose up -d mailpit
```

- SMTP: `127.0.0.1:1025`
- Web inbox: <http://127.0.0.1:8026>
- Without Compose:
  ```bash
  docker run -d --rm --name kernote-mailpit \
    -p 127.0.0.1:1025:1025 -p 127.0.0.1:8026:8025 axllent/mailpit:latest
  ```

### 2. Start the Rust API

```bash
cargo run -p kernote-server
```

| Item | Default |
| :--- | :--- |
| API | <http://127.0.0.1:8787> |
| Health check | <http://127.0.0.1:8787/api/health> |
| OpenAPI contract | <http://127.0.0.1:8787/api/openapi.json> |
| SQLite database | `./kernote.db` (WAL mode, auto-migrated) |

### 3. Start the Angular web client

```bash
cd web
npm install
npm start
```

Open <http://localhost:4300>. The dev server proxies `/api` to `http://127.0.0.1:8787` (see `web/proxy.conf.json`).

## 🎯 First steps in the app

1. **Capture a note** in the composer at the top of **Notes** and press **Save** (or `Ctrl/Cmd + Enter`).
2. Expand **Task**, **Reminder**, **Checklist** or **Labels** to add structure.
3. Open **Settings → Synchronization** to see sync status and optional sign-in.
4. Create an account from the navbar; the confirmation email arrives in Mailpit at <http://127.0.0.1:8026>. Its link uses `/verify-email#token=...` so the token stays in the URL fragment.

> [!TIP]
> Everything works as a guest without an account. Signing in adopts local guest notes/rules/settings into the account and enables sync across devices.

## 📦 Production build

```bash
cd web
npm run build
# static files: web/dist/web/browser
```

Serve `web/dist/web/browser` from any static host or reverse proxy that:

1. falls back to `index.html` for client-side routes (`/notes`, `/due`, `/labels`, `/rules`, `/verify-email`);
2. forwards `/api/*` to the Kernote server;
3. sends the security headers documented in [`deployment.md`](deployment.md).

The production build registers `ngsw-worker.js` to cache only the app shell (HTML, JS, CSS, manifest/fonts). Data stays in IndexedDB and `/api/**` is never cached.

## 🔗 Next steps

- ⚙️ [Configuration](configuration.md) — environment variables, SMTP, auth limits, CORS.
- 🚢 [Deployment](deployment.md) — preprod server, Cloudflare Tunnel, Nginx, systemd.
- 🧭 [Wiki](https://github.com/martinordovas/Kernote/wiki) — how to use every part of the app.
