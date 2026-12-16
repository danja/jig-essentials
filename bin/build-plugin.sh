#!/usr/bin/env bash
# bin/build-plugin.sh
#
# Build one plugin that has a plugin.js: its generated files, its module, and
# profile.ttl with the digests of the files actually produced.
#
#   bash bin/build-plugin.sh <name>
set -euo pipefail

name="$1"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
jigdaw="${JIGDAW:-$HOME/github/jigdaw}"
here="$root/plugins/$name"

cd "$root"
node bin/generate.js "plugins/$name"
cargo build --release --target wasm32-unknown-unknown -p "$name"
cp "target/wasm32-unknown-unknown/release/$name.wasm" "$here/$name.wasm"
node "$jigdaw/bin/write-profile.js" "$here"

# A build that exits 0 having produced nothing is a failure.
for file in "$name.wasm" profile.ttl; do
  [ -s "$here/$file" ] || { echo "build produced no $file" >&2; exit 1; }
done
echo "built $(wc -c < "$here/$name.wasm") bytes of wasm, profile.ttl regenerated"
