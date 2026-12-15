#!/usr/bin/env bash
# plugins/jigcomp/build.sh
#
# Write the ports from ports.js, build the module, then generate profile.ttl
# from profile.json with the digests of the files actually produced. Never
# edit profile.ttl by hand.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$here/../.." && pwd)"
jigdaw="${JIGDAW:-$HOME/github/jigdaw}"
name=jigcomp

# The ports are written once, in ports.js; copy them where they are named.
node "$here/ports.js"

cd "$root"
cargo build --release --target wasm32-unknown-unknown -p "$name"
cp "target/wasm32-unknown-unknown/release/$name.wasm" "$here/$name.wasm"

node "$jigdaw/bin/write-profile.js" "$here"

# A build that exits 0 having produced nothing is a failure.
for file in "$name.wasm" profile.ttl ui/index.html; do
  [ -s "$here/$file" ] || { echo "build produced no $file" >&2; exit 1; }
done
echo "built $(wc -c < "$here/$name.wasm") bytes of wasm, profile.ttl regenerated"
