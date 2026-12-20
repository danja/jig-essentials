#!/usr/bin/env bash
# bin/new-plugin.sh
#
# Start a plugin's code: Cargo.toml, build.sh, a plugin.js and a src/lib.rs
# that build and pass their tests as they stand (stereo in, Output stage,
# stereo out), and a line in the workspace's members. The folder may already
# hold the plugin's design.md; anything else already there stops the script.
# Then follow docs/building-plugins.md.
#
#   bash bin/new-plugin.sh <name> <Label> "<one-line description>"
#   bash bin/new-plugin.sh jigtilt JigTilt "Tilt and tone for the master bus"
set -euo pipefail

[ $# -eq 3 ] || { echo 'usage: bash bin/new-plugin.sh <name> <Label> "<description>"' >&2; exit 2; }
name="$1"
label="$2"
description="$3"
[[ "$name" =~ ^jig[a-z0-9]+$ ]] || { echo "name must be lower case and start with jig: $name" >&2; exit 2; }
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
here="$root/plugins/$name"

for file in Cargo.toml build.sh plugin.js src; do
  [ ! -e "$here/$file" ] || { echo "$here/$file exists: this plugin's code has already started" >&2; exit 1; }
done
mkdir -p "$here/src"

cat > "$here/Cargo.toml" <<TOML
[package]
name = "$name"
description = "$label: $description"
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

cat > "$here/plugin.js" <<JS
// plugins/$name/plugin.js
//
// What $label is; bin/generate.js makes the profile, src/params.rs, the
// processor and any editor from it. design.md says what each port is for.
import { output } from '../../bin/stages.js'

export default {
  name: '$name',
  label: '$label',
  comment: '$description',
  ports: [
    output()
  ]
}
JS

cat > "$here/src/lib.rs" <<RS
// plugins/$name/src/lib.rs
//
// $label: $description
//
// Ports come from plugin.js through src/params.rs; export_plugin! makes the
// jig:Abi1 exports. design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
use jig_dsp::{Io, Output, Plugin};
use params::{param, PORTS};

struct $label {
    output: Output,
}

// Safety: Output is valid as zeros once init has run.
unsafe impl Plugin for $label {
    fn init(&mut self, rate: f32) {
        self.output.init(rate, PORTS[param::OUTPUT as usize][0]);
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(PORTS[i][1], PORTS[i][2]);
        if index == param::OUTPUT {
            self.output.set(value);
        }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        for n in 0..frames {
            let gain = self.output.next();
            for c in 0..2 {
                io.output[c][n] = io.input[c][n] * gain;
            }
        }
    }
}

jig_dsp::export_plugin!($label);

#[cfg(test)]
mod tests {
    use super::*;
    use jig_dsp::plugin::testing::*;

    #[test]
    fn default_is_bit_transparent() {
        let mut i = instance::<$label>();
        let (x, z) = (noise(1), noise(2));
        let y = i.run(4096, |n| [x(n), z(n), 0.0, 0.0]);
        assert!((0..4096).all(|n| y[0][n] == x(n) && y[1][n] == z(n)));
    }
}
RS

# Join the workspace: add the member after the last plugin line.
node - "$root/Cargo.toml" "$name" <<'JS'
const fs = require('node:fs')
const [path, name] = process.argv.slice(2)
const text = fs.readFileSync(path, 'utf8')
const line = `  "plugins/${name}",`
if (!text.includes(line)) {
  const lines = text.split('\n')
  const last = lines.findLastIndex(l => /^\s*"plugins\//.test(l))
  if (last < 0) throw new Error('Cargo.toml: no plugin members to add after')
  lines.splice(last + 1, 0, line)
  fs.writeFileSync(path, lines.join('\n'))
}
JS

echo "started plugins/$name: run bash plugins/$name/build.sh, then cargo test -p $name"
