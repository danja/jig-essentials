#!/usr/bin/env bash
# bin/build-all.sh
#
# Build every plugin that has a build.sh.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
for script in "$root"/plugins/*/build.sh; do
  echo "== $(basename "$(dirname "$script")")"
  bash "$script"
done
