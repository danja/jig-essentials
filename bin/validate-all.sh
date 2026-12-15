#!/usr/bin/env bash
# bin/validate-all.sh
#
# Validate every plugin's profile against the JigDAW shapes, scan its
# processor for allocation on the audio thread, then render it headless to
# confirm it makes sound. A plugin is not done until all three pass.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
jigdaw="${JIGDAW:-$HOME/github/jigdaw}"
status=0
for profile in "$root"/plugins/*/profile.ttl; do
  dir="$(dirname "$profile")"
  iri="$(node -e 'console.log(JSON.parse(require("fs").readFileSync(process.argv[1])).iri)' "$dir/profile.json")"
  echo "== $(basename "$dir")"
  (cd "$jigdaw" && node bin/validate.js "$profile" && node bin/check-realtime.js "$dir" && node bin/check-plugin.js --root "$iri=$dir" "$iri") || status=1
done
exit $status
