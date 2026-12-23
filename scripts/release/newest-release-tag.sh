#!/usr/bin/env bash
# Prints the highest release tag (vX.Y.Z) among the tag names read from stdin,
# one per line. Prints nothing when there is none.
set -euo pipefail

grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | sort -V | tail -n 1 || true
