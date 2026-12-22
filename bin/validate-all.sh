#!/usr/bin/env bash
# bin/validate-all.sh
#
# Validate every plugin's profile against the JigDAW shapes, scan its
# processor for allocation on the audio thread, then render it headless to
# confirm it makes sound. A plugin is not done until all three pass.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
jigdaw="${JIGDAW:-$HOME/github/jiggy}"
spec="$root/../jig-spec"
status=0
for profile in "$root"/plugins/*/profile.ttl; do
  dir="$(dirname "$profile")"
  iri="$(node -e 'console.log(JSON.parse(require("fs").readFileSync(process.argv[1])).iri)' "$dir/profile.json")"
  echo "== $(basename "$dir")"
  # An instrument makes sound only when played: give it a chord to render.
  notes=()
  if node -e 'process.exit(JSON.parse(require("fs").readFileSync(process.argv[1])).roles.includes("trn:Instrument") ? 0 : 1)' "$dir/profile.json"; then
    notes=(--note 60@0:1 --note 64@0.1:1 --note 67@0.2:1)
  fi
  # A MIDI generator makes no audio for the headless render to hear: tests/generators.test.js plays it instead.
  if node -e 'process.exit(JSON.parse(require("fs").readFileSync(process.argv[1])).roles.includes("trn:MidiGenerator") ? 0 : 1)' "$dir/profile.json"; then
    (cd "$jigdaw" && node "$spec/bin/validate.js" "$profile" && node bin/check-realtime.js "$dir") || status=1
    echo "  (a MIDI generator: it is played by tests/generators.test.js, not rendered)"
    continue
  fi
  (cd "$jigdaw" && node "$spec/bin/validate.js" "$profile" && node bin/check-realtime.js "$dir" && node bin/check-plugin.js --root "$iri=$dir" "${notes[@]}" "$iri") || status=1
done
exit $status
