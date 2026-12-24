# Jig Essentials Plugins

A set of commonly needed DAW plugins in the Jig format. Each `###` heading below is one
plugin; the heading name is its stable identifier and directory name (`plugins/<name>/`,
lowercased).

Every plugin not yet built has a folder holding only its `design.md`: the controls, signal
flow, blocks, tests and open questions, written to become its manual. Build one by following
`docs/building-plugins.md`.

## Principles

- DSP is implemented in Rust compiled to WebAssembly. `cascade`, `drumkit` and `dynamix` in
  `~/github/jiggy/plugins/` are the Rust worked examples to copy.
- Priorities, in order: audio quality, then UI/UX, then performance.
- Essentials are production tools, not demonstrations. Where Jiggy already ships a plugin in
  the same role, the essential either supersedes it (and says how) or is dropped from this
  list. Overlaps are noted per entry under **Existing**.
- Ports of downspout plugins (`~/github/downspout/plugins/`) are rewritten against the Jig
  contract, not wrapped. Their DSP and test vectors are the reference.

## Shared DSP crate

Most plugins here need the same building blocks. Build them once, in a crate under
`crates/jig-dsp/`, with their own unit tests, before the second plugin that needs them:

- Biquad and SVF (TPT) filters with click-free coefficient smoothing.
- Parameter smoothing.
- Envelope followers: peak, RMS, with attack/release and hold.
- Oversampler: 2x, 4x, 8x polyphase half-band, with reported latency.
- First-order ADAA for memoryless nonlinearities: tanh, hard clip, fold. Second-order ADAA
  is not implemented; see the decision under Decisions.
- Lookahead delay line and true-peak (ITU-R BS.1770 4x) detector.
- K-weighting and gated loudness integration (BS.1770-4 / EBU R128).
- FFT, windowing and overlap-add for spectral plugins.
- Fixed-capacity voice allocator for instruments.

Nothing in the crate allocates after initialisation.

`docs/common-dsp.md` maps these blocks, and the larger stages built from them, onto every
plugin in this list.

## Cross-cutting requirements

### Anti-aliasing

Any plugin with a nonlinearity (saturation, clipping, waveshaping, hard-knee limiting with
fast release, FM) offers oversampling as a parameter (Off, 2x, 4x, 8x), defaulting to the
lowest setting that is clean in the plugin's normal range. ADAA is the first line of defence
for memoryless shapers and is not a substitute for oversampling where there is feedback or
memory; use both where they combine. A plugin whose oversampling changes its latency reports
the new latency so the host can compensate (see `lookahead` in Jiggy).

**Accepted exceptions (decided 2026-12-21).** The four-way control is required where a
nonlinearity runs at the audio rate and nothing else meets its aliasing target. These plugins
are accepted as they stand; a new nonlinear plugin follows the control unless it records an
exception here with a measurement.

| Plugin | Why it differs |
|---|---|
| JigLimit | clipper offers 1x / 2x / 4x, where 1x means Off; 8x adds no measurable benefit at its ceiling |
| JigFilter | labels the base rate 1x rather than Off, with 2x / 4x / 8x above it |
| JigDistort | offers 2x / 4x / 8x, with no base-rate mode; its shaper is ADAA-protected |
| JigSkream | offers 2x / 4x, with no base-rate mode: at 2x its aliasing is 7 to 12 dB below Skream's, and 8x is not offered because 4x gained at most 5 dB more |
| JigBass | first-order ADAA holds shaper aliasing below −70 dB at the tested drive; no control |
| JigTrans, JigVoc | fixed internal factor / ADAA drive; exposing it would change the model's timing or formant path |
| JigDistort crush and feedback paths | run at base rate by design: quantisation noise is broadband, not fold-back harmonics |

### Latency

Lookahead dynamics, linear-phase filtering and FFT processing introduce latency. It is
reported, never hidden, and a zero-latency mode is offered where the algorithm allows one.
**Accepted exceptions (decided 2026-12-21):** JigEQ offers Zero latency and Linear phase;
JigGate and JigComp offer 0 ms lookahead. JigLimit's lookahead is 1–10 ms because a ceiling limiter
needs it. JigDenoise, JigHarmony and JigPitch report a fixed 2047-frame analysis latency and
JigTune 480; JigBass and JigSkream report a fixed 37-frame shaper delay and JigDistort / JigFilter 39 from
their oversampling defaults. None of these can offer zero latency without changing the
algorithm, so reporting and host compensation are what the contract requires of them.

### Sidechain

Plugins that can be keyed take an external key on input channels 3 and 4, following
`dynamix`. When the key is not connected, the main input keys itself.

### Bypass and gain staging

Every audio effect has a mix (dry/wet) where it makes sense and an output gain. Bypass is
the host's job, not a parameter, unless the plugin has latency, in which case its internal
bypass stays latency-aligned.

### UI

The host's generated panel is the default. A `jig:ui` or `jig:skin` is shipped only where a
control or display cannot be expressed as a panel: EQ curves, gain-reduction and level
meters, spectra, waveform editors, pattern grids. All of these meet WCAG 2.2 AA, including
keyboard operation of every graphic editor and a text alternative for every meter.
`docs/common-ui.md` sets out the shared editor runtime, components, tokens and patterns.

### Tests

Each plugin has:

- Unit tests of its DSP in Rust (`cargo test`), including the null test (unity settings
  pass audio bit-identically or within a stated tolerance) and a stability test (no NaN,
  no denormal stalls, bounded output under extreme settings and silence).
- Offline integration tests using Jiggy's shared tools: `npm run validate` on the profile
  and `npm run check-plugin` rendering sound.
- Measured specifications where they apply: frequency response, THD, aliasing at 10 kHz
  input, gain-reduction curve, latency. These are checked against tolerances, not eyeballed.

### CI and documentation

`.github/workflows/release.yml` runs on `v*` tags and on demand: it checks out `jiggy`
and `jig-spec` beside this repository, installs the dependencies of all three, builds,
validates and tests every plugin, builds the site, and deploys it to GitHub Pages. Documentation is written alongside
each plugin in `design.md`; `bin/build-site.js` publishes the public part of that manual, or
the profile's controls where there is no manual. Pages cover purpose, controls, I/O and
latency where the manual has them; signal-flow diagrams exist only in manuals that include
them. Pages publishes a mirror at `danja.github.io/jig-essentials/`; publication to
`strandz.it/jig-essentials/` remains manual via `deploy/`.

## Decisions

Taken as defaults on 2026-12-14; revisit any of them by editing this section.

- **IRIs.** Plugins are published under `https://strandz.it/jig-essentials/plugins/<name>/`,
  alongside Jiggy's own `https://strandz.it/jigdaw/plugins/`.
- **Licence.** MIT, matching `LICENSE`. Ports of downspout code keep the licence of what
  they port, recorded in their `profile.json`.
- **Overlap with Jiggy.** The plugins in Jiggy stay as worked examples of the format; the
  essentials are the user-facing set and are built to production quality. An essential does
  not depend on a plugin from Jiggy at run time.
- **easyeffects-presets.** Not on this machine and not needed to start. Its value is preset
  chains for voice and music cleanup; JigVoc and JigDenoise are where it applies, and it is
  revisited when those are built.
- **JigGM bank.** Decided 2026-12-23: only a bank that is CC0, public domain or MIT may ship, and
  until one fits, the built-in synthesised sounds are the default. Checked that day: MuseScore
  General is MIT (after FluidR3) but 206 MB as SF2, against the 24 MB JigGM takes, and its SF3 is
  38 MB and needs a Vorbis decoder; TimGM6mb is small enough but listed as GPL. A cut-down bank
  made from MuseScore General would be allowed, if its notices go with it.
- **Looper.** Its own plugin, JigLoop, not a mode of JigDelay (2026-12-23): recording and
  overdubbing need other controls and far more memory than a delay.
- **Build order.** Simplest first, so the shared crate grows under real use: JigUtil, then
  JigMeter (shares nothing nonlinear but needs the K-weighting and true-peak code JigLimit
  will reuse), then JigEQ, JigComp, JigLimit, and onward through Core.
- **Second-order ADAA.** Not wanted for this collection (decided 2026-12-21). First-order ADAA
  already holds JigBass's shaper below −70 dB aliasing, and the plugins that need more use
  oversampling; a second-order term would add state and cost without a measured target it is
  the only way to meet. Reopen only with a measurement that first-order ADAA plus the available
  oversampling cannot meet.

## Status

| Plugin | State |
|---|---|
| JigUtil | Built. Profile validates, renders in `check-plugin`, 8 Rust tests and a Node suite. |
| JigMeter | Built. Sample and true peak, RMS, momentary, short-term and integrated loudness, loudness range, correlation, four targets, in a `jig:ui` editor. Integrated loudness meets EBU Tech 3341 cases 1 to 4 to 0.1 LU; range meets Tech 3342 cases 1 and 2 to 1 LU. A goniometer is drawn from 64 sample pairs in each snapshot. |
| JigLimit | Built. Lookahead true-peak limiter (1 to 10 ms), fixed or program-dependent Auto release, soft or hard ADAA clipper at 1x, 2x or 4x, stereo link, TPDF dither with optional noise shaping for 16 and 24-bit, and a `jig:ui` (gain reduction, input, output true peak, held maxima, momentary and short-term loudness, and a 24-snapshot gain-reduction history with a text value). Holds noise driven 24 dB into a -6 dBTP ceiling to within 0.05 dB. Latency is padded to the clipper's worst case, so only Lookahead changes it: 140 frames at 48 kHz by default. |
| JigEQ | Built. Eight bands (bell, shelves, cuts of 6 to 48 dB/oct, notch, band pass) of matched sections that follow the analogue curves to 20 kHz: bells and shelves within 1 dB, low cuts within 0.5 dB at any depth. Stereo, Left/Right or Mid/Side with per-band channel, a dynamic range per bell or shelf keyed from its own range of the input or the sidechain, and two linear-phase modes, in which the dynamic bands still move: Linear (2176 frames of latency, reported on change) and Linear, fine lows (8320), whose longer kernel plays steep cuts below 40 Hz as drawn. A `jig:ui` editor draws the curve over a live spectrum, with draggable, keyboard-operable band handles; a Node test holds the drawn curve to what the module plays. |
| JigComp | Built. One to four bands on allpass-compensated LR4 crossovers that sum flat to 0.02 dB; per band threshold, ratio, knee, attack, release, makeup, and a lower stage that expands or compresses upwards; sidechain keying (split by its own crossover), stereo link, Mid/Side, and a mix whose dry path is the unprocessed band sum, so parallel compression stays in phase. A display-only `jig:ui` draws each band's transfer curve with its live level, and its gain. Ports are written once in `plugin.js` and generated into the profile, the processor, the module and the editor. Lookahead runs from 0 to 10 ms with reported latency. Optional high-pass and low-pass filters shape the detector input. |
| JigTilt | Built. A straight line of gain against log frequency about a pivot (−6 to +6 dB/oct, held within 18 dB), made of matched first-order shelves a third of an octave apart; within 0.5 dB of the line from 20 Hz to 20 kHz, and the pivot stays at 0 dB. Optional 12 dB/oct low and high cuts that fade in and out. Bit-transparent at default, zero latency, click-free under a sweep. A linear-phase mode (8192 taps, 4224 frames of latency, switched in silence) with the same magnitude. A `jig:ui` editor draws the response over a live spectrum with pivot and tilt handles, operable from the keyboard; a Node test holds the drawn curve to what the module plays. |
| JigGlue | Built. Stereo-linked VCA-style bus compressor: threshold, ratios 2, 4 and 10:1, stepped attack (0.1 to 30 ms) and release (0.1 to 1.2 s) or Auto, a fixed 6 dB soft knee, a key high-pass (60 to 150 Hz), makeup, mix and output, and a sidechain input. Auto release blends a 40 ms and an 800 ms release by how long compression has lasted. Static curve within 0.25 dB of the soft-knee formula; attack and release within about 10%. A `jig:ui` editor shows the reduction and level meters plus a 24-snapshot gain-reduction history with a text value for its deepest cut. |
| JigGate | Built. A gate and two expanders (2:1, 4:1) on one linked RMS detector, with hysteresis, hold, a key high-pass and low-pass with listen, lookahead to 10 ms (reported as latency) and a sidechain. Meters-only editor. Tests: Range 0 is bit-transparent, thresholds, hold and release times, no chatter in the hysteresis band, lookahead, external key, expander ratios. |
| JigTrans | Built. Level-independent transient shaper: Attack ±15 dB, Sustain ±24 dB from a 3 ms and a 30 ms RMS reading, sensitivity, detection high-pass, an optional 4x Soft or Hard clipper with its latency reported and the dry path aligned, mix and output. Tests: bit-transparent at zero, same gain curve at −60, −20 and 0 dB within 0.1 dB, onset and tail each shaped on their own. |
| JigDuck | Built. A dip of five shapes (Pump, Sharp, Smooth, Gate, Ramp) or one drawn in the editor, with depth to 60 dB, length, curve and offset, started by the host's beat (1/1 to 1/16), a sidechain onset or a MIDI note. The gain is a pure function of position in the dip, so it is the same in any block size and after a transport jump (tested at blocks of 128, 37 and 1). The editor shows the gain curve and live playhead. Every shape matches rendered gain within 0.1 dB in tests. |
| JigStereo | Built. Width 0 to 200%, bass mono 20 to 300 Hz (a fourth-order split of the side, with the mid kept in phase), balance, rotation to ±45°, Spread by allpass (the mono sum is kept exactly) or Haas to 20 ms, and an editor with a goniometer, correlation and balance. Defaults are bit-transparent. |
| JigDelay | Built. Stereo, ping-pong and mono echoes to 4 s, free or beat-synced to the host tempo (15 note values), independent right timing or offset, feedback to 110%, low and high cut and up to 8x oversampled tanh drive in the loop, wow, flutter, duck and freeze. Time changes glide like tape (at most a half-sample per sample) and never click. Mix defaults to 30%. Its editor draws the repeats and has a Tap button. |
| JigLoop | Built. A stereo looper of up to 60 s at 48 kHz: one button records, closes the loop and overdubs, with play and stop, undo and redo of the last overdub, and clear, which can be taken back. Free, or started and closed on the song's beats or bars and then kept with the song through stops and jumps; fixed lengths of 1 to 16 bars; older layers can fade. The seam, overdubs, stops, jumps and undo do not click, and the start of a loop is kept as played. Zero latency, bit-transparent with no loop. A `jig:ui` editor has large buttons that say what they will do, and the loop's picture. The audio is not saved with the project, since plugin state is at most 8192 bytes. |
| JigVerb | Built. An algorithmic reverb after Luff's design: pre-delay to 250 ms, a four-step Hadamard diffuser, an eight-line modulated feedback network with per-line decay and damping, early reflections, Room/Hall/Plate, size, early/late, modulation, width, cuts, freeze. Measured RT60 is within 15% of Decay at 0.5, 2 and 8 s; the channels correlate below 0.3; Freeze holds within 1.5 dB. Shimmer feeds the tail back an octave up. Mix defaults to 25%. Its editor draws decay time against frequency, within 20% of the module's measured decay band by band. |
| JigDistort | Built. Seven modes (Tape, Tube, Soft clip, Overdrive, Fuzz, Fold, Crush), drive to 48 dB, bias, pre cuts, tone (a tilt), auto-gain, 2x, 4x or 8x oversampling with first-order ADAA, and a constant 39-frame latency so the clean path stays aligned. Folded harmonics are more than 60 dB down at 4x. Its editor draws the transfer curve of the current mode, drive, bias and bits, with the input peak marked on it. |
| JigFilter | Built. A zero-delay-feedback ladder (low-pass, rings from about 90%) and a state variable filter (low, high, band, notch; 12 or 24 dB/oct), with drive, an envelope follower and an LFO of six shapes (free or locked to the transport's beat) moving the cutoff, 1x, 2x, 4x or 8x oversampling, a constant 39-frame latency. Its editor draws the response curve, with a handle for Cutoff and Resonance and the moving cutoff dashed. |
| JigSkream | Built. A port of Downspout's Skream: a saturated, self-feeding scream filter into a talking stage with five moving formants, throat FM and rattle, squeeze and a clean sub. The mouth moves between two vowels in tempo, starting with each note (heard or MIDI) or locked to the song. 2x or 4x oversampling, a constant 37-frame latency. Its editor has Skream's 16 presets and draws one movement with a handle for the vowel at each end. |
| JigMod | Built. Chorus (1 to 4 voices), flanger, phaser (2 to 12 stages), tremolo and auto-pan from one LFO of six shapes, free or locked to the transport's beat (the same in any block size and after a jump), with spread, feedback to ±95% and a delay of 0.5 to 30 ms. Mix defaults to 50%. Its editor draws one cycle of the LFO for each side, with a playhead. |
| JigPitch | Built. Pitch shifting by −24 to +24 semitones and ±100 cents in two modes: Live (a two-tap sweeping delay, 480 frames of latency at 48 kHz) and Quality (an STFT phase vocoder with a cepstral envelope, 2047 frames), with formants held or shifted on their own in Quality. Both channels are processed identically and the dry path is aligned; switching mode dips briefly. Builds the shared Stft, LiveShifter and PhaseVocoder. |
| JigHarmony | Built. Up to four voices, each a phase vocoder, at fixed intervals, diatonic intervals in one of six scales in any key (the singer's vibrato is kept), or the held MIDI notes; level, pan and delay per voice, formants, humanise, an aligned dry voice, 2047 frames of latency. A YIN pitch detector and a scale model are new shared blocks. Its editor shows the note heard and each voice's on a keyboard. |
| JigTapeStop | Built. A tape slowing to a standstill and spinning back up, triggered by a control, a held MIDI note or the host transport stopping; stop time 20 ms to 4 s, start time 0 to 4 s, a curve control, a reading of the tape speed. Bit-transparent when idle, and no latency. A change of mind mid-slowdown is smooth. |
| JigVoc | Built. A vocal strip in signal order: rumble filter, plosive guard, gate, de-esser (Band or Wide, with Listen), leveller, a four-band voice EQ (mud, warmth, presence, air) and an antialiased saturation, each with its own switch and exactly transparent when off. No latency. A `jig:ui` strip editor shows the stages in signal order with what each is doing, over the response of the filters with handles; a Node test holds the curve to the module. |
| JigTune | Built. Pitch correction to a key and scale (chromatic, six scales, blues) or to held MIDI notes: speed 0 to 400 ms, humanise, amount, three tracking ranges, an aligned mix, Live (480 frames at 48 kHz) or Preserve (formant-preserving phase vocoder, 2047 frames). The pitch heard also goes out as MIDI (the first effect with MIDI out, `midiOut: true`). Its editor draws the heard and corrected pitch over ten seconds. |
| JigBass | Built. Bass harmonics (odd to even by Character, driven 0 to 24 dB) made from the low band through a 4x oversampled shaper, with a sub-octave and a Mono below filter (sixth order); an LR4 split at 40 to 250 Hz, aligned mix, 37 frames of latency. Aliasing 81 dB down. |
| JigSpect | Built. A bit-transparent spectrum analyser: 128 log-spaced bands for the main signal and for the sidechain, four FFT sizes (2048 to 16384), averaging, slope about 1 kHz, three ranges, a channel choice (sum, left, right, mid, side) and peak hold; an editor draws it with a text reading of frequency, note and level that follows the pointer and the keyboard. Raises MAX_READINGS to 256. |
| JigTuner | Built. A chromatic tuner: nearest note, cents (to half a cent from E1 to C7), Hz and confidence from two YIN detectors and a full-rate refiner; needle or strobe display with text for everything, a polite announcement when the note changes, a tick for in tune; Mute; Reference 415 to 466 Hz; a Low range down to 23 Hz. Bit-transparent, no latency. Adds `pitch::Refiner` and `Yin::init_for`. |
| JigIR | Built. A zero-latency convolution reverb: the first 256 samples of the response convolved directly, the rest by partitioned FFT. Four built-in responses (small room, medium room, hall, plate) and a loadable WAV (mono, stereo or true stereo, PCM or float, up to 4 s), with pre-delay, decay, stretch and mix; a rebuild is cross-faded; a bad file is refused and the old response plays on. An editor shows the response's loudness over time. Adds `wav::Wav`. |
| JigDenoise | Built. STFT noise reduction (2048, hop 512) with a learned profile (saved with the project; the first plugin to use `state: true`) or an adaptive minimum-statistics tracker, a Wiener gain with a Threshold and Reduction floor, smoothing over time and frequency, and a Residual monitor. One gain serves both channels. An editor shows the spectrum, noise and reduction. |
| JigSynth | Built. A 16-voice subtractive synthesiser: two band-limited oscillators (polyBLEP), sub and noise, up to four unison copies, a ladder or state variable filter, two ADSRs, two LFOs (free or synced), a four-slot mod matrix, glide, pedal, pitch bend, MPE. Adds `osc`, `envelope` and `voice` to the shared crate. A `jig:ui` editor lays out all 49 settings, with the waves, the filter response and draggable envelopes. |
| JigDrum | Built. A synthesised General MIDI drum kit (notes 35 to 81, 47 drums): kick, snare, hats with choke, toms, cymbals, clap, rim and the hand percussion, in five kits, with per-group tune, decay, tone and level, a room and drive. Eight stereo outputs: the kit, and each of the seven groups alone. A pad editor plays each drum and sets its own tune, decay, tone, level and pan, saved with the project. |
| JigPerc | Built. Modal synthesis of struck bars, plates, membranes and bells in wood, metal, glass and skin: 16 modes a voice, strike position, mallet hardness, a resonator tube, inharmonicity, aftertouch damping. Adds `modal::Modal` to the shared crate. |
| JigString | Built. Waveguide strings: plucked, bowed (friction between two delay lines) or hammered, tuned exactly from the loop's phase delays, with stiffness, pluck position, brightness, damping and five modal bodies. Adds `waveguide` to the shared crate. |
| JigWind | Built. Waveguide wind instruments: clarinet and saxophone (a reed table on a cylindrical bore), trumpet (a driven lip on a bore one period long) and flute (an air jet), tuned from the loop's phase delays with a trim loop, breath from velocity, CC 2, the mod wheel or pressure, vibrato, mono legato. The saxophone's bore is not conical yet. |
| JigKeys | Built. A tonewheel organ (nine drawbars in tonewheel tuning, percussion, scanner vibrato and chorus, key click) and three electric pianos (tine, reed, felt: modal voices through a pickup bend, tremolo, damper and pedal), with an ADAA amp overdrive and a rotary speaker with horn and drum inertia. Generated panel. |
| JigSampler | Built. Plays up to eight WAVs across the keyboard, each over the notes nearest its root (cubic Hermite, exact at the root), with forward and ping-pong loops snapped to zero crossings and cross-faded, or chops it by transients or grid onto keys from C3. An editor with the waveform, draggable play and loop points, the slices and the sample map. |
| JigChop | Built. Cuts a drum break into slices, names them as kicks, snares, ghosts and hats, and re-orders them on the song's sixteenths: by style (Backbeat, Density, Shuffle, Stutter, Gaps, Reverse, fills), each choice a pure function of seed and place, or from a pattern written as text. Changes wait for the bar line. An editor with a moving marker, what is coming, and slices that can be moved, split, joined and named, saved with the project. Adds `slice` to the shared crate, which JigSampler uses too. |
| JigGM | Built. All 128 General MIDI programs on 16 channels and the drum kit on channel 10: plays an SF2 SoundFont read in place (zones, envelopes, filter, loops, tuning, pan), with a built-in synthesised sound for each of the 128 programs and each drum key when there is no bank. GM controllers, reverb and chorus sends. |
| JigBeatGen | Built. Seven styles of drum pattern as MIDI on the song's sixteenth grid, each choice a pure function of seed, bar and step so loops, jumps and offline renders agree: Density, Variation, fills with a crash, Swing, Humanise and a saved Reroll. A grid editor shows the bar as played and locks or forbids any hit, saved with the project. |
| JigArp | Built. Held notes played one by one on the song's grid: Up, Down, Up-down, Down-up, Order played, seeded Random and Chord over 1 to 4 octaves, Gate to 200%, Swing, Latch, As-played or fixed velocity, and a 16-step cycle of rests with a step-grid editor; it runs on its own at the last tempo while the transport is stopped. |
| JigBassGen | Built. A bassline on the song's sixteenth grid following the chord held on MIDI in or a progression of the key: six styles (Root, Octaves, Walking, Funk, Acid with slides, Arpeggio), Density, Octave, Gate, Swing, seeded and rerollable, every note a root, chord tone or scale note. |
| JigMelGen | Built. A melody in phrases on the song's sixteenth grid: a motif of rhythm and contour that returns and is sequenced (Repetition), steps and leaps in the scale and range, strong beats pulled to chord tones, a cadence on the tonic, third or fifth at each phrase end; five phrase contours, and phrases in call and answer pairs; seeded and rerollable. |
| JigChordGen | Built. Chord progressions in a key (a four-chord phrase from a weighted graph of common moves, tonic at its start and end at Adventure 0%) or chords of the key on the key you hold, as triads, sevenths or ninths, voiced Close, Open or Drop 2 with the notes moving least; Held, Quarters, Eighths or Stabs. With Incoming roots on, a key held as a chord begins sets that chord of the progression. |
| JigPMix | Built. A part that drops in and out by chance in time with the song: probability, a beat, bar, 2 or 4 bar unit, Hold, a linear Fade from the unit edge, and a Group and Rank for ordered dropouts when probability, timing, seed and rerolls match. Bit-transparent at 100%; seeded and rerollable. |

The shared crate `crates/jig-dsp/` has smoothing, gain conversion, DC blocking, a crossfading
delay line, an f64 biquad, K-weighting (matching BS.1770-4's 48 kHz coefficients), a
fixed-memory loudness meter, a 4x true-peak detector, 2x, 4x and 8x half-band oversampling, an
ADAA clipper, a lookahead gain path, dither, RBJ biquad designs, an LR4 crossover of up to
four bands, a compressor gain computer with a lower stage and a smooth decoupled gain
smoother, matched analogue-response EQ sections (after Vicanek), a radix-2 FFT, uniformly
partitioned FFT convolution with kernel crossfading, a display spectrum, and the `Plugin`
trait with `export_plugin!`, which every module is written against. The crate also provides an SVF and a voice allocator. Second-order ADAA remains planned.

`npm run validate` also runs Jiggy's `bin/check-realtime.js` on each processor.

## References

- `~/github/jiggy/plugins/`: worked Jigs, by role.
- `~/github/downspout/plugins/`: DSP reference implementations, named per entry below.
- `~/github/easyeffects-presets` (see Decisions).

## Core

### JigEQ : Parametric EQ

Stereo parametric EQ for tracks and buses.

- Eight bands: bell, low/high shelf, low/high cut (6 to 48 dB/oct), notch, band pass.
- Stereo, Left/Right and Mid/Side modes, per-band channel assignment.
- Zero-latency (matched analogue-response, no cramping near Nyquist) and linear-phase modes;
  linear-phase reports its latency.
- Optional dynamic mode per band, keyed internally or from the sidechain.
- `jig:ui`: draggable curve over a live spectrum.
- Existing: `octet`, `parameq`, `jigeqa`/`b`/`c` in Jiggy. JigEQ adds Nyquist-correct
  response, linear phase and dynamic bands.
- Reference: `~/github/downspout/plugins/octet`.

### JigTilt : Tilt and Tone

One-knob tonal balance for the master bus: pivot frequency and tilt angle, linked stereo,
plus optional low and high cuts. Small enough to be the bus EQ when JigEQ is too much.

- Reference: `~/github/downspout/plugins/tilt`.

### JigComp : Multi-band Compressor/Expander

- One to four bands with Linkwitz-Riley crossovers that sum flat.
- Per band: threshold, ratio, knee, attack, release, makeup, and upward compression or
  expansion below a second threshold.
- Sidechain input with detector high-pass and low-pass, adjustable lookahead, stereo link amount, Mid/Side mode.
- Single-band use is the general-purpose track compressor; do not build a separate one.
- `jig:ui`: per-band gain-reduction meters and transfer curve.
- Existing: `dynamix` (single band).
- Reference: `~/github/downspout/plugins/trio`.

### JigGlue : Master Bus Glue Compressor

Stereo-linked VCA-style bus compressor: fixed ratios (2, 4, 10), stepped attack and release
with auto release, sidechain high-pass, mix, and a gain-reduction meter.

- Reference: `~/github/downspout/plugins/glue`.

### JigLimit : Limiter/Clipper

- Lookahead brickwall limiter with true-peak ceiling (oversampled detection).
- Soft and hard clipper stage before the limiter, with oversampling.
- Release shaping, stereo link, output ceiling, dither on output (TPDF, optional noise
  shaping) for 16 and 24-bit delivery.
- Meters: gain reduction, true peak, short-term loudness.
- Existing: the limiter and clipper stages of `dynamix`.
- Reference: `~/github/downspout/plugins/guardian`.

### JigTrans : Transient Shaper

Attack and sustain gain independent of level, with sensitivity, a detection high-pass,
output clipper, and mix.

- Reference: `~/github/downspout/plugins/spliff`.

### JigGate : Gate/Expander

- Linked stereo gate and downward expander: threshold, hysteresis, range, attack, hold,
  release, lookahead.
- Sidechain input with key filter and key listen.
- Spectral noise reduction is a different algorithm and is its own plugin (JigDenoise).
- Reference: `~/github/downspout/plugins/gate`. The gate stage of `silken` is a second
  reference.

### JigDenoise : Noise Reducer

Spectral noise reduction: learn a noise profile from a selection or continuously, then
reduce with amount, smoothing and a residual listen. Reports its FFT latency.

- Reference: none in downspout. Research spectral subtraction and Wiener-style gain with
  temporal smoothing to avoid musical noise.

### JigDuck : Sidechain Ducker

Keyed volume ducking with a drawn or preset envelope, triggered by the sidechain or by MIDI
notes, synced to the host transport. The pumping-bass effect without a compressor.

- Reference: the ducker in `~/github/downspout/plugins/bassops`.

### JigStereo : Stereo Enhancer

- Width (Mid/Side), bass mono below a set frequency, balance, rotation.
- Haas and all-pass decorrelation for widening mono sources.
- Correlation meter; warns when mono compatibility drops.
- Reference: `~/github/downspout/plugins/splay` (matrix), `~/github/downspout/plugins/spense`
  (all-pass dispersion).

### JigUtil : Utility

Gain (-48 to +24 dB), pan with selectable law (balance, constant power, linear), width from
mono to 200%, polarity per input channel, channel swap, DC filter, and an alignment delay of
up to 50 ms. The plugin people put on every track: zero latency and bit-transparent at
default. All the linear stages collapse into one smoothed 2x2 matrix, so every control is
click-free, polarity and swap included. Mono is width at 0% rather than a separate switch.
The delay is a deliberate offset and is not reported as latency.

- Existing: `jsfx-gain-trim`, `lookahead`.

## Effects

### JigDelay : Delay Unit

- Stereo and ping-pong, tempo-synced or free, independent left and right times.
- Feedback path with filters, saturation (oversampled) and modulation, for tape and analogue
  colour.
- Ducking from the input, freeze, and click-free time changes.
- Reference: `~/github/downspout/plugins/loopdelay`.

### JigVerb : Reverb

Algorithmic stereo reverb: pre-delay, size, decay, damping, early/late balance,
modulation, freeze, and room, hall and plate characters.

- Existing: `cascade` (plate).
- Reference: `~/github/downspout/plugins/heavyverb`, `~/github/downspout/plugins/lightverb`.

### JigIR : Convolution

Convolution with an impulse response: room, hall, cabinet or creative. Partitioned
convolution with zero added latency for the first partition, stereo and true-stereo IRs,
pre-delay, decay trim, stretch, and IRs loaded as files.

- Existing: the IR stage of `ferrite`.
- Reference: `~/github/downspout/plugins/nam` (the IR loader).

### JigMod : Chorus/Flanger/Phaser

Previously "JigSpace", renamed because "space" suggests reverb.

- Chorus, flanger and phaser modes with tempo sync, stereo spread and feedback.
- Tremolo and auto-pan modes from the same LFO.
- Reference: `~/github/downspout/plugins/chorale`, `~/github/downspout/plugins/infra`
  (beat-locked tremolo).

### JigDistort : Saturation/Overdrive/Distortion

- Modes: tape, tube, soft clip, overdrive, fuzz, wavefold, bitcrush.
- Pre and post filters, tone, drive, mix, auto-gain so drive is heard as character, not
  level.
- Oversampling and ADAA are required, not optional, for this plugin to be credible.
- Reference: `~/github/downspout/plugins/damiano`, `~/github/downspout/plugins/skream`
  (ADAA2 feedback), `~/github/downspout/plugins/chipper` (bitcrush).

### JigFilter : Filter

Resonant multimode filter: ladder and SVF models, low/high/band/notch, drive, envelope
follower and LFO modulation, tempo sync. Covers auto-wah.

- Existing: `squelch`.
- Reference: `~/github/downspout/plugins/ladder`, `~/github/downspout/plugins/zmorph`,
  `~/github/downspout/plugins/helterskelter`.

### JigSkream : Growl and Scream Filter

A dubstep growl for a bass: a screaming, saturated feedback filter, then a mouth that moves
between vowels in time. With Growl at 0 it is the filter alone. Added 2026-12-24.

- Reference: `~/github/downspout/plugins/skream`, whose filter follows Cure Audio's Scream.

### JigPitch : Pitch Shifter

Formant-preserving pitch shift in semitones and cents, with a low-latency mode for live use
and a quality mode with reported latency. Also the engine behind JigHarmony and JigTune.

- Existing: `keyframe`, `quefrency`.
- Reference: `~/github/downspout/plugins/keyframe`, `~/github/downspout/plugins/quefrency`.

### JigHarmony : Harmonizer

Adds up to four pitch-shifted voices to a monophonic input: fixed intervals, or diatonic
intervals in a chosen key and scale, or voices driven by held MIDI notes. Per-voice level,
pan and delay. Built on JigPitch.

### JigTapeStop : Tape Stop

Tape stops and starts, pitch and time together, triggered by parameter, MIDI note or
transport stop, with a curve for the slowdown.

- Reference: `~/github/downspout/plugins/spindown`.

## Vocal

The original JigVoc combined three unrelated processors. Split:

### JigVoc : Vocal Strip

Vocal chain in signal order: rumble filter, plosive guard, gate, de-esser, leveller, voice
EQ, saturation, air. Each stage can be bypassed. The de-esser is also useful alone and its
stage exposes a listen mode.

- Reference: `~/github/downspout/plugins/silken`.

### JigTune : Pitch Correction

Tracks a monophonic voice and corrects it toward a key and scale, or toward held MIDI
notes, with speed, humanise and formant preservation. Emits the detected pitch as MIDI for
other plugins.

- Reference: `~/github/downspout/plugins/qune`.

## Bass

### JigBass : Bass Enhancer

Psychoacoustic bass: generates harmonics from the low band so bass reads on small speakers,
plus a sub-harmonic generator and a mono-below crossover.

- Reference: the harmonic synthesis in `~/github/downspout/plugins/bassops`.

## Metering

Meters pass audio untouched and are bit-transparent.

### JigMeter : Peak/LUFS/Phase

- Sample peak and true peak, RMS.
- Momentary, short-term and integrated loudness, loudness range (EBU R128 / BS.1770-4),
  with targets for streaming platforms.
- Correlation and goniometer.
- Reference: `~/github/downspout/plugins/scope` (levels).

### JigSpect : Spectrum Analyser

FFT spectrum with selectable resolution, averaging, slope compensation, peak hold, and a
sidechain overlay for comparing two signals. Shares its display component with JigEQ.

- Reference: `~/github/downspout/plugins/scope`, `~/github/downspout/plugins/oracle`.

### JigTuner : Tuner

Chromatic tuner with reference pitch, cents display and strobe mode. Silent output option for
tuning on stage.

## Instruments

### JigGM : General MIDI Instruments

All 128 GM programs and the channel 10 percussion map, from a SoundFont (SF2) or SFZ bank.
See Decisions on the bank.

- Existing: `mop` (OPL3 FM GM).
- Reference: `~/github/downspout/plugins/fontana` (SF2/SF3 player).

### JigDrum : Drum Kit

Synthesised drum kit on the GM drum map, with per-voice tune, decay, level, pan and
outputs, plus kit-wide room and drive.

- Existing: `drumkit`.
- Reference: `~/github/downspout/plugins/thumper`, `~/github/downspout/plugins/snatch`,
  `~/github/downspout/plugins/tops`, `~/github/downspout/plugins/clatter`.

### JigSynth : Subtractive Synth

Polyphonic subtractive synth: two band-limited oscillators plus sub and noise, ladder and
SVF filters, two ADSRs, two LFOs, a modulation matrix, unison and glide, MPE.

- Existing: `pulse` (minimal).
- Reference: `~/github/downspout/plugins/floozy`, `~/github/downspout/plugins/strata`
  (wavetable).

### JigSampler : Sampler/Chopper

Multi-zone sampler with loop points snapped to zero crossings and crossfade loops; a chop
mode slices a loop by transient or grid onto keys, for drum-loop chopping.

- Reference: `~/github/downspout/plugins/campione`, `~/github/downspout/plugins/mosaic`.

### JigChop : Beat Chopper

Re-orders a drum break in time with the song, by a style made of ordinary controls, so that a person, an envelope or an agent
in the host can steer it as it plays, with live markers for where it is and what comes next.

- Reference: `~/github/downspout/plugins/campione`.

### JigPerc : Physical Modelling Percussion Synth

Modal and membrane models: mallets, bars, plates, membranes, with strike position and
material.

- Existing: `moka` (modal).

### JigWind : Physical Modelling Wind Instrument Synth

Reed, lip-reed and flute models, with breath and expression from MIDI CC and MPE.

- Reference: `~/github/downspout/plugins/bore`.

### JigString : Physical Modelling String Synth

Plucked, bowed and hammered waveguide strings with body resonance.

- Existing: `monochord`.

### JigKeys : Organ and Electric Piano

Tonewheel organ with drawbars, percussion, vibrato/chorus and rotary speaker; electric piano
models alongside.

- Reference: `~/github/downspout/plugins/wheelhouse`, `~/github/downspout/plugins/whirligig`
  (rotary).

## Generators/Composition Aids

All generators are transport-synced, and seeded so that a saved project replays identically.

### JigBeatGen : MIDI Rhythm Generator

- Existing: `drumgen`.
- Reference: `~/github/downspout/plugins/drumgen`, `~/github/downspout/plugins/polymeter`
  (Euclidean).

### JigBassGen : MIDI Bassline Generator

- Existing: `bassgen`, `ground`.

### JigMelGen : MIDI Melody Line Generator

- Existing: `melgen`, `markov`, `sprout`, `counterpointer`.

### JigChordGen : MIDI Chord Generator

Previously described as "MIDI Harmonizer", which collides with JigHarmony. Generates chord
progressions and voicings in a key, or voices incoming notes into chords.

- Existing: `cadence`.
- Reference: `~/github/downspout/plugins/harmonic-atlas`.

### JigArp : Arpeggiator

Up, down, up-down, order played, random and chord modes, rate synced to transport, gate,
octave range, swing and latch.

- Reference: `~/github/downspout/plugins/arpgen`.

### JigPMix : Probabilistic Mixer

Mixes several inputs with per-channel probability that each is heard per bar or beat,
seeded and transport-synced, for generative arrangement.

- Existing: `dice` (MIDI probability gate).
- Reference: `~/github/downspout/plugins/p-mix`, `~/github/downspout/plugins/m-mix`.

## Deferred

Useful, but not essential for a first release:

- Granular delay: `~/github/downspout/plugins/grist`, `~/github/downspout/plugins/beards`.
- Vocoder: `~/github/downspout/plugins/voxmod`, `~/github/downspout/plugins/sinevox`.
- Transient remover (clicks, mouth noise, harsh sticks), banded: the Cut and Boost modes of
  `~/github/downspout/plugins/spliff`. JigTrans covers its Designer mode.
- Euclidean and cellular-automaton rhythm generator: `~/github/downspout/plugins/polymeter`.
  JigBeatGen covers styled patterns.
- MIDI utilities (filter, transpose, velocity curve, channel split): Jiggy's `midifilter`
  already covers most of this.
