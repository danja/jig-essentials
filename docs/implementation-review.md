<!-- docs/implementation-review.md -->
# Plugin implementation review, 2026-12-21

The findings and coverage table below are a historical snapshot. The current state is the
Status table in [the backlog](plugins.md); the follow-ups that have landed are recorded in
the next section.

All 40 entries have substantive audio or MIDI processing and behaviour-specific Rust tests.
“Built” in the [backlog](plugins.md) establishes less than full plan coverage. Most design
documents now describe the shipped version, including scope decisions. I compared those
manuals with the feature descriptions below the backlog's Status table, the processor
sources, generated modules and tests. The original plans cannot be reconstructed from
these manuals alone.

## Follow-up, 2026-12-21

The three findings below describe the original reproductions. The following changes
have since landed in the workspace.

- The processor splits at loop edges and the shared MIDI clock rounds before assigning
  a sample to a block. [Processor tests](../tests/processor.test.js) check both whole
  and fractional edges, restoration failures and delayed latency announcements.
- Rejected saved files and state generate nonfatal warnings. The shipped file takes
  over when available. JigGM reinstalls the cached bank after a failed live replacement.
  JigDenoise validates all bins before replacing a noise profile. The reference host
  currently ignores nonfatal messages during startup, so the warning may not be visible.
- JigPMix tracks the current unit at 100%. Its manual now gives the conditions for
  coordinated ranks. Independent probabilities retain their original semantics.
- JigDelay gained independent right timing and oversampled drive. JigFilter and
  JigDistort gained 8x processing and now report 39 frames of latency. JigTune gained
  optional formant preservation. JigTilt and JigPitch now report delayed switches.

## Original findings in priority order

### 1. High — a loop boundary inside a processing block can lose notes

[Transport wrapping](../bin/processor-template.js) happens at the start of each
chunk. [Chunk selection](../bin/processor-template.js) splits for MIDI input and
the module frame limit only. Rust receives a starting beat and a constant slope, so it
continues past the end of the loop until the next chunk. The five MIDI generators and
other beat-position consumers share this code.

Reproduced with the generated processors in the worklet stub from tests/support.js.
Use 48 kHz, 120 BPM, loop [0, 1.375) beats, start beat 1.375 − 64/24000 and 128 frames.
Hold middle C for JigArp. Feed unity to both channels for JigDuck. Repeat with an
otherwise irrelevant CC 1 value 0 queued at frame 64 to force a split.

| Observation | Ordinary block | Split at loop |
|---|---:|---:|
| JigArp note-on at frame 64 | Missing | Present |
| JigDuck sample 100 | 0.919167 | 0.503266 |

Split at the first sample on or after the loop end and recompute transport there.
Test both fractional and integral sample boundaries through the worklet. Direct module
tests supply transport themselves and cannot catch this error.

### 2. High — project restore can silently change the sound

[Initialisation](../bin/processor-template.js) ignores false returns from loadAsset
and loadState, then posts ready. The later loadAsset message path does report failure.
With four invalid bytes under each of sample, ir and bank respectively, JigSampler,
JigIR and JigGM each posted only ready. JigDenoise did the same with a two-byte state.
This can also affect a valid [noise profile at a different sample rate](../plugins/jigdenoise/src/lib.rs).
Surface a nonfatal restore error identifying the rejected item and fallback. Test
initialisation separately from live replacement.

JigGM also has a save/reopen mismatch identified by source inspection. For an in-range
replacement, [requesting the buffer](../plugins/jiggm/src/lib.rs#L526) invalidates the
current bank before parsing. On rejection it uses built-in voices, as documented.
[The processor cache](../bin/processor-template.js) still holds the previous good
bank and returns it on stateRequest. Reopening can therefore restore a different
instrument from the one heard when saving. Keep the active and saved asset consistent
and test good bank → rejected replacement → save → reopen.

### 3. Medium — JigPMix grouping has undocumented conditions and a stale reading

[The probability rule](../plugins/jigpmix/src/lib.rs) compares a shared draw with
each instance's own probability raised to its rank. The [manual](../plugins/jigpmix/design.md#L30)
promises ordered dropouts. The [rank test](../plugins/jigpmix/src/tests.rs#L80) changes
rank while keeping probabilities equal. With default seed, group, unit and hold, Fade 0,
I measured the following over bars 0–15, where 1 means audible.

| Rank | Probability | Output |
|---|---:|---|
| 1 | 10% | 0010000100000001 |
| 2 | 90% | 1111111111111111 |

Document that seed, rerolls and decision slots must match and effective thresholds must
decrease with rank. Equal probabilities and matching timing achieve that. Rank 1 can
still drop out. At 100% the [fast path](../plugins/jigpmix/src/lib.rs) kept reporting
unit 0 through bar 15. Update the reading independently of the audio bypass.

## Plan coverage by plugin at the time of review

The middle column identifies concrete processing or behavioural checks. The right
column records selected limitations or the next check. A blank assessment of a feature
should not be inferred from a passing render. Source and tests are under
[plugins](../plugins), generally in src/lib.rs and src/tests.rs, sometimes inline.

| Plugin | Implementation evidence | Scope or remaining check |
|---|---|---|
| JigUtil | Matrix pan laws, polarity smoothing, sample-accurate delay | No individual manual. Status says 17 Rust tests, current crate lists 8. |
| JigMeter | EBU tones, correlation, transparent passage | No individual manual or goniometer. |
| JigLimit | True-peak ceiling, clipping, dither | No individual manual. Single release time, no 8×. |
| JigEQ | Matched bands, dynamic detector, symmetric linear-phase kernel | No individual manual. Dynamics unavailable in linear phase. Low-cut accuracy limited below about 40 Hz there. |
| JigComp | Multiband reconstruction and static transfer tests | No individual manual. Lookahead and key filtering remain extensions. |
| JigTilt | Pivot accuracy, tilt sweep and linear phase | Core plan covered. |
| JigGlue | Linked gain, dual-time auto release and key filtering | Gain history deferred. |
| JigGate | Hold, hysteresis, expansion, external key and lookahead | Core plan covered. |
| JigDenoise | Learned and adaptive noise reduction, residual reconstruction and state round-trip | Profile restore failures can be silent. See finding 2. |
| JigTrans | Onset and tail separation, level independence, aligned clipper | Fixed 4× clipping when enabled. |
| JigDuck | Five gain functions, MIDI and sidechain triggers, live curve | Presets only. Loop defect above. |
| JigStereo | Width, mono sum, bass split and decorrelation | Correlation shown numerically. No explicit negative-correlation alert or goniometer. |
| JigDelay | Impulse timing, ping-pong, freeze and modulation | Right time is a percentage offset. Feedback tanh runs at base rate. |
| JigVerb | Measured decay, damping, decorrelation and freeze | Core plan covered. |
| JigIR | Direct convolution comparison and true-stereo routing | Restore error above. |
| JigMod | Flanger and phaser notch tests, beat-locked LFO | Shape display deferred. |
| JigDistort | Seven shapers, antiderivatives, latency and alias tests | 2× and 4× only. Crush deliberately operates at base rate. |
| JigFilter | Ladder resonance, SVF and modulation | No 8× or response editor. |
| JigPitch | Pitch, spectral envelope and delay alignment | Formant control confined to Quality mode. |
| JigHarmony | Diatonic pitch, vibrato and MIDI voices | Keyboard display deferred. |
| JigTapeStop | Speed curve and octave at half speed | Core slowdown and recovery implemented. |
| JigVoc | Independent stage tests including de-esser listen and drive | Air integrated in EQ. ADAA drive without oversampling. |
| JigTune | Target pitch, correction speed and outgoing MIDI | Backlog requests formant preservation. Manual drops it. |
| JigBass | Odd/even harmonics, sub and mono crossover | Fixed 4× shaper. |
| JigSpect | FFT tone level, slope and sidechain overlay | Range and peak hold are UI functions. |
| JigTuner | Pitch across range, harmonics and mute | Display choice is a UI function. |
| JigSynth | Oscillator tuning, beating, filters and voice control | Generated panel, dedicated synth layout deferred. |
| JigDrum | All 47 keys, choke, tuning, decay and placement | Seven control groups, fixed placement, one stereo bus. Backlog asks for per-voice controls and outputs. Drive at base rate. |
| JigPerc | Modal ratios, strike nulls, damping and material tests | Core plan covered. |
| JigString | Pluck comb, bowed stability, hammer and body tests | Core plan covered. |
| JigWind | Reed, lip and jet models with pitch and breath tests | Sax uses the cylindrical clarinet loop with changed reed parameters. |
| JigKeys | Drawbar harmonics, rotor inertia and piano response | Generated sliders for drawbars. |
| JigSampler | WAV resampling, loop and slice playback | One sample across the keyboard. Multi-zone sample mapping deferred. |
| JigGM | SF2 zone layering, tuning, envelopes and 16-channel playback | No bundled bank. Fallback uses 16 melodic families. Testing every program sounds does not establish 128 distinct timbres. |
| JigBeatGen | Seeded step patterns and paired MIDI events | Grid editing and hit locks deferred. |
| JigArp | Pattern order, gate and held-note playback | Loop defect above. Per-step rests deferred. |
| JigBassGen | Style, chord following and scale membership | Walking approach uses current root, no next-chord lookahead. |
| JigMelGen | Phrase repetition, range and cadence | Contour selection and call/response deferred. |
| JigChordGen | Weighted progression, voicing movement and incoming-note mode | Progression mode does not take incoming roots. |
| JigPMix | Seeded gate, unit timing, hold and fades | One instance per track replaces the proposed multi-input mixer. See grouping above. |

## Original verification and limits

The workspace lists 365 plugin Rust tests plus 123 shared-crate tests. All 297 Node
tests passed with test isolation disabled to count individual cases. The preceding
full build, validation and workspace test run passed. MIDI generators require event
checks, supplied by tests/generators.test.js. The general render checks establish
finite output and bounds, not musical accuracy. The probes above used generated
processors and built Wasm in a stub worklet. They were separate from the passing suite.

This review did not audition every preset, exhaustively automate controls, compare
against all downspout reference vectors, or certify browser performance or accessibility.
The backlog also specifies tag-triggered CI and Pages publication. No .github/workflows
directory is present here. The cross-plugin Off/2×/4×/8× oversampling target remains
unmet. Decide which documented exceptions are accepted before treating it as a release gate.
