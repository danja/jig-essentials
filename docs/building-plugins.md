# Building a plugin

A recipe, in order. Follow it step by step. Each step says what to do, what to run, and
what you should see. If what you see differs, stop and fix it before going on.

The examples use a plugin called `jigtilt`. Put your own plugin's name in its place.

Read these when a step points to them. You do not need them before you start.

- `docs/common-dsp.md`: the shared DSP crate, its blocks and stages, and the conventions.
- `docs/common-ui.md`: the editor runtime, components, colours and accessibility.
- `~/github/jig-spec/docs/host-plugin-contract.md`: the format. Where anything here disagrees
  with it, the contract wins.

## 0. Know what you are building

1. Open `plugins/<name>/design.md`. It is the plan, and it will become the plugin's manual.
   It lists the ports, the signal flow, the stages and blocks to use, and the tests to write.
2. Open the plugin's heading in `docs/plugins.md` and its row in the Status table.
3. Check `docs/common-dsp.md` section 4 for the blocks the design names. A block marked
   "to write" goes into `crates/jig-dsp/` first, with its own tests (step 4).
4. If anything in `design.md` is marked **Open**, decide it or ask, and write down the answer
   in `design.md` before writing code.

## 1. Start the code

List the folder first. It should hold only `design.md`:

```sh
ls -a plugins/jigtilt
```

Then run:

```sh
bash bin/new-plugin.sh jigtilt JigTilt "Tilt and tone for the master bus"
bash plugins/jigtilt/build.sh
cargo test -p jigtilt
```

You should see `built ... bytes of wasm, profile.ttl regenerated`, then `1 passed`.

The script writes these files, and adds the plugin to `members` in `Cargo.toml`:

- `Cargo.toml`
- `build.sh`
- `plugin.js`: one port, `output`
- `src/lib.rs`: a plugin that passes audio through its Output stage

The build generates `profile.json`, `profile.ttl`, `src/params.rs`, `jigtilt-processor.js`
and `jigtilt.wasm`.

**Never edit a generated file.** Change `plugin.js` or `src/lib.rs` and rebuild. The
generated files are:

- `profile.json`
- `profile.ttl`
- `src/params.rs`
- `<name>-processor.js`
- `ui/index.html`

## 2. Describe the plugin in `plugin.js`

`plugin.js` is the single place that says what the plugin is. `bin/generate.js` makes the
profile, the processor, `src/params.rs` and the editor page from it. Copy the ports from the
table in `design.md`, in the same order.

### Top-level fields

| Field | Required | Meaning |
|---|---|---|
| `name` | yes | The folder name, e.g. `'jigtilt'` |
| `label` | yes | The display name, e.g. `'JigTilt'` |
| `comment` | yes | One or two plain sentences: what it does for the person using it |
| `ports` | yes | The controls, in panel order (below) |
| `kind` | no | `'effect'` (the default), `'instrument'` (MIDI in, audio out) or `'generator'` (MIDI out, with transport) |
| `sidechain` | no | `true` gives a second stereo input, the key, on channels 2 and 3 |
| `midi` | no | `true` lets an effect receive MIDI |
| `transport` | no | `true` asks the host for tempo and position |
| `latencyFrames` | no | The latency at default settings, at 48 kHz |
| `tailFrames` | no | How long the output rings on after the input stops (reverbs, delays) |
| `readings` | no | Names of the values the editor shows, e.g. `['input_peak', 'gain']` |
| `meters` | no | A meters-only editor with no `ui/view.js` (see `docs/common-ui.md`) |
| `asset` | no | A file the user loads: `{ key, file, mediaType, maxBytes }`, where `file` is the default the plugin ships with |
| `assets` | no | Several files, up to eight, as a list of the same objects, instead of `asset`. Each needs a default: a WAV of no frames will do |
| `outputs` | no | Stereo outputs, 1 to 8 (the default is 1). The first is the main one; write the others to `io.aux` |
| `state` | no | `true` if the plugin keeps something besides its parameters (a learned profile) that must be saved with the project: implement `save_state` and `load_state`, up to `STATE_BYTES` (8192) bytes, versioned |
| `messages` | no | `true` if its `ui/view.js` sends the module messages with `jig.relay(bytes)`: implement `message`. The processor passes a `Uint8Array` or `ArrayBuffer` of 1 to 8192 bytes, between blocks; a plugin without it ignores them |
| `cautions` | no | Sentences a user must know before using it |
| `licenceId` | no | Defaults to `'MIT'`. A port of downspout code keeps that code's licence |

### Port fields

```js
{ symbol: 'pivot', name: 'Pivot', default: 1000, minimum: 20, maximum: 20000, unit: 'hz',
  logarithmic: true, comment: 'The frequency the tilt turns about. It is not changed.' }
```

| Field | Meaning |
|---|---|
| `symbol` | `snake_case`, unique, never renamed once published. It becomes `param::PIVOT` in Rust |
| `name` | Sentence case, as a person says it: `'Stereo link'`, not `'Stereo Link'` or `'stLink'` |
| `default`, `minimum`, `maximum` | Numbers. The default must lie in the range, or generation fails |
| `unit` | An LV2 unit name: `'db'`, `'hz'`, `'ms'`, `'s'`, `'pc'` (percent), `'semitone12TET'`, `'cent'`, `'bpm'`, `'beat'`, or leave it out |
| `logarithmic` | `true` for frequencies, times and ratios |
| `toggled` | `true` for an on/off switch (range 0 to 1) |
| `scalePoints` | A choice: `[{ label: 'Off', value: 0 }, { label: 'On', value: 1 }]`. Values are 0, 1, 2… |
| `trigger` | `true` for a button that does something once (see section 4.5) |
| `comment` | One sentence that tells the user what changes when they move it |
| `displayPriority` | Higher shows first. Leave it out to keep the list order |

### Use the shared ports

`output`, `mix`, `stereo_mode` and `link` come from `bin/stages.js`. Never write them out by
hand, because `tests/stages.test.js` fails if one differs from the shared definition:

```js
import { link, mix, output, stereoMode } from '../../bin/stages.js'
// ...
ports: [ ...yourPorts, mix({ comment: 'Blend with the dry signal.' }), output() ]
```

You may override only `comment` and `displayPriority`.

### Rules for ports

- A control nobody can use is left out, not shown disabled.
- Every position of a control must mean something. Prefer a separate `Off` choice to
  "20 Hz means off".
- Leave bypass out: it is the host's job, unless the plugin has latency (see
  `docs/plugins.md`, "Bypass and gain staging").
- An oversampling control is a choice (`1x`, `2x`, `4x`, and `8x` if the crate has it).

## 3. Write the DSP in `src/lib.rs`

### The shape

```rust
mod params;
use jig_dsp::{Io, Output, Plugin};
use params::{param, PORTS};

struct Tilt {
    output: Output,
    // every other field
}

unsafe impl Plugin for Tilt {
    fn init(&mut self, rate: f32) { /* build everything; apply every default */ }
    fn set_param(&mut self, index: u32, value: f32) { /* clamp to PORTS, then apply */ }
    fn process(&mut self, io: &mut Io, frames: usize) { /* io.input -> io.output */ }
}

jig_dsp::export_plugin!(Tilt);
```

Copy from a built plugin that is close to yours:

- `jigutil`: smallest, with a smoothed matrix
- `jigeq`: filters, bands, readings, and a spectrum
- `jigcomp`: dynamics, bands, sidechain, and mix
- `jiglimit`: lookahead, oversampling, and latency

### The rules for `src/lib.rs`

1. **State starts as zeroed memory.** Every field must be valid as all-zero bytes. A field
   whose `new()` computes something (filters, oversamplers, `GainComputer`, `Dither`,
   `TruePeak`, `Crossover`) must be rebuilt in `init`. A zeroed filter outputs silence, not
   the input.
2. **`init` applies every default.** End `init` by applying `PORTS[i][0]` for each port, then
   reset every smoother so the plugin starts at its defaults instead of gliding to them.
   `init` is called once only. Tests must not call it again.
3. **`set_param` clamps first:** `value.clamp(PORTS[i][1], PORTS[i][2])`. Ignore an index
   `>= param::COUNT`.
4. **`process` never allocates, never panics, never grows memory.** It has no `Vec`, no
   `Box`, no `String`, no `format!` and no slice indexing that can go out of bounds. Every
   buffer is a fixed-size array in the struct.
5. **Use `param::NAME`, never a number**, for port indices. Use `reading::NAME` for readings.
6. **Smooth every continuous control** with `Smoother` (20 ms, `SMOOTH_MS`) or a stage that
   does it. A switch that changes the sound crossfades. Nothing may click.
7. **Use the stages** for what they cover: `Output`, `Mix`, `StereoFrame`, `Key`, `Link` and
   `Peak` (`crates/jig-dsp/src/stage.rs`). Use `level_db` for detector levels and
   `db_to_gain` for gains.
8. **Report latency.** If the plugin delays the signal, return the frames from `latency()`,
   and set `latencyFrames` in `plugin.js` to the default's value at 48 kHz. Delay the dry
   path by the same amount for `Mix`.
9. **Sanitise.** Treat non-finite input as silence. Flush values below about `1e-20` in
   feedback loops so denormals cannot stall the CPU.
10. **Time is stream position.** For MIDI, transport and anything that happens at a moment,
    locate it by frame, never by block index. Derive musical time from the transport's
    `beat`, never by counting blocks.

### Optional parts of the trait

| Method | When |
|---|---|
| `latency()` | The plugin delays its output |
| `set_key_connected(bool)` | `sidechain: true`; use the `Key` stage |
| `read(&mut [f32])` | It has `readings`; write `r[reading::NAME]`, then reset interval values |
| `midi(status, d1, d2)` | `kind` is instrument or generator, or `midi: true` |
| `set_transport(&Transport)` | `transport: true`, or a generator |
| `asset_buffer` / `asset_loaded` | It has an `asset` (an impulse response, a sample) |
| `asset_select(index)` | It has several `assets`: says which one the next `asset_buffer` and `asset_loaded` are for |
| `save_state` / `load_state` | `state: true`: the plugin saves its own bytes with the project (the processor returns them under the key `state`) |
| `message(&[u8])` | `messages: true`: bytes from its own editor. Untrusted, so check every byte and ignore what does not parse. Keep what it changes in the state if it should be saved (JigBeatGen's grid) |

A generator writes MIDI with `io.midi.send(frame, status, data1, data2)`, but in practice does it
through `jig_dsp::clock::Driver`:

```rust
fn set_transport(&mut self, t: &Transport) { self.driver.set_transport(t); }
fn process(&mut self, io: &mut Io, frames: usize) {
    self.driver.begin();                       // ends held notes on a stop or a jump
    if self.driver.running() {
        let t = self.driver.transport;
        let notes = &mut self.driver.notes;
        // the frame of each step of a grid, with swing, found from the song position
        clock::steps(t.beat, t.beats_per_frame, frames, 0.25, swing_beats, |k, frame| {
            notes.on(frame, channel, note, velocity, off_beat);   // the off is owed, and sent when due
        });
    }
    self.driver.finish(frames, &mut io.midi);  // sends everything in frame order
}
```

Make every choice a pure function of the step's number: `jig_dsp::random::chance(seed, bar, step)`
is the same number however the song got to that bar. A generator has no audio, so the headless
renderer cannot hear it: `tests/generators.test.js` plays every generator through the module's
ABI instead (it plays at its defaults, in any block size, with every port at both ends, and ends
every note it starts). In your Rust tests, `Instance::song(beat0, bpm, beats_per_bar, frames, block,
playing)` runs one and returns its MIDI, and `Instance::run_song` does the same for an audio
effect that follows the transport. A port that is a button (`trigger: true`) is a press on the
edge up; keep the count of presses in a `state: true` plugin so the project remembers it.

## 4. Add to the shared crate when you need to

If the design names a block that `crates/jig-dsp/` lacks, or you are about to write the same
code a second plugin already has:

1. Put it in the module of `crates/jig-dsp/src/` that matches `docs/common-dsp.md` section 4.
   If there is none, add a module, then `pub mod` and `pub use` it in `lib.rs`.
2. Give it unit tests in the same file: its response measured on a dense sweep (sixth-octave
   or finer), not on a few points, and its behaviour at silence, at extremes and on non-finite
   input.
3. Make it valid as zeroed memory, or document that `init` must rebuild it.
4. Run `cargo test -p jig-dsp`.
5. Update `docs/common-dsp.md` section 4 and its status.

A stage, a block together with its port, goes in `stage.rs` with its port in
`bin/stages.js` (`docs/common-dsp.md` section 5). Lift it out of working code when its second
plugin needs it, not before.

## 5. Write the Rust tests

Put tests in `src/tests.rs` (`#[cfg(test)] mod tests;` in `lib.rs`), or in a `mod tests`
block at the end of `lib.rs` if they are short. Use the helpers in
`jig_dsp::plugin::testing`:

```rust
use jig_dsp::plugin::testing::*;
let mut s = instance::<Tilt>();          // zeroed, then init(48000)
s.set(param::ANGLE, 0.5);
let y = s.run(48000, |n| { let x = noise(1)(n); [x, x, 0.0, 0.0] });
assert!(db(rms(&y[0][24000..])) < 0.0);
assert!(null_test(&mut instance::<Tilt>(), 0.0));
assert!(stability(&mut instance::<Tilt>(), &PORTS));
```

Every plugin needs these tests; the crate supplies the shared measurements so a plugin
only adds its own tolerances and mode-specific cases:

| Test | Helper | What it proves |
|---|---|---|
| Default is transparent | `null_test` / `null_error` | At defaults the output equals the input: bit for bit, or within a stated tolerance if the design says why it cannot be exact |
| Stability | `stability(instance, &PORTS)` | Silence, full-scale noise and the extremes of every port give finite output with a bounded peak |
| Each port is heard | `run` | Moving each port changes the output in the direction its comment says |
| Measured specification | `response`, `thd`, `aliasing` | Response curves, gain-reduction curves, THD and aliasing, as `design.md` lists them, checked against tolerances |
| Latency is true | `latency_is(instance, frames)` | An impulse comes out at `latency()` frames, at every setting that changes latency |
| Block size does not matter | `run` | The same input in blocks of 1, 37 and 128 frames gives the same output |

Run `cargo test -p jigtilt` and expect `test result: ok`.

## 6. Give it an editor, if the design calls for one

Most plugins need none: the host draws a panel from the ports. Write one only for what a
panel cannot show (a curve, meters, a spectrum, a grid). `docs/common-ui.md` section 2 says
which to choose.

- Meters only: add `meters: [...]` to `plugin.js`. No code.
- More: write `ui/view.js` (and optionally `ui/view.css`) using the `jig` runtime from
  `ui/common.js`: `jig.set`, `jig.begin`, `jig.end`, `jig.trigger`, `jig.onParam`,
  `jig.onReadings`, `jig.meters`, `jig.el` and `jig.svg`.

The editor rules:

- Draw from the value the host echoes back (`onParam`), never from what you just sent.
- Bracket every drag with `jig.begin(symbol)` and `jig.end(symbol)`.
- Every control works from the keyboard, and every meter has a text value. Meet WCAG 2.2 AA.
- Any curve drawn must come from the same formula the module uses, with a Node test holding
  them together (as `tests/jigeq.test.js` does).

## 7. Write the Node test

Create `tests/<name>.test.js`. Copy `tests/jigutil.test.js` and change the name. It must:

- load the processor and check it registers the profile's name and parameters, in order;
- read `src/params.rs` with `rustTable` and check every port symbol is in it;
- drive the built `.wasm` directly with seeded noise and check sound comes out;
- if there is a `ui/view.js`, check every reading and symbol it uses exists.

## 8. Build, validate, test

Run all three from the repository root, every time anything changes:

```sh
npm run build      # every plugin: generate, compile, write profile.ttl
npm run validate   # SHACL, the real-time check, and a headless render of every plugin
npm test           # cargo test for the workspace, then every Node test
```

You should see:

- `npm run build`: `built N bytes of wasm` for every plugin.
- `npm run validate`: for every plugin, `profile.ttl: ok`, the real-time check passing, and
  `produces audio: ok`.
- `npm test`: `test result: ok` for every crate, and `fail 0` from Node.

A command that exits 0 but produces nothing has failed. Check that the `.wasm` and
`profile.ttl` exist and are new.

`tests/generated.test.js` fails if a generated file is out of date: rebuild.
`tests/modules.test.js` fails if a module carries more than 4 KB of initialised data, which
means a field is not zero at start. Make it zero and build it in `init`.

## 9. Write it up

1. `plugins/<name>/design.md` becomes the manual. Rewrite each section so it describes what
   was built, not what was planned. Correct every range, default and number to match
   `plugin.js` and the tests. Remove the "Status: design" line, and keep any section marked
   "Building notes" for later work.
2. `docs/plugins.md`: add or update the plugin's row in the Status table. Say what it does,
   what is measured, and what is not done yet.
3. `docs/common-dsp.md`: mark any new block or stage as built, and list the plugin under
   what it uses.
4. `bin/site-groups.js`: put the plugin in a group for the published site. Then take its
   picture with `CHROME=/path/to/chrome npm run screenshots -- <name>`, and again whenever its
   interface changes. `bin/screenshot-settings.js` chooses what the picture shows.
5. Log any mistake in `MISTAKES.md`, newest first: what happened, root cause, prevention.

## 10. Done means all of this

- [ ] `npm run build`, `npm run validate` and `npm test` all pass, with output.
- [ ] Every port in `design.md` is in `plugin.js`, or `design.md` says why it was dropped.
- [ ] Default settings are transparent (or the stated tolerance is tested).
- [ ] Every test in section 5 exists for this plugin.
- [ ] Latency, if any, is reported, true, and matched on the dry path.
- [ ] Nothing in `process()` allocates, logs, locks or grows memory.
- [ ] `design.md` reads as a manual for what was built.
- [ ] `docs/plugins.md` has a Status row.
- [ ] No git command was run without approval.

## Mistakes to avoid

These have all happened here before.

- **A zeroed block outputs silence.** A biquad of zeros, a dither with seed zero, and a
  crossover's compensation filters all output nothing. Rebuild them in `init`.
- **Testing a filter on a handful of frequencies** hid errors of 6 to 18 dB. Sweep densely.
- **Calling `init` twice in a test.** The host calls it once. Wait out a crossfade instead.
- **Writing over a file you have not looked at.** List the folder with `ls -a` first. Edit
  configuration files rather than rewrite them.
- **Editing a generated file.** The next build silently undoes it.
- **Maths functions bring tables.** `libm`'s `exp2`, `log2`, `logf`, `expf` and others each
  link a lookup table into the module's data section, which is how JigTilt went from 754 to
  4850 bytes. Use `exp`, `log` and `pow` (other plugins already link them), and check the
  data size after adding a function. `tests/modules.test.js` fails past 4 KB.
- **A static whose initial value is not zero** puts its whole buffer into the module, so
  the module grows by the buffer's size.
- **Drawing the UI optimistically.** The host may clamp or refuse a value. Draw what it
  echoes.
