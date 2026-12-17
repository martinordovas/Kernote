# 🚢 Deployment

> **TL;DR** — Push to `release/**` → CI runs → `deploy-preprod.sh` runs on the server over SSH → builds and atomically switches a timestamped release behind Nginx on loopback + Cloudflare Tunnel. Production deploy is prepared for `main` but skipped until configured.

## 🔀 Gitflow & CI/CD

```mermaid
flowchart LR
  F["feature/*"] -->|PR + CI| D["develop"]
  D -->|cut release| R["release/X.Y.Z"]
  R -->|CI + deploy| P["🚀 preprod<br/>pre.kernote.org"]
  R -->|merge| M["main"]
  M -->|CI + deploy| PROD["🏭 production<br/>(when configured)"]
  R -->|tag vX.Y.Z| REL["📦 GitHub Release"]
```

- CI validates Rust (`fmt`, `clippy`, `test`) and Web (`npm ci`, Prettier, `check:api`, tests, production build) on PRs and pushes to `develop`, `main`, `release/**`.
- Releases package `kernote-server` + web bundle + `openapi.json` on `v*` tags.
- Full workflow/secrets reference: [docs/ci-cd.md](https://github.com/martinordovas/Kernote/blob/develop/docs/ci-cd.md).

## 🏗️ Preprod architecture

```text
🌐 Browser
   │ https://pre.kernote.org
   ▼
☁️ Cloudflare Tunnel
   │ http://127.0.0.1:8088
   ▼
🟢 Nginx (loopback 127.0.0.1:8088)
   ├── /       → /opt/kernote-preprod/current-web (Angular PWA)
   └── /api/*  → 127.0.0.1:8788 (Rust API, systemd, user kernote)
                    ├── /var/lib/kernote-preprod/kernote.db (SQLite WAL)
                    └── Mailpit 127.0.0.1:1125 SMTP · 127.0.0.1:8026 UI
```

All backend services bind to loopback; only Cloudflare Tunnel exposes the public hostname.

## 🔑 Configure GitHub Environment `preprod`

Settings → Environments → **New environment** → `preprod`:

| Name | Kind | Needed | Purpose |
| :--- | :--- | :---: | :--- |
| `PREPROD_HOST` | secret | ✅ | SSH host |
| `PREPROD_USER` | secret | ✅ | SSH user with `sudo -n` |
| `PREPROD_SSH_KEY` | secret | ✅ | Private SSH deploy key |
| `PREPROD_SSH_KNOWN_HOSTS` | secret | recommended | Pinned `known_hosts` lines (else `ssh-keyscan`) |
| `PREPROD_PORT` | variable | optional | SSH port (default `22`) |
| `PREPROD_DEPLOY_SCRIPT` | variable | optional | Default `/opt/kernote-preprod/repo/scripts/deploy-preprod.sh` |

> [!WARNING]
> If the required secrets are absent, the deploy workflow logs a warning and skips instead of failing the release push. Restrict the environment to `release/**` branches (and reviewers) and pin `PREPROD_SSH_KNOWN_HOSTS`.

## 🛠️ One-time server setup

```bash
sudo mkdir -p /opt/kernote-preprod
sudo git clone https://github.com/martinordovas/Kernote.git /opt/kernote-preprod/repo
sudo /opt/kernote-preprod/repo/scripts/deploy-preprod.sh
```

Cloudflare Tunnel: public hostname `pre.kernote.org` → service `http://127.0.0.1:8088`.

## 📦 What each deploy does

| Step | Details |
| :--- | :--- |
| 1. Source | Auto-detects newest `release/X.Y.Z` on origin (or uses `--branch`), then `git fetch` + hard reset to `origin/<branch>` |
| 2. Dependencies | Installs packages, Rust via rustup and Node.js 24 LTS if missing |
| 3. Build | `cargo build --release -p kernote-server`; `npm ci && npm run build` |
| 4. Config | Preserves `/etc/kernote-preprod.env`; writes systemd units + Nginx config + security headers snippet |
| 5. Publish | Timestamped dir in `/opt/kernote-preprod/releases/`; atomic symlink swaps for `current-web` and `bin/kernote-server` |
| 6. Restart | `nginx -t`, reload Nginx, restart Mailpit + API |
| 7. Health | API `/api/health` (up to 30s), Nginx proxy check, HTML check, Mailpit service check |
| 8. Prune | Keeps newest 3 releases |

Manual deploy on the server:

```bash
sudo /opt/kernote-preprod/repo/scripts/deploy-preprod.sh
# auto-detects newest release/X.Y.Z; override with --branch release/1.1.0
# --no-pull builds the current checkout without git fetch/reset
```

## 🗂️ Server paths

| Path | Notes |
| :--- | :--- |
| `/opt/kernote-preprod/repo` | Git checkout |
| `/opt/kernote-preprod/releases/<timestamp>/` | Binary + web assets (newest 3 kept) |
| `/opt/kernote-preprod/current-web` | Active web release symlink |
| `/opt/kernote-preprod/bin/kernote-server` | Active API binary symlink |
| `/var/lib/kernote-preprod/kernote.db` | SQLite WAL database (`kernote:kernote`, dir `0750`) |
| `/etc/kernote-preprod.env` | Runtime env (`root:kernote`, `0640`; preserved between deploys) |
| `/etc/nginx/conf.d/kernote-preprod.conf` | Nginx site on `127.0.0.1:8088` |
| `/etc/nginx/snippets/kernote-security-headers.conf` | CSP + security headers included in locations with `add_header` |

## 📬 Reading Mailpit over SSH

```bash
ssh -L 8026:127.0.0.1:8026 <user>@<server>
# then open http://127.0.0.1:8026 locally
```

Mailpit UI/SMTP are loopback only; never proxy them through the public tunnel. Confirmation links use `#token=...` fragments and Nginx disables access logging for `/verify-email`.

## 🏭 Production deployment

`Deploy production` workflow runs after CI on `main` when these exist in the `production` environment:

| Name | Kind | Notes |
| :--- | :--- | :--- |
| `PROD_HOST`, `PROD_USER`, `PROD_SSH_KEY` | secrets | SSH access |
| `PROD_SSH_KNOWN_HOSTS` | secret | Recommended pinned host key |
| `PROD_PORT` | variable | Optional, default 22 |
| `PROD_DEPLOY_SCRIPT` | variable | Required remote script path |

Until configured it skips with a warning. No production server-side deploy script exists in the repo yet — adapt `scripts/deploy-preprod.sh` for production paths/domain first.

## 🔐 Security & backups

- Browser CORS is off by default; set `KERNOTE_CORS_ORIGINS` only if needed.
- Nginx sends CSP (`script-src 'self'`, `style-src 'self' 'unsafe-inline'`), `X-Content-Type-Options`, `X-Frame-Options`, `Referrer-Policy`, `Permissions-Policy`, HSTS.
- Back up SQLite safely:
  ```bash
  sqlite3 /var/lib/kernote-preprod/kernote.db ".backup '/safe/path/kernote-$(date +%F).db'"
  ```
- Health failure currently leaves logs via `journalctl -u kernote-preprod -n 80 --no-pager`; check Nginx with `systemctl status nginx` / `journalctl -u nginx`.
- Never commit `kernote.db`, `.env` or SSH keys.

## 🔗 More

- [Configuration](https://github.com/martinordovas/Kernote/wiki/Configuration)
- [Troubleshooting](https://github.com/martinordovas/Kernote/wiki/Troubleshooting)
- [Repo deployment guide](https://github.com/martinordovas/Kernote/blob/develop/docs/deployment.md) · [CI/CD reference](https://github.com/martinordovas/Kernote/blob/develop/docs/ci-cd.md)
