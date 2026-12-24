<!-- TODO.md -->
# TODO

Derived from `docs/*`, `docs/implementation-review.md` and a source audit on 2026-12-21.
Baseline at that date: `npm run build`, `npm run validate` and `npm test` all pass; all 40
plugins have profiles, processors and Rust tests; no `TODO`/`FIXME` markers remain in
hand-written code. Do not treat a passing headless render as proof of a documented feature.

Order: release gates and correctness first, then shared infrastructure, then product features.
Tick an item only when the change is built, validated and tested, and update the relevant
documents in the same pass.

## 0. Baseline verification — done

- [x] `npm run build` succeeds for all 40 plugins.
- [x] `npm run validate` succeeds for all profiles and processors.
- [x] `npm test` succeeds: 124 shared Rust tests, 310 Node tests, all plugin crates.
- [x] Fetched and inspected branches; merged `jigmeter-jiglimit` into local `main`.
      Local `main` is 7 commits ahead of `origin/main` and has not been pushed.

## 1. Release gates and documentation truth

- [x] **Decide CI/ publication.** `.github/workflows/release.yml` runs on `v*` tags and on
      demand: it checks out `jiggy` and `jig-spec` beside this repo, installs all three, builds,
      validates and tests every plugin, builds the site and deploys it to GitHub Pages. `docs/plugins.md`
      and `README.md` state that Pages is a mirror; `strandz.it` remains a manual release.
- [x] **Refresh stale docs.** `docs/common-dsp.md`, `docs/common-ui.md` and
      `docs/implementation-review.md` now describe the 40-plugin repo, mark the state /
      MIDI out / readings extensions as done and point at `TODO.md` for what remains.
- [x] **Align authoring docs.** `AGENTS.md` now says 9 plugin-specific Node suites so far
      and lists the site, build-all and validate-all commands.
- [x] **Check generated artefacts directly.** `tests/generated.test.js` now verifies the
      digests in every `profile.ttl` against the built files as well as regenerating the
      generator's four outputs.
- [x] **Fix compiler warnings** from the clean baseline: removed the unused `RATE`
      constants and the unnecessary parentheses. `npm test` is warning-free.

## 2. Shared DSP test helpers

`docs/common-dsp.md:71-89` and `docs/building-plugins.md:262-273` require these once,
not per plugin. `crates/jig-dsp/src/plugin.rs` currently offers `instance`, `run`,
`sine`, `noise`, `amplitude`, `db`, `rms`, `peak` and song helpers only.

- [x] `null_test(instance, tolerance)` — defaults pass noise within a tolerance after
      `latency()`; `null_error` reports the worst difference.
- [x] `stability(instance, ports)` — generated `PORTS` extremes, silence and full-scale
      noise stay finite and bounded by 1e6.
- [x] `response(instance, hz)` — lifted from JigEQ's tests into the crate.
- [x] `thd(instance, hz, level)` — lifted from JigFilter's tests.
- [x] `aliasing(instance, hz)` — non-harmonic energy over 100 periods; JigBass now calls it.
- [x] `latency_is(instance, frames)` — impulse-response window centred on the report.
- [x] Updated `docs/common-dsp.md` and `docs/building-plugins.md` with the shared helpers.

## 3. Shared UI and accessibility

- [x] Add collection-wide editor checks in `tests/editors.test.js`: focusable nodes are
      named, views change parameters only through `jig.set`, drags are bracketed by
      `jig.begin` / `jig.end`, and generated editors inline the current runtime. An
      axe-core browser pass stays a manual release audit: no browser dependency in `npm test`.
- [x] `ui/common.js`: `ports` are read from `init.profile` with the inlined `PORTS` fallback,
      and `reducedMotion()` / `onReducedMotion()` expose `prefers-reduced-motion`
      (`docs/common-ui.md` section 4).
- [x] Lifted seven shared components into `ui/components/`:
      `held`, `figures`, `freqGraph`, `spectrumLayer`, `handle`, `transferCurve`, `gainHistory`.
      `bin/generate.js` inlines the ones each view calls, dependencies first;
      `tests/components.test.js` drives them against a stub frame and
      `tests/editors.test.js` checks inlining. Still to write: the remaining planned ones
      (`envelopeEditor`, `correlation`/`goniometer`, `pitchDisplay`, `waveform`,
      `keyboard`/`scaleChooser`), and lanes and a current step for `stepGrid`, which
      exists as one row and is used by JigArp.
- [x] Create `ui/curves.js` from JigEQ's `bandGain` and JigComp's `gainAt`; the generator
      inlines it into every editor. `tests/curves.test.js` holds its constants against the
      Rust and its maths directly; the two plugin tests check it against the modules.

## 4. Cross-cutting DSP policy decisions

- [x] Recorded accepted oversampling exceptions in `docs/plugins.md` (JigLimit 1x/2x/4x,
      JigFilter's 1x label, JigDistort's 2x/4x/8x, JigBass/JigTrans/JigVoc fixed or ADAA paths,
      crush and feedback at base rate). It is no longer a universal release gate.
- [x] Recorded zero-latency exceptions in `docs/plugins.md`: which plugins offer it, and
      why the FFT, linear-phase and fixed-delay ones cannot.
- [x] Decided against second-order ADAA; first-order plus oversampling meets the measured
      aliasing targets. Recorded in `docs/plugins.md` Decisions and the shared-DSP bullet.

## 5. Plugin-level work still named in the Status table

These are deliberate scope gaps, not hidden code defects. Work them one plugin at a time.

- [x] JigMeter and JigStereo: goniometer, from 64 sample pairs in the readings
      (`jig_dsp::Scatter`, the `goniometer` component); no format change was needed.
- [x] JigLimit: program-dependent Auto release in `jig_dsp::LookaheadGain`, and a 24-snapshot
      gain-reduction history drawn by `gainHistory`.
- [x] JigEQ: dynamic bands in linear phase, each a kernel of its own mixed in as it moves; a second
      linear mode with a 16384-tap kernel for low cuts below ~40 Hz.
- [x] JigComp: lookahead and sidechain filter.
- [x] JigGlue: gain-reduction history — 24 snapshots of reduction in the readings, drawn by
      the new `gainHistory` component with a text value for the deepest cut.
- [x] JigDelay: tap tempo, and a view of the repeats from `curves.echoes`, held against the module.
- [x] JigDelay: looper, as a plugin of its own, JigLoop (the 41st).
- [x] JigVerb: decay plot, from `curves.decayTime`, measured against the module band by band;
      Shimmer, an octave up, off by default. Swell, ducking and gating are left to JigGate and
      JigDuck after it.
- [x] JigDistort: transfer-curve editor. `curves.shaper` mirrors the module's curves, a new
      `input_peak` reading marks the live level, and `tests/jigdistort.test.js` covers it.
- [x] JigFilter: response-curve editor, from `curves.filterGain`, held against the module;
      fixed the 24 dB/oct band-pass, which lost level as Resonance rose.
- [x] JigMod: LFO shape display, both sides with playheads, from `curves.lfoValue` and a
      new `phase` reading; tested against the module.
- [x] JigHarmony: keyboard display, with the new shared `keyboard` component and a reading per voice.
- [x] JigVoc: strip editor.
- [x] JigTune: pitch-trace editor, ten seconds of the heard and corrected pitch, and a `target` reading.
- [x] JigSynth: dedicated synth layout, with the new shared `controls` and `adsr` components.
- [x] JigDrum: pad editor, settings for each drum (saved as state), and an output per group,
      through new multi-output support in the crate and the generator.
- [x] JigSampler: up to eight samples mapped by root, through new support for several assets.
- [x] JigGM: the built-in fallback is 128 distinct timbres, held to that by a test.
- [x] JigGM: redistributable GM bank. Decided: CC0, public domain or MIT only; none found fits in
      24 MB, so the built-in sounds stay the default (`docs/plugins.md`, Decisions).
- [x] JigBeatGen: grid editing and hit locks, through a new shared editor message path
      (`messages: true`, `Plugin::message`); Rust and Node tests.
- [x] JigArp: per-step rests, a 16-step cycle drawn by `stepGrid`; tested in Rust and Node.
- [x] JigBassGen: next-chord lookahead for walking bass: the approach leads into the next
      bar's root over the key's progression; a Rust test covers four keys and scales.
- [x] JigMelGen: five phrase contours, and call and answer pairs (open ending, then the tonic);
      both off by default, with two Rust tests.
- [x] JigChordGen: incoming roots in progression mode, behind an `Incoming roots` switch
      (off by default); three Rust tests.
- [x] JigDuck: a drawn shape of 17 points, by drag or keyboard, sent as editor messages and saved
      in state; matched against the rendered gain.

- [x] JigSkream, the 42nd: Downspout's Skream ported (2026-12-24). Its levels and spectra were
      compared with the original's; nobody has listened to it yet.
- [x] JigChop, the 43rd: a beat chopper with live markers, steered by its controls or by text (2026-12-24). Driven in Jiggy
      by hand and through an agent's tools, and used for Jiggy's Drummer Boy, built over MCP.
- [ ] Publish JigChop and JigSkream to `strandz.it`. Until then Jiggy's `web/songs/drummer-boy` carries copies of both.

## 5a. Checked in the real host (2026-12-23)

- [x] In Jiggy, in headless Chrome, from a local build of the site: all 41 plugins load without an
      error; JigDrum's eight outputs each carry their own group, and one can be routed to another
      track; JigSampler takes a second file and saves all eight; JigLoop records, loops, stops.
- [x] Trigger buttons were sometimes lost or doubled (Record, Undo, Reroll, Learn, Reset). Fixed in
      Jiggy's `Engine.pulseParameter` and in contract section 5.6: a press now starts half a quantum
      after a quantum start. JigLoop's Play then answered 303 presses of 303.
- [x] All 26 editors opened in Jiggy's own frames, on a wide and a narrow window: no errors, nothing past
      the edge, and changes made in them reach the host. Most had a scrollbar with nothing to scroll
      (`ui/common.js`), now fixed. JigSynth was four times the 900 px Jiggy allows a frame, and is now
      in tabs. JigDrum and JigSampler are still taller than that, and JigMeter is on a narrow
      window, so those scroll inside it.

## 6. Documentation per plugin

- [x] Wrote the missing `design.md` manuals for JigLimit, JigMeter and JigUtil; JigEQ and
      JigComp already had manuals, so all 40 built plugins now have one and `site.test.js`
      checks them.
- [x] After each feature in section 5, update `plugins/<name>/design.md`, that
      plugin's row in `docs/plugins.md`, and any shared-doc status table
      (done for the JigGlue history and the shared components).

## 7. Definition of done for an item

- [ ] `npm run build`, `npm run validate` and `npm test` pass with output.
- [ ] Generated files were rebuilt, never hand-edited.
- [ ] The manual, `docs/plugins.md` and any shared-doc status table reflect the change.
- [ ] New or changed behaviour has a deterministic offline test.
- [ ] Any mistake is logged at the top of `MISTAKES.md`.
