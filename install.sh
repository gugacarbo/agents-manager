#!/usr/bin/env bash
# cspell:ignore minisig
# Installs or updates Agents Manager from GitHub Releases (Linux & macOS).
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/gugacarbo/agents-manager/main/install.sh | bash
#   ./install.sh [--version vX.Y.Z] [--dir PATH] [--format appimage|deb] [--uninstall]
set -euo pipefail

REPO="gugacarbo/agents-manager"
APP_NAME="agents-manager"
# Matches the Tauri identifier so the desktop shell ties the running window to this launcher.
DESKTOP_ID="dev.agentsmanager.app"
VERSION="${AGENTS_MANAGER_VERSION:-latest}"
# Installs this local package (AppImage, .deb or .app.tar.gz) instead of a GitHub release; used by CI.
LOCAL_ASSET="${AGENTS_MANAGER_LOCAL_ASSET:-}"
INSTALL_DIR=""
LINUX_FORMAT="appimage"
# Updater public key; must match plugins.updater.pubkey in src-tauri/tauri.conf.json.
# cspell:disable-next-line
UPDATER_PUBKEY="dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDE4Rjc2QjY4QzBFQTg3MjkKUldRcGgrckFhR3YzR092V216YzdFdUJwVG1rVzdsdWgxQjRQZzNHTmlzVUYyRi9pWDZCR2JLQngK"
REQUIRE_SIGNATURE="${AGENTS_MANAGER_REQUIRE_SIGNATURE:-0}"
UNINSTALL=0

usage() {
  cat << 'EOF'
Agents Manager CLI installer (Linux & macOS)

Usage:
  install.sh [options]

Options:
  --version <tag>        Install a specific release tag (e.g. v0.2.0). Default: latest
  --dir <path>           Custom install directory
                         (default: ~/.local/bin on Linux, /Applications on macOS)
  --format <appimage|deb>
                         Linux package format (default: appimage, supports auto-update)
  --uninstall            Remove Agents Manager installed by this script
  -h, --help             Show this help message

Environment:
  AGENTS_MANAGER_LOCAL_ASSET
                         Install this local package instead of downloading a release
  AGENTS_MANAGER_REQUIRE_SIGNATURE=1
                         Abort when the release signature cannot be verified.
                         With a local package, checks the .sig next to it

Downloads are checked against the release signature when minisign is installed,
including the file name and version it was signed for; without it the script
warns that the package is unverified.
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --version)
      VERSION="${2:?Missing value for --version}"
      shift 2
      ;;
    --dir)
      INSTALL_DIR="${2:?Missing value for --dir}"
      shift 2
      ;;
    --format)
      LINUX_FORMAT="${2:?Missing value for --format}"
      shift 2
      ;;
    --uninstall)
      UNINSTALL=1
      shift
      ;;
    -h | --help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

log() {
  printf '[%s] %s\n' "${APP_NAME}" "$*"
}

fail() {
  printf '[%s] Error: %s\n' "${APP_NAME}" "$*" >&2
  exit 1
}

require_cmd() {
  command -v "$1" > /dev/null 2>&1 || fail "Required command not found: $1"
}

OS="$(uname -s)"
ARCH="$(uname -m)"

if [[ "${UNINSTALL}" == 1 ]]; then
  case "${OS}" in
    Linux)
      BIN_PATH="${INSTALL_DIR:-${HOME}/.local/bin}/${APP_NAME}"
      APPS_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}/applications"
      ICON_FILE="${XDG_DATA_HOME:-${HOME}/.local/share}/icons/hicolor/128x128/apps/${APP_NAME}.png"
      # Also drops the legacy ${APP_NAME}.desktop written by earlier versions of this script.
      rm -f "${BIN_PATH}" "${APPS_DIR:?}/${DESKTOP_ID:?}.desktop" "${APPS_DIR:?}/${APP_NAME:?}.desktop" "${ICON_FILE}"
      if command -v update-desktop-database > /dev/null 2>&1; then
        update-desktop-database "${XDG_DATA_HOME:-${HOME}/.local/share}/applications" 2> /dev/null || true
      fi
      log "Removed ${BIN_PATH} and desktop entry."
      # The .deb belongs to the package manager: never claim it is gone.
      if dpkg-query -W -f='${Status}' "${APP_NAME}" 2> /dev/null | grep -q "install ok installed"; then
        log "The .deb package is still installed. Remove it with: sudo apt-get remove ${APP_NAME}"
      fi
      ;;
    Darwin)
      DEST_DIR="${INSTALL_DIR:-/Applications}"
      rm -rf "${DEST_DIR}/${APP_NAME}.app" "${DEST_DIR}/Agents Manager.app"
      log "Removed app bundle from ${DEST_DIR}."
      ;;
    *)
      fail "Unsupported operating system: ${OS}"
      ;;
  esac
  exit 0
fi

require_cmd curl

TMP_DIR="$(mktemp -d)"
cleanup() {
  rm -rf "${TMP_DIR}"
}
trap cleanup EXIT

RELEASE_TAG=""
ASSET_URLS=""
if [[ -n "${LOCAL_ASSET}" ]]; then
  [[ -f "${LOCAL_ASSET}" ]] || fail "Local asset not found: ${LOCAL_ASSET}"
  log "Using local package ${LOCAL_ASSET}."
elif [[ "${VERSION}" == "latest" ]]; then
  API_URL="https://api.github.com/repos/${REPO}/releases/latest"
else
  TAG="${VERSION#v}"
  API_URL="https://api.github.com/repos/${REPO}/releases/tags/v${TAG}"
fi

if [[ -z "${LOCAL_ASSET}" ]]; then
  log "Fetching release metadata from ${API_URL}..."
  RELEASE_JSON="$(curl -fsSL -H 'Accept: application/vnd.github+json' "${API_URL}")" || fail "Could not fetch release metadata. Verify that a release exists on GitHub."

  RELEASE_TAG="$(printf '%s' "${RELEASE_JSON}" | grep -Eo '"tag_name":[[:space:]]*"[^"]+"' | head -n 1 | sed -E 's/^"tag_name":[[:space:]]*"([^"]+)"$/\1/')"
  ASSET_URLS="$(printf '%s' "${RELEASE_JSON}" | grep -Eo '"browser_download_url":[[:space:]]*"[^"]+"' | sed -E 's/^"browser_download_url":[[:space:]]*"([^"]+)"$/\1/')"

  [[ -n "${ASSET_URLS}" ]] || fail "No downloadable assets found in release ${RELEASE_TAG:-${VERSION}}."
  log "Found release ${RELEASE_TAG:-${VERSION}}."
fi

pick_asset() {
  local pattern="$1"
  if [[ -n "${LOCAL_ASSET}" ]]; then
    printf '%s\n' "${LOCAL_ASSET}" | grep -E "${pattern}" | head -n 1 || true
    return
  fi
  printf '%s\n' "${ASSET_URLS}" | grep -E "${pattern}" | head -n 1 || true
}

# Downloads a release asset, or copies the local package, to the given path.
fetch_asset() {
  local source="$1" dest="$2"
  if [[ -n "${LOCAL_ASSET}" ]]; then
    cp "${source}" "${dest}"
    return
  fi
  log "Downloading ${source}..."
  curl -fL --progress-bar "${source}" -o "${dest}"
}

# Fails unless the (already verified) trusted comment names this file and, when
# one is expected, this version: a valid signature of another release or package
# must not pass. Tauri writes "timestamp:N<TAB>file:NAME<TAB>version:X.Y.Z".
check_signed_metadata() {
  local comment="$1" name="$2" version="$3"
  local field signed_file="" signed_version="" fields
  IFS=$'\t' read -r -a fields <<< "${comment}"
  for field in ${fields[@]+"${fields[@]}"}; do
    case "${field}" in
      file:*) signed_file="${field#file:}" ;;
      version:*) signed_version="${field#version:}" ;;
    esac
  done
  # macOS archives are signed before the release upload adds the arch to the name.
  local bare_name="${name}"
  case "${name}" in
    *_aarch64.app.tar.gz) bare_name="${name%_aarch64.app.tar.gz}.app.tar.gz" ;;
    *_x64.app.tar.gz) bare_name="${name%_x64.app.tar.gz}.app.tar.gz" ;;
  esac
  [[ -n "${signed_file}" && ("${signed_file}" == "${name}" || "${signed_file}" == "${bare_name}") ]] \
    || fail "Signature was made for '${signed_file:-unknown file}', not ${name}; not installing."
  [[ -z "${version}" || "${signed_version}" == "${version}" ]] \
    || fail "Signature was made for version '${signed_version:-unknown}', not ${version}; not installing."
}

# Checks the asset against the .sig published (or, for a local package, stored)
# next to it.
verify_asset() {
  local source="$1" path="$2"
  if [[ -n "${LOCAL_ASSET}" && "${REQUIRE_SIGNATURE}" != 1 ]]; then
    log "Local package: signature not checked."
    return
  fi
  if ! command -v minisign > /dev/null 2>&1; then
    [[ "${REQUIRE_SIGNATURE}" != 1 ]] || fail "minisign is required to verify the download. Install minisign and run again."
    log "WARNING: signature NOT verified, minisign is not installed." >&2
    log "WARNING: install minisign and re-run to verify the download." >&2
    return
  fi
  require_cmd base64
  if [[ -n "${LOCAL_ASSET}" ]]; then
    cp "${source}.sig" "${TMP_DIR}/asset.sig" || fail "A signature is required but ${source}.sig is missing; not installing."
  else
    curl -fsSL "${source}.sig" -o "${TMP_DIR}/asset.sig" || fail "Could not download the signature ${source}.sig; not installing."
  fi
  base64 --decode < "${TMP_DIR}/asset.sig" > "${TMP_DIR}/asset.minisig" || fail "Malformed signature file; not installing."
  printf '%s' "${UPDATER_PUBKEY}" | base64 --decode > "${TMP_DIR}/updater.pub"
  local comment
  comment="$(minisign -V -Q -p "${TMP_DIR}/updater.pub" -x "${TMP_DIR}/asset.minisig" -m "${path}")" \
    || fail "Signature verification FAILED for ${source}; not installing."
  # The requested --version wins over what the release metadata claims.
  local version="${VERSION}"
  [[ "${version}" != latest ]] || version="${RELEASE_TAG}"
  check_signed_metadata "${comment}" "${source##*/}" "${version#v}"
  log "Signature verified."
}

install_linux() {
  case "${ARCH}" in
    x86_64 | amd64) ;;
    *)
      fail "Unsupported Linux architecture: ${ARCH} (only x86_64 is published)."
      ;;
  esac

  case "${LINUX_FORMAT}" in
    appimage)
      ASSET_URL="$(pick_asset '\.AppImage$')"
      [[ -n "${ASSET_URL}" ]] || fail "No .AppImage asset found in release ${RELEASE_TAG:-${VERSION}}."

      DEST_DIR="${INSTALL_DIR:-${HOME}/.local/bin}"
      DEST_BIN="${DEST_DIR}/${APP_NAME}"
      mkdir -p "${DEST_DIR}"

      fetch_asset "${ASSET_URL}" "${TMP_DIR}/${APP_NAME}.AppImage"
      verify_asset "${ASSET_URL}" "${TMP_DIR}/${APP_NAME}.AppImage"
      chmod +x "${TMP_DIR}/${APP_NAME}.AppImage"
      mv -f "${TMP_DIR}/${APP_NAME}.AppImage" "${DEST_BIN}"

      DATA_HOME="${XDG_DATA_HOME:-${HOME}/.local/share}"
      ICON_DIR="${DATA_HOME}/icons/hicolor/128x128/apps"
      DESKTOP_DIR="${DATA_HOME}/applications"
      mkdir -p "${ICON_DIR}" "${DESKTOP_DIR}"

      ICON_URL="https://raw.githubusercontent.com/${REPO}/${RELEASE_TAG:-main}/src-tauri/icons/128x128.png"
      curl -fsSL "${ICON_URL}" -o "${ICON_DIR}/${APP_NAME}.png" 2> /dev/null || true

      # Replace the legacy ${APP_NAME}.desktop so upgrades never leave two launchers.
      rm -f "${DESKTOP_DIR:?}/${APP_NAME:?}.desktop"
      cat > "${DESKTOP_DIR}/${DESKTOP_ID}.desktop" << EOF
[Desktop Entry]
Type=Application
Name=Agents Manager
Comment=Manage AI coding agent configurations
Exec=${DEST_BIN} %U
Icon=${APP_NAME}
Terminal=false
Categories=Development;Utility;
StartupWMClass=${APP_NAME}
EOF
      if command -v update-desktop-database > /dev/null 2>&1; then
        update-desktop-database "${DESKTOP_DIR}" 2> /dev/null || true
      fi
      if command -v gtk-update-icon-cache > /dev/null 2>&1; then
        gtk-update-icon-cache -f -t "${DATA_HOME}/icons/hicolor" 2> /dev/null || true
      fi

      log "Installed ${APP_NAME} ${RELEASE_TAG:-} to ${DEST_BIN} (with auto-update support)."
      case ":${PATH}:" in
        *":${DEST_DIR}:"*) ;;
        *)
          log "Note: add ${DEST_DIR} to your PATH to launch '${APP_NAME}' directly from the terminal."
          ;;
      esac
      ;;
    deb)
      ASSET_URL="$(pick_asset '\.deb$')"
      [[ -n "${ASSET_URL}" ]] || fail "No .deb asset found in release ${RELEASE_TAG:-${VERSION}}."

      DEB_PATH="${TMP_DIR}/${APP_NAME}.deb"
      fetch_asset "${ASSET_URL}" "${DEB_PATH}"
      verify_asset "${ASSET_URL}" "${DEB_PATH}"

      if command -v apt-get > /dev/null 2>&1; then
        sudo apt-get install -y "${DEB_PATH}"
      else
        require_cmd dpkg
        sudo dpkg -i "${DEB_PATH}"
      fi
      log "Installed ${APP_NAME} ${RELEASE_TAG:-} via .deb package."
      log "Note: in-app updates of the .deb package may ask for administrator privileges."
      ;;
    *)
      fail "Unsupported Linux format: ${LINUX_FORMAT} (use 'appimage' or 'deb')."
      ;;
  esac
}

install_macos() {
  require_cmd tar

  case "${ARCH}" in
    arm64 | aarch64)
      ASSET_URL="$(pick_asset 'aarch64.*\.app\.tar\.gz$')"
      ;;
    x86_64)
      ASSET_URL="$(pick_asset '(x64|x86_64).*\.app\.tar\.gz$')"
      ;;
    *)
      fail "Unsupported macOS architecture: ${ARCH}."
      ;;
  esac

  if [[ -z "${ASSET_URL}" ]]; then
    ASSET_URL="$(pick_asset '\.app\.tar\.gz$')"
  fi
  [[ -n "${ASSET_URL}" ]] || fail "No macOS .app.tar.gz asset found for ${ARCH} in release ${RELEASE_TAG:-${VERSION}}."

  ARCHIVE_PATH="${TMP_DIR}/${APP_NAME}.app.tar.gz"
  fetch_asset "${ASSET_URL}" "${ARCHIVE_PATH}"
  verify_asset "${ASSET_URL}" "${ARCHIVE_PATH}"

  EXTRACT_DIR="${TMP_DIR}/extract"
  mkdir -p "${EXTRACT_DIR}"
  tar -xzf "${ARCHIVE_PATH}" -C "${EXTRACT_DIR}"

  APP_BUNDLE="$(find "${EXTRACT_DIR}" -maxdepth 2 -name '*.app' -type d | head -n 1)"
  [[ -n "${APP_BUNDLE}" ]] || fail "Could not find .app bundle inside archive."

  BUNDLE_NAME="$(basename "${APP_BUNDLE}")"
  DEST_DIR="${INSTALL_DIR:-/Applications}"
  DEST_APP="${DEST_DIR}/${BUNDLE_NAME}"
  mkdir -p "${DEST_DIR}"
  rm -rf "${DEST_APP}"
  mv "${APP_BUNDLE}" "${DEST_APP}"

  if command -v xattr > /dev/null 2>&1; then
    xattr -cr "${DEST_APP}" 2> /dev/null || true
  fi

  log "Installed ${BUNDLE_NAME} ${RELEASE_TAG:-} to ${DEST_APP} (with auto-update support)."
  log "Launch with: open \"${DEST_APP}\""
}

case "${OS}" in
  Linux)
    install_linux
    ;;
  Darwin)
    install_macos
    ;;
  *)
    fail "Unsupported operating system: ${OS} (only Linux and macOS are supported)."
    ;;
esac
