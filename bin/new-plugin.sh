#!/usr/bin/env bash
# bin/new-plugin.sh
#
# Start a plugin: its directory, Cargo.toml and build.sh. Then write
# plugin.js and src/lib.rs (docs/building-plugins.md).
#
#   bash bin/new-plugin.sh <name> "<one-line description>"
set -euo pipefail
name="$1"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/plugins/$name"
[ ! -e "$here" ] || { echo "$here exists" >&2; exit 1; }
mkdir -p "$here/src"
cat > "$here/Cargo.toml" <<TOML
[package]
name = "$name"
description = "$2"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
crate-type = ["cdylib"]

[dependencies]
jig-dsp.workspace = true
libm.workspace = true

[dev-dependencies]
jig-dsp = { workspace = true, features = ["testing"] }
TOML
cat > "$here/build.sh" <<SH
#!/usr/bin/env bash
# plugins/$name/build.sh
set -euo pipefail
exec bash "\$(dirname "\${BASH_SOURCE[0]}")/../../bin/build-plugin.sh" $name
SH
chmod +x "$here/build.sh"
