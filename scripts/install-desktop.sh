#!/usr/bin/env bash
# Install (or uninstall) the Kernote desktop app for the current user.
#
# GNOME Shell resolves the app name and icon for a Wayland/GTK application from
# the installed desktop entry and icon theme, not from the raw binary. Running
# `target/debug/kernote-desktop` directly therefore shows the app id and a
# generic icon until these resources are installed.
#
# Default: user install into ~/.local (no sudo needed):
#   ./scripts/install-desktop.sh
#
# Options:
#   --prefix DIR       Install under DIR/bin and DIR/share (default: ~/.local)
#   --binary PATH      Use an existing binary instead of target/release/kernote-desktop
#   --no-build         Do not run `cargo build --release -p kernote-desktop`
#   --uninstall        Remove the installed desktop entry, icon, metainfo, and binary
#   -h, --help         Show this help

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
APP_ID="org.kernote.Kernote"
PREFIX="${HOME}/.local"
BINARY=""
NO_BUILD=0
UNINSTALL=0

while [ "$#" -gt 0 ]; do
  case "$1" in
    --prefix)
      [ "$#" -ge 2 ] || { printf 'Missing value for --prefix\n' >&2; exit 2; }
      PREFIX="$2"
      shift 2
      ;;
    --prefix=*)
      PREFIX="${1#*=}"
      shift
      ;;
    --binary)
      [ "$#" -ge 2 ] || { printf 'Missing value for --binary\n' >&2; exit 2; }
      BINARY="$2"
      shift 2
      ;;
    --binary=*)
      BINARY="${1#*=}"
      shift
      ;;
    --no-build)
      NO_BUILD=1
      shift
      ;;
    --uninstall)
      UNINSTALL=1
      shift
      ;;
    -h|--help)
      sed -n '2,24p' "$0"
      exit 0
      ;;
    *)
      printf 'Unknown option: %s\n' "$1" >&2
      exit 2
      ;;
  esac
done

BIN_DIR="${PREFIX}/bin"
SHARE_DIR="${PREFIX}/share"
DESKTOP_DIR="${SHARE_DIR}/applications"
ICON_DIR="${SHARE_DIR}/icons/hicolor/scalable/apps"
METAINFO_DIR="${SHARE_DIR}/metainfo"
DESKTOP_FILE="${DESKTOP_DIR}/${APP_ID}.desktop"
ICON_FILE="${ICON_DIR}/${APP_ID}.svg"
METAINFO_FILE="${METAINFO_DIR}/${APP_ID}.metainfo.xml"
BIN_FILE="${BIN_DIR}/kernote-desktop"
RESOURCES_DIR="${ROOT_DIR}/crates/desktop/resources"

refresh_caches() {
  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$DESKTOP_DIR" >/dev/null 2>&1 || true
  fi
  if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t "${SHARE_DIR}/icons/hicolor" >/dev/null 2>&1 || true
  fi
}

if [ "$UNINSTALL" -eq 1 ]; then
  rm -f "$DESKTOP_FILE" "$ICON_FILE" "$METAINFO_FILE" "$BIN_FILE"
  refresh_caches
  printf 'Removed Kernote desktop integration from %s\n' "$PREFIX"
  exit 0
fi

if [ -z "$BINARY" ]; then
  BINARY="${ROOT_DIR}/target/release/kernote-desktop"
  if [ "$NO_BUILD" -eq 0 ]; then
    (cd "$ROOT_DIR" && cargo build --release -p kernote-desktop)
  fi
fi
[ -x "$BINARY" ] || {
  printf 'Error: desktop binary not found or not executable: %s\n' "$BINARY" >&2
  printf 'Build it with: cargo build --release -p kernote-desktop\n' >&2
  exit 1
}
[ -f "${RESOURCES_DIR}/${APP_ID}.desktop" ] || {
  printf 'Error: missing desktop resource in %s\n' "$RESOURCES_DIR" >&2
  exit 1
}

install -d "$BIN_DIR" "$DESKTOP_DIR" "$ICON_DIR" "$METAINFO_DIR"
install -m 0755 "$BINARY" "$BIN_FILE"
install -m 0644 "${RESOURCES_DIR}/${APP_ID}.svg" "$ICON_FILE"
install -m 0644 "${RESOURCES_DIR}/${APP_ID}.metainfo.xml" "$METAINFO_FILE"

# Use an absolute Exec path so the entry works even if ~/.local/bin is not in
# the desktop session's PATH.
ESCAPED_BIN="${BIN_FILE//\\/\\\\}"
ESCAPED_BIN="${ESCAPED_BIN//\"/\\\"}"
sed "s|^Exec=.*|Exec=\"${ESCAPED_BIN}\"|" \
  "${RESOURCES_DIR}/${APP_ID}.desktop" > "$DESKTOP_FILE"
chmod 0644 "$DESKTOP_FILE"

refresh_caches

printf 'Installed Kernote desktop integration:\n'
printf '  Binary:        %s\n' "$BIN_FILE"
printf '  Desktop entry: %s\n' "$DESKTOP_FILE"
printf '  Icon:          %s\n' "$ICON_FILE"
printf '\nLaunch from the application grid or with: gtk-launch %s\n' "$APP_ID"
case ":${PATH}:" in
  *":${BIN_DIR}:"*) ;;
  *)
    printf '\nNote: %s is not in your PATH; add it to run `kernote-desktop` from a terminal.\n' "$BIN_DIR"
    ;;
esac
