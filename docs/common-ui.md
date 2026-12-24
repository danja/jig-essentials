# Common UI

What the plugins in `docs/plugins.md` share in how people see and operate them: ports (which
are the generated panel), skins, `jig:ui` editors, the shared editor runtime and components,
the visual tokens, and the accessibility patterns. `docs/common-dsp.md` is the companion for
the audio side.

The governing rules are the Jig specification's: contract section 9, `messaging.md` section 2, and
`docs/plugin-ui.md`. Where this document and those disagree, they win.

## 1. Where things stand

The generated panel is still the default. Twenty-two plugins have a hand-written `ui/view.js`;
four more use the generated meters-only editor. Every editor is inlined by
`bin/generate.js` after `ui/common.js` and `ui/common.css`, so the profile digest covers
everything the page runs. The remaining editor gaps are tracked in `TODO.md`.

Defects fixed in the survey:

- **Optimistic rendering** (fixed 2026-12-20). `jig.set` wrote the requested value into
  `params` and redrew, where `messaging.md` section 2.3 requires rendering from the
  `parameter` message the host sends back. It now only sends.
- **No gestures** (fixed 2026-12-20). JigEQ's handles dragged without `gesture`
  `begin`/`end`, so a drag recorded as hundreds of automation edits. `jig.begin` and
  `jig.end` now bracket it. `tests/common-ui.test.js` holds both fixes.
- **Mirrored maths** (fixed 2026-12-21). `bandGain` and `gainAt` now live in `ui/curves.js`,
  inlined into every editor by `bin/generate.js`. `tests/curves.test.js` holds the constants
  against the Rust once; the two plugin tests drive the shared functions through the real
  module instead of carrying drifting copies.
- **Duplicated view code** (fixed 2026-12-22). Seven components were lifted out of
  the Meter, Limit, Comp, EQ and Glue views into `ui/components/`. `bin/generate.js` inlines only
  the components a view calls, dependencies first; `tests/components.test.js` drives each
  against a stub frame, and `tests/editors.test.js` checks that every generated editor
  inlines the current source of everything it uses.

## 2. Choosing an interface

From contract section 9 and `docs/plugins.md` under UI:

1. **Generated panel**: the default and the expected case. It is drawn from the ports. Good
   ports (section 3) are most of the UI work for most plugins.
2. **Skin** (`jig:skin`, SVG or HTML, no script): when a fixed layout helps but nothing
   needs drawing from live data. The host supplies roles, names, keyboard handling and focus.
3. **`jig:ui` editor**: only for what a panel cannot express. That covers curves and graphs,
   gain-reduction and level meters, spectra, waveforms with markers, pattern grids, and
   keyboards. It is offered beside the panel and is never the only way to a port. A control
   that is just a port belongs in the panel, not the editor.

| Plugin | Interface | What the editor adds |
|---|---|---|
| Util, Tilt, Delay, Verb, Mod | panel | — |
| Meter, Limit, Glue, Gate, Trans | meters editor | level, reduction, held values |
| EQ, Filter | graph editor | response over spectrum, handles |
| Comp, Distort | curve editor | transfer curve with live dot, meters (Distort's is sample in against sample out) |
| Spect, Denoise | spectrum editor | spectrum, noise profile |
| Stereo | meters editor | correlation, goniometer |
| Duck, TapeStop (curve) | envelope editor | drawn breakpoints |
| Tuner, Tune | pitch display | note, cents, strobe |
| Sampler, IR | waveform editor | markers, zones, slices |
| BeatGen, Arp, PMix, BassGen | grid editor | steps per lane |
| Harmony, ChordGen, MelGen | keyboard and scale | held notes, scale degrees |

## 3. Ports are the UI

The generated panel is drawn entirely from the ports, so consistency starts here. These
apply in `plugin.js`, and the shared port functions in `bin/stages.js` (`docs/common-dsp.md`
section 5) enforce them for every stage.

**Standard symbols.** One name for one meaning across the collection: `output`, `mix`,
`stereo_mode`, `link`, `attack`, `release`, `hold`, `threshold`, `ratio`, `knee`, `makeup`,
`oversampling`, `drive`, `sync`. Repeated runs are prefixed `b<n>_` and grouped as
`Band <n>`.

**Units and ranges.**

| Quantity | Unit | Scale | Usual range |
|---|---|---|---|
| Level, gain, threshold | `db` | linear in dB | output −24 to +24; threshold −60 to 0 |
| Frequency | `hz` | logarithmic | 20 to 20000 |
| Time | `ms` | logarithmic | attack 0.1 to 200; release 5 to 2000 |
| Proportion | `pc` | linear | 0 to 100 |
| Q, ratio | none | logarithmic | Q 0.1 to 30; ratio 1 to 20 |
| Choice | none | `scalePoints` | labels in sentence case |

**Names and comments.** Names are sentence case and as short as stays unambiguous ("Cut
slope", not "Slope"). Every port that is not self-evident has a `comment` of one or two
sentences. A comment says what the port does in terms of the sound and what its extremes
mean, and gives the neutral value where there is one ("0 is off").

**Display priority.** The aim is for every panel to order the same way: character controls
first, then dynamics times, then routing (`stereo_mode`, `link`), then `mix`, then `output`,
with bands after their globals. For now each plugin gives the priorities, which the stage
functions accept as an override; JigComp, for one, puts `output` near the top. Settling one
order is a decision to take before the next dynamics plugin.

**Leave it out.** A control nobody can use is left out, not shown disabled (AGENTS.md). A
port that has no effect in some mode says so in its comment, as JigEQ's dynamic range does.

**Ports for one mode.** The format cannot hide a port, so a plugin with modes shows every
port in every mode. A port that only some modes use begins its comment with them: "Flanger
and phaser: loop gain of the fed-back signal." Where a mode-only port is really a refinement
of the mode, fold it into the mode's choices instead, as JigGate's expander ratios are
("Gate, Expander 2:1, Expander 4:1"). Decided 2026-12-20, provisionally. If the format gains
port visibility, these comments become its conditions.

## 4. The shared editor runtime (`ui/common.js`, exists)

`bin/generate.js` inlines `ui/common.css`, `ui/common.js` and the plugin's `ui/view.js`
into one `ui/index.html`, so the profile's digest covers everything that runs. `view.js` is
the only hand-written part of an editor. It never deals with the handshake.

The `jig` object: `params`, `ports`, `set`, `begin`, `end`, `trigger`, `relay`, `reading`,
`onParam`, `onReadings`, `reducedMotion`, `onReducedMotion`, `$`, `el`, `svg`, `meters`,
`components`, `fixed`, `minus`, `db`, `hz`, `start`.

- `set(symbol, value)` asks the host. `params` and the view change only on the echoed
  `parameter` (messaging.md 2.3).
- `begin(...symbols)` on pointer down and `end(...symbols)` on pointer up or cancel bracket
  a drag. `end()` with no symbols closes all open gestures, and losing focus does the same.
  Keyboard steps are discrete edits and are not bracketed.
- `trigger(symbol)` presses a trigger port (contract 5.6).
- `relay(payload)` sends an opaque payload to the processor. A plugin that declares
  `messages: true` gets bytes (a `Uint8Array`) in its module's `message`; others ignore it.
  The view draws the result from the readings the module sends back, as with parameters.
- `ports` is the inlined `PORTS` table until `init` arrives, then the host's profile ports
  mapped into the same array and object. Views keep the reference they were given.
- `reducedMotion()` and `onReducedMotion(fn)` expose `prefers-reduced-motion`; animated
  displays must check the first or subscribe to the second. `tests/common-ui.test.js` covers
  both with a stub host.

## 5. Components

Each component is a function on `jig.components` that registers its own
`onParam`/`onReadings` handlers where needed and returns its elements.
`bin/generate.js` inlines the component files a view calls, dependencies first. It finds them by
the text `jig.components.<name>`, so write that in full: a destructured name is left out. Every
component meets section 7 on its own, so a view built from components is accessible without
further work.

| Component | Shows | Status | Plugins |
|---|---|---|---|
| `meters` | rows of label, bar, figure: level, gain reduction, text | exists in common.js | Meter, Limit, Comp, Glue, Gate, Trans, Stereo |
| `controls` | a titled group of sliders and choices, one per port, native inputs with text values | exists | Synth, Drum, Sampler, Loop |
| `tabs` | sections shown one at a time, for an editor taller than a host allows (Jiggy caps a frame at 900 px) | exists | Synth |
| `adsr` | an envelope with three draggable handles | exists; uses `handle` | Synth |
| `held` | held maxima with a Clear button, kept in the editor | exists; uses `figures` | Meter, Limit, Glue |
| `figures` | a `dl` of named readings with a note against a target | exists | Meter, Limit, Spect |
| `freqGraph` | 20 Hz–20 kHz log axis, dB axis, grid, labels | exists | EQ, Filter, Spect, Denoise, Comp (crossovers), Tilt if it gets an editor |
| `spectrumLayer` | live spectrum filled under a graph | exists; uses `freqGraph` | EQ, Spect, Denoise |
| `handle` | focusable, draggable point with keyboard map and gestures | exists; uses `freqGraph` | EQ bands, Comp crossovers, Filter, Duck and TapeStop points, Sampler markers |
| `transferCurve` | input dB against output dB, unity line, live dot | exists | Comp, Glue, Gate. Distort draws a waveshaper, sample against sample, in its own view, from `curves.shaper` |
| `gainHistory` | scrolling history of gain-reduction readings, with the deepest as text | exists; uses `figures` | Glue, Limit (both use it) |
| `envelopeEditor` | breakpoints over a beat or time axis | to write. Duck draws 17 fixed points in its own view | TapeStop |
| `goniometer` | a scatter of 64 recent sample pairs, with its shape in a sentence | exists; needs `dots` last in `readings` | Meter, Stereo (both use it) |
| `pitchDisplay` | note, cents, strobe | in Tuner's own view; Tune draws a trace in its own | Tuner |
| `waveform` | overview with markers and zones | Sampler draws it in its own view, with `handle` for the markers | Sampler, IR |
| `stepGrid` | one row of play/rest steps as buttons, with the resting steps in a sentence | exists, one lane; several lanes and the current step still to write | Arp (uses it); PMix, BassGen. BeatGen's three-state grid (pattern, locked, forbidden), with lanes, a current step and arrow-key movement, is in its own view for now |
| `keyboard` | notes marked on a piano keyboard; display only, and the view says them as text | exists | Harmony (uses it); ChordGen, MelGen, Arp |
| `scaleChooser` | scale degrees | to write | ChordGen, MelGen, Tune |

Components that draw a curve from parameters use **`ui/curves.js`** (exists): the analogue EQ
prototypes from `eq.rs`, the `GainComputer` curve from `dynamics.rs`, JigDistort's shaper
(`shaper`), JigFilter's SVF and ladder responses (`filterGain`), the `jig_dsp::lfo` shapes
(`lfoValue`, used by JigMod), JigVoc's strip (`voiceGain`), JigSynth's filter and waves
(`synthFilter`, `oscValue`), JigSkream's mouth (`talkValue`), JigVerb's decay time (`decayTime`) and JigDelay's repeats
(`echoes`). They are pure: a caller
passes the settings, so a test can evaluate them without a host. `jig.curves` exposes them to
a view. `tests/curves.test.js` checks the EQ and dynamics constants against the Rust and the
maths directly; JigEQ, JigComp, JigFilter, JigVerb, JigDelay and JigSkream hold their curves against their built
modules, and the JigDistort, JigFilter and JigVerb tests check their own constants.

## 6. Visual design

**Tokens** (`ui/common.css`). Contrast is measured against the panel `#1a1e24` and the well
`#0e1116`:

| Token | Value | Meaning | On panel | On well |
|---|---|---|---|---|
| `--fg` | `#e6e8eb` | text | 13.6 | 15.4 |
| `--dim` | `#a3acb6` | labels, secondary text | 7.3 | 8.2 |
| `--accent` | `#3d8bfd` | signal, curves, level | 5.0 | 5.7 |
| `--cut` | `#f0b429` | gain reduction; level past an advisory ceiling | 9.0 | 10.2 |
| `--lift` | `#4cc38a` | gain added (upward, expansion open) | 7.6 | 8.5 |
| `--over` | `#ff6b6b` | over the ceiling or target | 6.0 | 6.8 |
| `--line` | `#6b7685` | control borders | 3.6 | 4.1 |
| focus | `#7fb3ff` | focus ring | 7.8 | 8.8 |
| `--grid` | `#2b323c` | gridlines, decorative | 1.3 | 1.5 |

The three hand-written editors define their own palettes and should move onto these tokens.
The meanings are fixed across the collection: amber means caution, either gain taken away
(drawn from the right) or a level past its advisory ceiling (drawn from the left); green
means gain added; red means over a hard limit. Colour never carries a meaning alone; the
figure beside it says the same thing.

**Scales.** Every meter and graph uses the same ones, so readings compare at a glance:

| Scale | Range |
|---|---|
| Level bars | −60 to +3 dBFS |
| Gain-reduction bars | 0 to 24 dB, drawn from the right |
| Frequency axis | 20 Hz to 20 kHz, log, three decades; grid at 50, 100, 200, 500, 1k, 2k, 5k, 10k |
| EQ dB axis | ±27 dB; grid every 9 dB |
| Spectrum | −90 to 0 dB |

**Type and size.** 16 px body, 14 px headings, monospaced figures so they do not jitter. SVG
axis labels are 11 px: these are decorative repeats of values available as text, but they
should rise to 12 px where layout allows. Every target is at least 44 CSS pixels. Graphs are
SVG with a `viewBox`, scaled to the frame's width.

**Text conventions.** Use a true minus (`jig.minus`), units after a thin space, `—` for no
reading, "silent" for silence and "none" for no reduction. Frequencies show as "250 Hz" or
"2.50 kHz" (`jig.hz`).

## 7. Accessibility patterns

WCAG 2.2 AA is required for every editor and skin. These patterns make it routine:

- **Text first.** Every reading is text. Bars, curves and spectra are decoration with
  `aria-hidden`, unless they are themselves a control.
- **No live region.** Ten updates a second would drown a screen reader. A person who wants a
  figure moves to it.
- **Graphic controls are buttons.** A handle is a focusable `g` with `role="button"`, an
  `aria-label` built by the component's `describe()` (everything the graph shows about it, in
  words), and `aria-pressed` where it switches on and off.
- **One keyboard map** for every handle in the collection, and stated on screen under the
  graph:

| Key | Action |
|---|---|
| Left, Right | horizontal value (frequency, time) by a semitone or a fine step |
| Up, Down | vertical value (gain, level) by 0.5 dB or a fine step |
| Shift with any of these | a fifth of the step |
| Page Up, Page Down | width (Q, curve) |
| Space | switch on or off |
| Delete | remove a breakpoint, where points can be added |

- **Pointer.** Pointer capture on drag, `touch-action: none` on the handle only, and a
  double click to switch on or off. Every drag is also possible by keyboard.
- **A text alternative for every graph.** A detail line under the graph describes the
  chosen element, and each handle's label describes it alone.
- **Focus.** A visible 2 px ring (`:focus-visible`) that no component overrides.
- **Reduced motion.** Strobe and goniometer animations honour `prefers-reduced-motion`.

## 8. Testing editors

Per plugin, in its Node test (`tests/jigharmony.test.js` is a short model; `openEditor` in
`tests/support.js` runs a generated page in a stub frame):

- the editor's `PORTS` and `READINGS` equal the profile's and the Rust tables;
- `ui/index.html` contains the current `view.js` (the generated file is up to date);
- any curve the editor draws matches the built module's measured response (until
  `ui/curves.js` makes this one shared test).

Collection-wide, in `tests/editors.test.js`:

- every focusable node in a view has `aria-label` or `aria-labelledby`;
- no view posts to the host, assigns `jig.params`, or sends a `parameter` message — all
  changes go through `jig.set`;
- every drag opens with `jig.begin` and closes with `jig.end` on release;
- every generated editor inlines the current `common.js`, `curves.js` and the components its
  view calls.

Still manual: an axe-core pass over each editor in a headless browser, with a stub host that
sends `init` and some readings. The project has no browser test dependency, so the rules that
can be checked from source run on every build and the visual and ARIA-role audit stays a
deliberate release-time check.

## 9. Migration

1. Done: `jig.set` no longer renders optimistically; `begin`, `end`, `trigger` and `relay`
   added.
2. Done: JigMeter, JigLimit and JigComp are `view.js` files on `common.js`. `jig.meters`
   gained `unit`, `ceiling`, `over` and `linear` to carry them.
3. Done (2026-12-22): `held`, `figures` and `transferCurve` lifted out of the Meter, Limit
   and Comp views, `freqGraph`, `spectrumLayer` and `handle` out of JigEQ's view, and
   `gainHistory` added with JigGlue's history. Remaining components in section 5 are still
   to write.
4. Done: `ui/curves.js` holds `bandGain` and `gainAt`; `tests/curves.test.js` checks them
   against the crate and the plugin tests check them against the modules.
5. Done: `tests/editors.test.js` runs the source-level name, `jig.set`, gesture and inlining
   checks in `npm test`. `tests/components.test.js` drives each component against a stub
   frame. The axe-core pass remains a manual release audit.
