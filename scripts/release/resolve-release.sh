#!/usr/bin/env bash
# Decides what the release workflow has to do for RELEASE_SHA, so that running
# it again is harmless.
#
# Usage: resolve-release.sh <notes-file>
# Env: RELEASE_SHA, SHOULD_RELEASE, TAG (from compute-release.ts), GH_TOKEN.
# Writes to GITHUB_OUTPUT:
#   mode=new     bump, tag and publish
#   mode=resume  the tag for this SHA exists but the release is not published
#   mode=none    nothing to do (no releasable commits, published, or superseded)
#
# A release is only resumed while its tag is the newest one: publishing an old
# draft would make it "latest" again for the installer and the updater.
set -euo pipefail

NOTES_FILE="${1:?Usage: resolve-release.sh <notes-file>}"
: "${RELEASE_SHA:?}" "${SHOULD_RELEASE:?}" "${GITHUB_OUTPUT:?}"

emit() {
  local mode="$1" should=true
  [[ "${mode}" != none ]] || should=false
  printf 'mode=%s\nshould_release=%s\n' "${mode}" "${should}" >> "${GITHUB_OUTPUT}"
  if [[ "${should}" == true ]]; then
    local delimiter="NOTES_${RANDOM}${RANDOM}${RANDOM}"
    {
      printf 'notes<<%s\n' "${delimiter}"
      cat "${NOTES_FILE}"
      printf '\n%s\n' "${delimiter}"
    } >> "${GITHUB_OUTPUT}"
  fi
  echo "Release mode: ${mode}${2:+ ($2)}"
}

fail() {
  printf '::error::%s\n' "$*" >&2
  exit 1
}

if [[ "${SHOULD_RELEASE}" != true ]]; then
  emit none "no releasable commits"
  exit 0
fi
: "${TAG:?}"

# Release tags on this commit or on any of its descendants.
covering="$(git tag --contains "${RELEASE_SHA}" --list 'v*' | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' || true)"

if [[ -z "${covering}" ]]; then
  if git rev-parse -q --verify "refs/tags/${TAG}" > /dev/null; then
    fail "Tag ${TAG} already exists on a commit unrelated to ${RELEASE_SHA}."
  fi
  emit new
  exit 0
fi

if ! grep -qxF "${TAG}" <<< "${covering}" \
  || [[ "$(git rev-parse "refs/tags/${TAG}^")" != "$(git rev-parse "${RELEASE_SHA}")" ]] \
  || [[ "$(git log -1 --format=%s "refs/tags/${TAG}")" != "chore(release): ${TAG} [skip ci]" ]]; then
  emit none "${RELEASE_SHA} is already covered by ${covering//$'\n'/, }"
  exit 0
fi

newest="$(git tag --list 'v*' | bash "$(dirname "${BASH_SOURCE[0]}")/newest-release-tag.sh")"
if [[ "${newest}" != "${TAG}" ]]; then
  emit none "${TAG} is superseded by ${newest}"
  exit 0
fi

if draft="$(gh release view "${TAG}" --json isDraft --jq .isDraft 2>&1)"; then
  if [[ "${draft}" == false ]]; then
    emit none "${TAG} is already published"
    exit 0
  fi
elif [[ "${draft}" != *"release not found"* ]]; then
  fail "Could not read release ${TAG}: ${draft}"
fi
emit resume "${TAG}"
