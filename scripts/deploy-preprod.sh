#!/usr/bin/env bash
# One-script preprod deployment for Kernote (runs on the server itself).
#
# What it does on every run:
#   1. Pulls the latest gitflow release/X.Y.Z branch from origin (or --branch).
#   2. Installs system packages, Rust and Node.js 24 LTS if missing.
#   3. Builds the Rust API and the Angular production frontend.
#   4. Installs/refreshes systemd services for the API and local Mailpit.
#   5. Writes the local Nginx reverse proxy on 127.0.0.1:8088 (SPA + /api proxy).
#   6. Swaps the new release atomically, restarts services and runs health checks.
#
# First setup on the server (as root):
#   sudo mkdir -p /opt/kernote-preprod
#   sudo git clone https://github.com/martinordovas/Kernote.git /opt/kernote-preprod/repo
#   sudo /opt/kernote-preprod/repo/scripts/deploy-preprod.sh
#
# Update later (on the server):
#   sudo /opt/kernote-preprod/repo/scripts/deploy-preprod.sh
#
# Options:
#   --no-pull          Build the current checkout without fetching/resetting git.
#   --branch <branch>  Git branch to deploy (default: highest release/X.Y.Z on origin).
#
# Cloudflare Tunnel:
#   Public hostname: pre.kernote.org
#   Service:         http://127.0.0.1:8088
#
# Mailpit is bound to loopback only (SMTP 127.0.0.1:1125, web UI 127.0.0.1:8026).
# To open its inbox from your computer:
#   ssh -L 8026:127.0.0.1:8026 <user>@<server>
#
# Runtime settings live in /etc/kernote-preprod.env and are preserved between
# deploys (edit it to point to a real SMTP server later).

set -euo pipefail

# ---- Configuration ---------------------------------------------------------
DOMAIN="pre.kernote.org"
BRANCH=""
APP_DIR="/opt/kernote-preprod"
DATA_DIR="/var/lib/kernote-preprod"
ENV_FILE="/etc/kernote-preprod.env"
SERVICE_NAME="kernote-preprod"
SERVICE_USER="kernote"
BACKEND_PORT="8788"
WEB_PORT="8088"
MAILPIT_SMTP_PORT="1125"
MAILPIT_UI_PORT="8026"
KEEP_RELEASES="3"

NO_PULL=0
while [ "$#" -gt 0 ]; do
  case "$1" in
    --no-pull)
      NO_PULL=1
      shift
      ;;
    --branch)
      [ "$#" -ge 2 ] || { printf 'Missing value for --branch\n' >&2; exit 2; }
      BRANCH="$2"
      shift 2
      ;;
    --branch=*)
      BRANCH="${1#*=}"
      shift
      ;;
    -h|--help)
      sed -n '2,34p' "$0"
      exit 0
      ;;
    *)
      printf 'Unknown option: %s\n' "$1" >&2
      exit 2
      ;;
  esac
done

log() { printf '\n==> %s\n' "$*"; }
die() { printf 'Error: %s\n' "$*" >&2; exit 1; }

[ "$(id -u)" -eq 0 ] || die "Run this script as root: sudo $0"
command -v systemctl >/dev/null 2>&1 || die "systemd is required on this server."
command -v git >/dev/null 2>&1 || die "git is required on this server."
if [ -n "$BRANCH" ]; then
  git check-ref-format --branch "$BRANCH" >/dev/null 2>&1 \
    || die "Invalid branch name: $BRANCH"
fi

# Run from a temporary copy so the git hard-reset below cannot modify the
# script file while bash is still reading it.
if [ -z "${KERNOTE_DEPLOY_STAGED:-}" ]; then
  STAGE_DIR="$(mktemp -d)"
  cp "$0" "$STAGE_DIR/deploy-preprod.sh"
  REPO_DIR="$(cd "$(dirname "$0")/.." && pwd)"
  exec env \
    KERNOTE_DEPLOY_STAGED=1 \
    KERNOTE_DEPLOY_STAGE_DIR="$STAGE_DIR" \
    KERNOTE_DEPLOY_REPO="$REPO_DIR" \
    bash "$STAGE_DIR/deploy-preprod.sh" "$@"
fi
if [ -n "${KERNOTE_DEPLOY_STAGE_DIR:-}" ]; then
  trap 'rm -rf "$KERNOTE_DEPLOY_STAGE_DIR"' EXIT
fi

REPO_DIR="${KERNOTE_DEPLOY_REPO:?missing repository path}"
cd "$REPO_DIR"

git_deploy() {
  git -C "$REPO_DIR" -c safe.directory="$REPO_DIR" "$@"
}

export PATH="/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:/root/.cargo/bin:${HOME:-/root}/.cargo/bin:${PATH}"

# ---- Package manager -------------------------------------------------------
if command -v apt-get >/dev/null 2>&1; then
  PKG_MANAGER="apt"
  BASE_PACKAGES=(curl ca-certificates xz-utils build-essential nginx)
elif command -v dnf >/dev/null 2>&1; then
  PKG_MANAGER="dnf"
  BASE_PACKAGES=(curl ca-certificates xz gcc gcc-c++ make nginx)
elif command -v pacman >/dev/null 2>&1; then
  PKG_MANAGER="pacman"
  BASE_PACKAGES=(curl ca-certificates xz base-devel nginx)
else
  die "Unsupported Linux distribution (need apt-get, dnf or pacman)."
fi

pkg_install() {
  case "$PKG_MANAGER" in
    apt)
      DEBIAN_FRONTEND=noninteractive apt-get update -y
      DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends "$@"
      ;;
    dnf) dnf install -y "$@" ;;
    pacman) pacman -Sy --noconfirm "$@" ;;
  esac
}

# ---- Source update ---------------------------------------------------------
if [ "$NO_PULL" -eq 0 ]; then
  if [ -z "$BRANCH" ]; then
    BRANCH="$(
      git_deploy ls-remote --heads origin 'refs/heads/release/*' 2>/dev/null \
        | awk '{print $2}' \
        | sed 's#^refs/heads/##' \
        | grep -E '^release/[0-9]+\.[0-9]+\.[0-9]+$' \
        | sort -V \
        | tail -n 1 \
        || true
    )"
    [ -n "$BRANCH" ] || die "No release/X.Y.Z branch found on origin; pass --branch <branch>."
    git check-ref-format --branch "$BRANCH" >/dev/null 2>&1 \
      || die "Invalid release branch name: $BRANCH"
    log "Auto-detected release branch: ${BRANCH}"
  fi
  log "Updating source from origin/${BRANCH}"
  git_deploy fetch origin "$BRANCH"
  git_deploy checkout -f -B "$BRANCH" "origin/${BRANCH}"
  git_deploy reset --hard "origin/${BRANCH}"
else
  log "Skipping git pull (--no-pull)"
fi

# ---- System dependencies ---------------------------------------------------
log "Installing system packages"
pkg_install "${BASE_PACKAGES[@]}"

# ---- Rust ------------------------------------------------------------------
if ! command -v cargo >/dev/null 2>&1; then
  log "Installing Rust toolchain (rustup)"
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
  export PATH="/root/.cargo/bin:${HOME:-/root}/.cargo/bin:${PATH}"
fi
hash -r
command -v cargo >/dev/null 2>&1 || die "cargo was not installed correctly."

# ---- Node.js 24 LTS --------------------------------------------------------
node_version_ok() {
  command -v node >/dev/null 2>&1 || return 1
  local version major minor rest
  version="$(node -v | sed 's/^v//')"
  major="${version%%.*}"
  rest="${version#*.}"
  minor="${rest%%.*}"
  if [ "$major" -eq 22 ] && [ "$minor" -ge 22 ]; then return 0; fi
  if [ "$major" -eq 24 ] && [ "$minor" -ge 15 ]; then return 0; fi
  if [ "$major" -ge 26 ]; then return 0; fi
  return 1
}

install_node() {
  local arch base sums tarball expected actual tmp
  case "$(uname -m)" in
    x86_64) arch="x64" ;;
    aarch64|arm64) arch="arm64" ;;
    armv7l) arch="armv7l" ;;
    *) die "Unsupported architecture for Node.js: $(uname -m)" ;;
  esac
  base="https://nodejs.org/dist/latest-v24.x"
  sums="$(curl -fsSL "$base/SHASUMS256.txt")"
  tarball="$(printf '%s\n' "$sums" | awk -v suffix="linux-${arch}.tar.xz" \
    'substr($2, length($2) - length(suffix) + 1) == suffix { print $2; exit }')"
  [ -n "$tarball" ] || die "Could not resolve the Node.js tarball for ${arch}."
  expected="$(printf '%s\n' "$sums" | awk -v file="$tarball" '$2 == file { print $1; exit }')"
  tmp="$(mktemp -d)"
  curl -fsSL "$base/$tarball" -o "$tmp/$tarball"
  actual="$(sha256sum "$tmp/$tarball" | awk '{ print $1 }')"
  [ "$expected" = "$actual" ] || die "Node.js checksum mismatch."
  tar -xJf "$tmp/$tarball" -C /usr/local --strip-components=1
  rm -rf "$tmp"
  hash -r
}

if node_version_ok; then
  log "Using Node.js $(node -v)"
else
  log "Installing Node.js 24 LTS into /usr/local"
  install_node
  node_version_ok || die "Installed Node.js $(node -v) is not supported by Angular 22."
fi

# ---- Build -----------------------------------------------------------------
log "Building Kernote API (release)"
cargo build --release -p kernote-server

log "Building Kernote web client (production)"
(
  cd "$REPO_DIR/web"
  npm ci --no-audit --no-fund
  npm run build
)
[ -d "$REPO_DIR/web/dist/web/browser" ] || die "Frontend build output was not found."

# ---- Service user and directories -----------------------------------------
log "Preparing service user and directories"
if ! getent group "$SERVICE_USER" >/dev/null 2>&1; then
  groupadd --system "$SERVICE_USER"
fi
if ! id -u "$SERVICE_USER" >/dev/null 2>&1; then
  NOLOGIN="$(command -v nologin || true)"
  [ -n "$NOLOGIN" ] || NOLOGIN="/usr/sbin/nologin"
  useradd --system --gid "$SERVICE_USER" --home-dir "$DATA_DIR" --shell "$NOLOGIN" "$SERVICE_USER"
fi
install -d -m 0755 "$APP_DIR" "$APP_DIR/bin" "$APP_DIR/releases"
install -d -o "$SERVICE_USER" -g "$SERVICE_USER" -m 0750 "$DATA_DIR"

# ---- Environment file (preserved across deploys) ---------------------------
if [ ! -f "$ENV_FILE" ]; then
  log "Creating ${ENV_FILE}"
  MAIL_FROM_DOMAIN="${DOMAIN#pre.}"
  cat > "$ENV_FILE" <<EOF
# Kernote preprod runtime settings. Edit this file and run
#   sudo systemctl restart ${SERVICE_NAME}
# to apply changes without rebuilding.
KERNOTE_DB_PATH=${DATA_DIR}/kernote.db
KERNOTE_BIND=127.0.0.1:${BACKEND_PORT}
KERNOTE_SCHEDULER_INTERVAL_SECS=15
KERNOTE_SMTP_HOST=127.0.0.1
KERNOTE_SMTP_PORT=${MAILPIT_SMTP_PORT}
KERNOTE_SMTP_FROM="Kernote <no-reply@${MAIL_FROM_DOMAIN}>"
KERNOTE_PUBLIC_URL=https://${DOMAIN}
# Comma-separated exact browser origins allowed to call the API cross-origin.
# Leave empty for same-origin production (Nginx proxies /api on this host).
# KERNOTE_CORS_ORIGINS=http://localhost:4300
RUST_LOG=kernote_server=info,tower_http=info
EOF
  chown root:"$SERVICE_USER" "$ENV_FILE"
  chmod 0640 "$ENV_FILE"
else
  log "Keeping existing ${ENV_FILE}"
  # Earlier versions pointed the app to Mailpit on 1025. If the env file still
  # uses that managed local default, move it to the configured Mailpit port
  # without touching custom external SMTP settings.
  if grep -q '^KERNOTE_SMTP_HOST=127\.0\.0\.1$' "$ENV_FILE" \
    && grep -q '^KERNOTE_SMTP_PORT=1025$' "$ENV_FILE"; then
    sed -i "s/^KERNOTE_SMTP_PORT=1025$/KERNOTE_SMTP_PORT=${MAILPIT_SMTP_PORT}/" "$ENV_FILE"
    log "Updated Mailpit SMTP port in ${ENV_FILE} to ${MAILPIT_SMTP_PORT}"
  fi
fi

# ---- Mailpit ---------------------------------------------------------------
if [ ! -x /usr/local/bin/mailpit ]; then
  log "Installing Mailpit"
  case "$(uname -m)" in
    x86_64) MAILPIT_ARCH="amd64" ;;
    aarch64|arm64) MAILPIT_ARCH="arm64" ;;
    armv7l) MAILPIT_ARCH="arm" ;;
    *) die "Unsupported architecture for Mailpit: $(uname -m)" ;;
  esac
  MAILPIT_TMP="$(mktemp -d)"
  curl -fsSL \
    "https://github.com/axllent/mailpit/releases/latest/download/mailpit-linux-${MAILPIT_ARCH}.tar.gz" \
    -o "$MAILPIT_TMP/mailpit.tar.gz"
  tar -xzf "$MAILPIT_TMP/mailpit.tar.gz" -C "$MAILPIT_TMP"
  install -m 0755 "$MAILPIT_TMP/mailpit" /usr/local/bin/mailpit
  rm -rf "$MAILPIT_TMP"
fi

cat > /etc/systemd/system/${SERVICE_NAME}-mailpit.service <<EOF
[Unit]
Description=Kernote preprod Mailpit (local SMTP inbox)
After=network.target

[Service]
Type=simple
User=${SERVICE_USER}
Group=${SERVICE_USER}
ExecStart=/usr/local/bin/mailpit --smtp 127.0.0.1:${MAILPIT_SMTP_PORT} --listen 127.0.0.1:${MAILPIT_UI_PORT}
Restart=on-failure
RestartSec=5
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=full
ProtectHome=true

[Install]
WantedBy=multi-user.target
EOF

# ---- Nginx reverse proxy (fronted by Cloudflare Tunnel) --------------------
log "Configuring Nginx on 127.0.0.1:${WEB_PORT}"
install -d -m 0755 /etc/nginx/snippets
cat > /etc/nginx/snippets/kernote-security-headers.conf <<'EOF'
add_header Content-Security-Policy "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'self'; manifest-src 'self'; worker-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'" always;
add_header X-Content-Type-Options "nosniff" always;
add_header X-Frame-Options "DENY" always;
add_header Referrer-Policy "strict-origin-when-cross-origin" always;
add_header Permissions-Policy "camera=(), microphone=(), geolocation=(), payment=()" always;
add_header Strict-Transport-Security "max-age=31536000" always;
EOF
cat > /etc/nginx/conf.d/kernote-preprod.conf <<EOF
server {
    listen 127.0.0.1:${WEB_PORT};
    server_name ${DOMAIN};

    root ${APP_DIR}/current-web;
    index index.html;

    include /etc/nginx/snippets/kernote-security-headers.conf;

    # Slightly above the app's 16 MiB /api/sync limit so Axum can return a JSON
    # 413 ApiError instead of Nginx's HTML error page for near-limit requests.
    client_max_body_size 20m;

    location = /index.html {
        add_header Cache-Control "no-store";
        include /etc/nginx/snippets/kernote-security-headers.conf;
        try_files \$uri =404;
    }

    location = /ngsw-worker.js {
        add_header Cache-Control "no-cache";
        include /etc/nginx/snippets/kernote-security-headers.conf;
        try_files \$uri =404;
    }

    location = /ngsw.json {
        add_header Cache-Control "no-cache";
        include /etc/nginx/snippets/kernote-security-headers.conf;
        try_files \$uri =404;
    }

    # Confirmation tokens are sent in the URL fragment (never reaches the
    # server), but disable access logging for the verification route too so
    # legacy query-string links are not written to nginx logs.
    location = /verify-email {
        access_log off;
        add_header Cache-Control "no-store";
        include /etc/nginx/snippets/kernote-security-headers.conf;
        try_files \$uri /index.html;
    }

    location /api/ {
        proxy_pass http://127.0.0.1:${BACKEND_PORT};
        proxy_http_version 1.1;
        proxy_set_header Host \$host;
        proxy_set_header X-Real-IP \$remote_addr;
        proxy_set_header X-Forwarded-For \$proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto \$scheme;
        proxy_read_timeout 60s;
    }

    location / {
        try_files \$uri \$uri/ /index.html;
    }
}
EOF

# The server may already run another web server on port 80 (for example
# Apache). Remove Nginx's stock default site so Nginx only listens on WEB_PORT.
if [ -L /etc/nginx/sites-enabled/default ]; then
  rm -f /etc/nginx/sites-enabled/default
fi
if [ -f /etc/nginx/conf.d/default.conf ] && grep -qE 'listen[[:space:]]+.*80[[:space:]]+default_server' /etc/nginx/conf.d/default.conf; then
  rm -f /etc/nginx/conf.d/default.conf
fi

# ---- Atomic release swap ---------------------------------------------------
log "Publishing release artifacts"
RELEASE_ID="$(date -u +%Y%m%d%H%M%S)"
RELEASE_DIR="${APP_DIR}/releases/${RELEASE_ID}"
install -d -m 0755 "$RELEASE_DIR"
cp -a "$REPO_DIR/web/dist/web/browser" "$RELEASE_DIR/web"
chmod -R a+rX "$RELEASE_DIR/web"
install -m 0755 "$REPO_DIR/target/release/kernote-server" "$RELEASE_DIR/kernote-server"

ln -sfn "$RELEASE_DIR/web" "$APP_DIR/current-web.tmp"
mv -Tf "$APP_DIR/current-web.tmp" "$APP_DIR/current-web"
ln -sfn "$RELEASE_DIR/kernote-server" "$APP_DIR/bin/kernote-server.tmp"
mv -Tf "$APP_DIR/bin/kernote-server.tmp" "$APP_DIR/bin/kernote-server"

# ---- Backend service -------------------------------------------------------
cat > /etc/systemd/system/${SERVICE_NAME}.service <<EOF
[Unit]
Description=Kernote preprod API
After=network-online.target ${SERVICE_NAME}-mailpit.service
Wants=network-online.target

[Service]
Type=simple
User=${SERVICE_USER}
Group=${SERVICE_USER}
WorkingDirectory=${DATA_DIR}
EnvironmentFile=${ENV_FILE}
ExecStart=${APP_DIR}/bin/kernote-server
Restart=on-failure
RestartSec=5
NoNewPrivileges=true
PrivateTmp=true
ProtectHome=true
ProtectSystem=full
ReadWritePaths=${DATA_DIR}

[Install]
WantedBy=multi-user.target
EOF

log "Reloading services"
nginx -t
systemctl daemon-reload
systemctl enable nginx "${SERVICE_NAME}-mailpit" "$SERVICE_NAME" >/dev/null
if systemctl is-active --quiet nginx; then
  systemctl reload nginx || die "Nginx reload failed."
else
  if ! systemctl start nginx; then
    journalctl -u nginx -n 50 --no-pager || true
    die "Nginx failed to start."
  fi
fi
systemctl restart "${SERVICE_NAME}-mailpit"
systemctl restart "$SERVICE_NAME"

# ---- Health checks ---------------------------------------------------------
log "Waiting for Kernote API to become healthy"
HEALTHY=0
for _ in $(seq 1 30); do
  if curl -fsS "http://127.0.0.1:${BACKEND_PORT}/api/health" >/dev/null 2>&1; then
    HEALTHY=1
    break
  fi
  sleep 1
done
if [ "$HEALTHY" -ne 1 ]; then
  journalctl -u "$SERVICE_NAME" -n 80 --no-pager || true
  die "Kernote API did not become healthy on 127.0.0.1:${BACKEND_PORT}."
fi

curl -fsS -H "Host: ${DOMAIN}" "http://127.0.0.1:${WEB_PORT}/api/health" >/dev/null \
  || die "Nginx /api proxy check failed."
curl -fsS -H "Host: ${DOMAIN}" "http://127.0.0.1:${WEB_PORT}/" | grep -q '<app-root' \
  || die "Nginx frontend check failed."
systemctl is-active --quiet "${SERVICE_NAME}-mailpit" \
  || die "Mailpit service is not running."

# ---- Keep only the newest releases ----------------------------------------
mapfile -t RELEASE_DIRS < <(find "$APP_DIR/releases" -mindepth 1 -maxdepth 1 -type d | sort)
if [ "${#RELEASE_DIRS[@]}" -gt "$KEEP_RELEASES" ]; then
  for OLD_RELEASE in "${RELEASE_DIRS[@]:0:${#RELEASE_DIRS[@]}-$KEEP_RELEASES}"; do
    rm -rf "$OLD_RELEASE"
  done
fi

log "Preprod deployment complete"
cat <<EOF
  Public URL (via Cloudflare Tunnel): https://${DOMAIN}
  Cloudflare Tunnel service target:   http://127.0.0.1:${WEB_PORT}
  Local API:                          http://127.0.0.1:${BACKEND_PORT}
  Database:                           ${DATA_DIR}/kernote.db
  Environment file:                   ${ENV_FILE}
  Mailpit inbox (loopback only):      http://127.0.0.1:${MAILPIT_UI_PORT}
  Mailpit SMTP:                       127.0.0.1:${MAILPIT_SMTP_PORT}

Next steps if not done yet:
  - In Cloudflare Tunnel, route ${DOMAIN} to http://127.0.0.1:${WEB_PORT}.
  - To read confirmation emails over SSH:
      ssh -L ${MAILPIT_UI_PORT}:127.0.0.1:${MAILPIT_UI_PORT} <user>@<server>

Update later on the server:
  sudo ${REPO_DIR}/scripts/deploy-preprod.sh
EOF
