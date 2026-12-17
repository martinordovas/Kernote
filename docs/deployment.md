# 🚢 Deployment

> [!NOTE]
> Kernote targets a simple self-hosted setup: a single Linux server running the Rust API, Nginx on loopback and a Cloudflare Tunnel. CI validates changes and deploys the `release/**` branch to preprod.

## 🔀 Branch & environment flow

```mermaid
flowchart LR
  F["feature/*"] -->|PR| D["develop"]
  D -->|cut release| R["release/X.Y.Z"]
  R -->|CI success| P["🚀 preprod<br/>pre.kernote.org"]
  R -->|merge| M["main"]
  M -->|CI success| PROD["🏭 production<br/>when configured"]
  R -->|tag vX.Y.Z| REL["📦 GitHub Release"]
```

| Branch / tag | What happens |
| :--- | :--- |
| Feature branch | CI runs on PRs into `develop`, `main` or `release/**`; no push workflow on the feature branch. |
| `develop` | CI only (Rust checks + Web checks). |
| `release/**` | CI → automatic preprod deploy on success. |
| `main` | CI → production deploy workflow (skipped until production secrets/script are configured). |
| Tag `v*` | CI → Linux release package + GitHub Release. |

See [`ci-cd.md`](ci-cd.md) for every workflow trigger and GitHub Environment setting.

## 🏗️ Preprod architecture

```text
🌐 Browser
   │ HTTPS
   ▼
☁️ Cloudflare Tunnel  pre.kernote.org
   │ http://127.0.0.1:8088
   ▼
🟢 Nginx (loopback 127.0.0.1:8088)
   ├── /           → /opt/kernote-preprod/current-web (Angular PWA)
   └── /api/*      → http://127.0.0.1:8788 (Rust API)
                        │
                        ├── /var/lib/kernote-preprod/kernote.db (SQLite WAL)
                        └── Mailpit SMTP 127.0.0.1:1125 · inbox 127.0.0.1:8026
```

| Service | Bind address | Notes |
| :--- | :--- | :--- |
| Nginx | `127.0.0.1:8088` | Public via Cloudflare Tunnel |
| Kernote API | `127.0.0.1:8788` | systemd `kernote-preprod.service`, user `kernote` |
| Mailpit SMTP | `127.0.0.1:1125` | Local confirmation email inbox |
| Mailpit UI | `127.0.0.1:8026` | Loopback only; access via SSH tunnel |

## 📦 What `scripts/deploy-preprod.sh` does

Run on the server as root (or via the GitHub preprod workflow over SSH):

```bash
sudo /opt/kernote-preprod/repo/scripts/deploy-preprod.sh
# auto-detects the newest release/X.Y.Z branch on origin
# override with: --branch release/1.1.0
# also available: --no-pull
```

| Step | Result |
| :--- | :--- |
| 1. Source update | Auto-detects the newest `release/X.Y.Z` on origin (or uses `--branch`), then `git fetch` / hard reset to `origin/<branch>` |
| 2. System packages | Installs curl, CA certs, xz, build tools and Nginx if missing |
| 3. Toolchains | Installs Rust via rustup and Node.js 24 LTS if missing |
| 4. Build | `cargo build --release -p kernote-server` + `npm ci && npm run build` |
| 5. Service setup | Creates `kernote` system user, data dir, systemd units, `/etc/kernote-preprod.env` (preserved on later deploys) |
| 6. Nginx | Writes `kernote-preprod.conf` + `kernote-security-headers.conf` snippet (CSP, nosniff, X-Frame-Options, Referrer-Policy, Permissions-Policy, HSTS) |
| 7. Atomic swap | Publishes a timestamped release under `/opt/kernote-preprod/releases/` and swaps `current-web` / `bin/kernote-server` symlinks |
| 8. Restart & health | Reloads Nginx, restarts Mailpit/API, checks `/api/health`, Nginx proxy, frontend HTML and Mailpit service |
| 9. Cleanup | Keeps only the newest 3 release directories |

## 🖥️ Server files & paths

| Path | Purpose / permissions |
| :--- | :--- |
| `/opt/kernote-preprod/repo` | Git checkout of the release branch |
| `/opt/kernote-preprod/releases/<timestamp>/` | Built binary + web assets (newest 3 kept) |
| `/opt/kernote-preprod/current-web` | Symlink to active web release |
| `/opt/kernote-preprod/bin/kernote-server` | Symlink to active API binary |
| `/var/lib/kernote-preprod/kernote.db` | SQLite database (`kernote:kernote`, dir `0750`) |
| `/etc/kernote-preprod.env` | Runtime env (`root:kernote`, `0640`; preserved between deploys) |
| `/etc/nginx/conf.d/kernote-preprod.conf` | Nginx SPA + `/api` proxy on loopback |
| `/etc/nginx/snippets/kernote-security-headers.conf` | Shared security headers/CSP included in Nginx locations |
| `/etc/systemd/system/kernote-preprod.service` | API service (`User=kernote`, hardening flags, `EnvironmentFile`) |
| `/etc/systemd/system/kernote-preprod-mailpit.service` | Loopback Mailpit service |

## 🛠️ One-time server setup

```bash
sudo mkdir -p /opt/kernote-preprod
sudo git clone https://github.com/martinordovas/Kernote.git /opt/kernote-preprod/repo
sudo /opt/kernote-preprod/repo/scripts/deploy-preprod.sh
```

Then configure the Cloudflare Tunnel public hostname:

- Public hostname: `pre.kernote.org`
- Service: `http://127.0.0.1:8088`

To read confirmation emails over SSH:

```bash
ssh -L 8026:127.0.0.1:8026 <user>@<server>
# open http://127.0.0.1:8026
```

## 🔑 GitHub Actions preprod environment

Create a GitHub Environment named **`preprod`** (Settings → Environments) and add:

| Name | Kind | Required | Default | Purpose |
| :--- | :--- | :---: | :--- | :--- |
| `PREPROD_HOST` | secret | ✅ | — | SSH host of the preprod server |
| `PREPROD_USER` | secret | ✅ | — | SSH user with passwordless sudo (`sudo -n`) |
| `PREPROD_SSH_KEY` | secret | ✅ | — | Private SSH deploy key |
| `PREPROD_SSH_KNOWN_HOSTS` | secret | — | `ssh-keyscan` | Pinned `known_hosts` entries (recommended) |
| `PREPROD_PORT` | variable | — | `22` | SSH port |
| `PREPROD_DEPLOY_SCRIPT` | variable | — | `/opt/kernote-preprod/repo/scripts/deploy-preprod.sh` | Remote deploy script path |

> [!WARNING]
> If the three required secrets are missing, the deploy workflow prints a warning and skips deployment instead of failing the release push. Restrict the `preprod` environment to `release/**` branches (and reviewers), and pin `PREPROD_SSH_KNOWN_HOSTS` instead of relying on `ssh-keyscan`.

## 🏭 Production deployment

The production workflow (`deploy-production.yml`) is prepared for pushes to `main`:

```text
main push → CI success → production environment
  secrets: PROD_HOST, PROD_USER, PROD_SSH_KEY, optional PROD_SSH_KNOWN_HOSTS
  variables: PROD_DEPLOY_SCRIPT (required), PROD_PORT (default 22)
  remote command: sudo -n '<PROD_DEPLOY_SCRIPT>'
```

Until `PROD_HOST`, `PROD_USER`, `PROD_SSH_KEY` and `PROD_DEPLOY_SCRIPT` are configured, the workflow skips with a warning. No production server-side deploy script is included in the repo yet; adapt `scripts/deploy-preprod.sh` for the production host/paths/domain first.

## 🔐 Security checklist

- [x] Preprod API/Nginx/Mailpit bound to loopback behind Cloudflare Tunnel.
- [x] Nginx security headers/CSP snippet included in locations with their own `Cache-Control`.
- [x] Browser CORS disabled by default; optional exact allowlist via `KERNOTE_CORS_ORIGINS`.
- [x] Auth endpoints rate-limited (`429` + `Retry-After`); Argon2 runs off the DB connection; dummy hash for unknown emails.
- [x] Confirmation tokens use URL fragment `#token=...`; Nginx disables access logging for `/verify-email`; verification page strips tokens from the address bar.
- [x] Service runs as `kernote` with `NoNewPrivileges`, `PrivateTmp`, `ProtectHome`, `ProtectSystem=full`; env file is `0640 root:kernote`.
- [x] `/var/lib/kernote-preprod/kernote.db` directory is `0750`; never commit databases or `.env` files.
- [ ] Pin/verify third-party deployment downloads and pin deploys to the CI-tested commit (tracked in repo issues).
- [ ] Automatic rollback on failed health checks (tracked in repo issues).

> [!TIP]
> Back up the SQLite database with the SQLite backup command rather than copying live `-wal`/`-shm` files: `sqlite3 /var/lib/kernote-preprod/kernote.db ".backup '/safe/path/kernote-backup.db'"`.

## 🔗 Related

- [CI/CD workflows and secrets](ci-cd.md)
- [Configuration & env vars](configuration.md)
- [Wiki: Deployment guide](https://github.com/martinordovas/Kernote/wiki/Deployment)
