#!/usr/bin/env bash
# Installs/updates the Agents Manager GNOME Shell tray extension.
# Usage: install.sh [--sync]
#   --sync  quiet, idempotent mode for `bun run dev`: skips outside GNOME,
#           only copies when files changed, never fails the dev command.
set -euo pipefail

EXT_UUID="agents-manager-tray@agents-manager"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SRC_DIR="${SCRIPT_DIR}/${EXT_UUID}"
DEST_BASE="${XDG_DATA_HOME:-${HOME}/.local/share}/gnome-shell/extensions"
DEST_DIR="${DEST_BASE}/${EXT_UUID}"
SYNC=0
[[ "${1:-}" == "--sync" ]] && SYNC=1

if [[ "${SYNC}" == 1 && "${XDG_CURRENT_DESKTOP:-}" != *GNOME* ]]; then
  exit 0
fi

if [[ ! -d "${SRC_DIR}" ]]; then
  echo "Extension directory not found: ${SRC_DIR}" >&2
  exit $((1 - SYNC))
fi

if [[ -d "${DEST_DIR}" ]] && diff -rq "${SRC_DIR}" "${DEST_DIR}" > /dev/null 2>&1; then
  [[ "${SYNC}" == 1 ]] || echo "${EXT_UUID} is already up to date at ${DEST_DIR}"
  CHANGED=0
else
  mkdir -p "${DEST_BASE}"
  rm -rf "${DEST_DIR}"
  cp -R "${SRC_DIR}" "${DEST_DIR}"
  echo "[gnome-extension] Installed/updated ${EXT_UUID} at ${DEST_DIR}"
  CHANGED=1
fi

if command -v gnome-extensions > /dev/null 2>&1; then
  gnome-extensions enable "${EXT_UUID}" > /dev/null 2>&1 || true
  if gnome-extensions info "${EXT_UUID}" 2> /dev/null | grep -qiE 'state: *(ACTIVE|ENABLED)'; then
    ACTIVE=1
  else
    ACTIVE=0
  fi
else
  ACTIVE=0
fi

if [[ "${CHANGED}" == 1 || "${ACTIVE}" == 0 ]]; then
  if [[ "${XDG_SESSION_TYPE:-}" == "wayland" ]]; then
    echo "[gnome-extension] Wayland: GNOME Shell only loads new/changed extension code after logout/login."
  else
    echo "[gnome-extension] X11: press Alt+F2, type 'r' and Enter to reload GNOME Shell."
  fi
  echo "[gnome-extension] Then: gnome-extensions enable ${EXT_UUID}"
fi
exit 0
