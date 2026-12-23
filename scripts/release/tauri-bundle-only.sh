#!/usr/bin/env bash
# Used as `tauriScript` of tauri-action in release.yml. The action always calls
# `<script> build <args>`; the binary is already compiled by an earlier step that
# has no signing key, so only bundle (and sign) it here.
set -euo pipefail

[[ "${1:-}" == build ]] || {
  echo "tauri-bundle-only.sh: expected the 'build' command, got '${1:-}'" >&2
  exit 1
}
shift

args=()
for arg in "$@"; do
  # Everything after `--` is for cargo, which `bundle` does not run.
  [[ "${arg}" != -- ]] || break
  args+=("${arg}")
done

exec bunx tauri bundle --ci ${args[@]+"${args[@]}"}
