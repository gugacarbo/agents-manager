#!/usr/bin/env bash
# Installs a locally built package with install.sh into a throwaway HOME, launches it, checks that it
# stays up without loader errors, then uninstalls it. Used by the install-smoke job in .github/workflows/ci.yml.
#
# Usage: scripts/install-smoke.sh <AppImage | .app.tar.gz>
# Linux needs a display: run it under `xvfb-run -a` on a headless machine.
set -euo pipefail

PACKAGE="$(cd "$(dirname "${1:?Usage: install-smoke.sh <package>}")" && pwd)/$(basename "$1")"
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
STARTUP_SECONDS="${SMOKE_STARTUP_SECONDS:-15}"
READY_TIMEOUT_SECONDS="${SMOKE_READY_TIMEOUT_SECONDS:-60}"
DESKTOP_ID="dev.agentsmanager.app"

SMOKE_HOME="$(mktemp -d)"
APP_PID=""
cleanup() {
  if [[ -n "${APP_PID}" ]] && kill -0 "${APP_PID}" 2> /dev/null; then
    kill "${APP_PID}" 2> /dev/null || true
  fi
  rm -rf "${SMOKE_HOME:?}"
}
trap cleanup EXIT

log() {
  printf '[install-smoke] %s\n' "$*"
}

fail() {
  printf '[install-smoke] FAIL: %s\n' "$*" >&2
  exit 1
}

run_installer() {
  env HOME="${SMOKE_HOME}" XDG_DATA_HOME="${SMOKE_HOME}/.local/share" \
    AGENTS_MANAGER_LOCAL_ASSET="${PACKAGE}" bash "${REPO_ROOT}/install.sh" "$@"
}

# Launches the installed binary, waits for the UI to report ready, and fails if it exited, never
# became ready, or logged a loader error.
expect_stays_up() {
  local binary="$1" log_file="${SMOKE_HOME}/app.log"
  local ready_file="${SMOKE_HOME}/ui-ready"
  log "Launching ${binary} for ${STARTUP_SECONDS}s..."
  env HOME="${SMOKE_HOME}" XDG_DATA_HOME="${SMOKE_HOME}/.local/share" \
    XDG_CONFIG_HOME="${SMOKE_HOME}/.config" AGENTS_MANAGER_SMOKE_FILE="${ready_file}" \
    "${binary}" > "${log_file}" 2>&1 &
  APP_PID=$!
  sleep "${STARTUP_SECONDS}"
  if ! kill -0 "${APP_PID}" 2> /dev/null; then
    cat "${log_file}" >&2
    fail "app exited during startup"
  fi
  local waited=0
  while [[ ! -f "${ready_file}" ]] && ((waited < READY_TIMEOUT_SECONDS)); do
    kill -0 "${APP_PID}" 2> /dev/null || break
    sleep 1
    waited=$((waited + 1))
  done
  if [[ ! -f "${ready_file}" ]]; then
    cat "${log_file}" >&2
    fail "UI did not mount and receive list_agents within ${READY_TIMEOUT_SECONDS}s"
  fi
  kill "${APP_PID}" 2> /dev/null || true
  wait "${APP_PID}" 2> /dev/null || true
  APP_PID=""
  cat "${log_file}"
  if grep -E "error while loading shared libraries|version \`[^']+' not found|panicked at" "${log_file}"; then
    fail "app logged a loader error or panic"
  fi
}

smoke_linux() {
  local bin="${SMOKE_HOME}/.local/bin/agents-manager"
  local apps="${SMOKE_HOME}/.local/share/applications"

  run_installer
  [[ -x "${bin}" ]] || fail "binary not installed at ${bin}"
  [[ -f "${apps}/${DESKTOP_ID}.desktop" ]] || fail "desktop entry ${DESKTOP_ID}.desktop missing"
  [[ ! -e "${apps}/agents-manager.desktop" ]] || fail "legacy agents-manager.desktop was written"
  grep -qx "Exec=${bin} %U" "${apps}/${DESKTOP_ID}.desktop" || fail "desktop entry Exec does not point at ${bin}"
  local entries
  entries="$(find "${apps}" -name '*.desktop' | wc -l | tr -d ' ')"
  [[ "${entries}" == 1 ]] || fail "expected one desktop entry, found ${entries}"

  expect_stays_up "${bin}"

  run_installer --uninstall
  [[ ! -e "${bin}" ]] || fail "uninstall left ${bin}"
  [[ ! -e "${apps}/${DESKTOP_ID}.desktop" ]] || fail "uninstall left the desktop entry"
}

smoke_macos() {
  local dest="${SMOKE_HOME}/Applications"

  run_installer --dir "${dest}"
  local app
  app="$(find "${dest}" -maxdepth 1 -name '*.app' -type d | head -n 1)"
  [[ -n "${app}" ]] || fail "no .app bundle installed in ${dest}"
  local binary
  binary="$(find "${app}/Contents/MacOS" -maxdepth 1 -type f -perm -u+x | head -n 1)"
  [[ -n "${binary}" ]] || fail "no executable inside ${app}/Contents/MacOS"

  expect_stays_up "${binary}"

  run_installer --uninstall --dir "${dest}"
  [[ ! -e "${app}" ]] || fail "uninstall left ${app}"
}

case "$(uname -s)" in
  Linux) smoke_linux ;;
  Darwin) smoke_macos ;;
  *) fail "unsupported OS $(uname -s)" ;;
esac
log "PASS"
