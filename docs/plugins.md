# Jig Essentials Plugins

A set of commonly needed DAW plugins in the Jig format. Each `###` heading below is one
plugin; the heading name is its stable identifier and directory name (`plugins/<name>/`,
lowercased).

Every plugin not yet built has a folder holding only its `design.md`: the controls, signal
flow, blocks, tests and open questions, written to become its manual. Build one by following
`docs/building-plugins.md`.

## Principles

- DSP is implemented in Rust compiled to WebAssembly. `cascade`, `drumkit` and `dynamix` in
  `~/github/jigdaw/plugins/` are the Rust worked examples to copy.
- Priorities, in order: audio quality, then UI/UX, then performance.
- Essentials are production tools, not demonstrations. Where JigDAW already ships a plugin in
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
- ADAA (first and second order) for memoryless nonlinearities: tanh, hard clip, fold.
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
the new latency so the host can compensate (see `lookahead` in JigDAW).

### Latency

Lookahead dynamics, linear-phase filtering and FFT processing introduce latency. It is
reported, never hidden, and a zero-latency mode is offered where the algorithm allows one.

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
- Offline integration tests using JigDAW's shared tools: `npm run validate` on the profile
  and `npm run check-plugin` rendering sound.
- Measured specifications where they apply: frequency response, THD, aliasing at 10 kHz
  input, gain-reduction curve, latency. These are checked against tolerances, not eyeballed.

### CI and documentation

GitHub Actions builds and tests every plugin when a version tag is pushed. Documentation is
written alongside each plugin in markdown and published to GitHub Pages by a CI action. Each
plugin's page covers purpose, controls, I/O, latency and a signal-flow diagram.

## Decisions

Taken as defaults on 2026-12-14; revisit any of them by editing this section.

- **IRIs.** Plugins are published under `https://strandz.it/jig-essentials/plugins/<name>/`,
  alongside JigDAW's own `https://strandz.it/jigdaw/plugins/`.
- **Licence.** MIT, matching `LICENSE`. Ports of downspout code keep the licence of what
  they port, recorded in their `profile.json`.
- **Overlap with JigDAW.** The JigDAW plugins stay as worked examples of the format; the
  essentials are the user-facing set and are built to production quality. An essential does
  not depend on a JigDAW plugin at run time.
- **easyeffects-presets.** Not on this machine and not needed to start. Its value is preset
  chains for voice and music cleanup; JigVoc and JigDenoise are where it applies, and it is
  revisited when those are built.
- **JigGM bank.** Deferred until JigGM is started. The constraint is that the bank must be
  redistributable with the plugin; a CC0 or MIT-compatible SF2 is required, not merely a
  free-to-use one.
- **Build order.** Simplest first, so the shared crate grows under real use: JigUtil, then
  JigMeter (shares nothing nonlinear but needs the K-weighting and true-peak code JigLimit
  will reuse), then JigEQ, JigComp, JigLimit, and onward through Core.

## Status

| Plugin | State |
|---|---|
| JigUtil | Built. Profile validates, renders in `check-plugin`, 17 Rust and 4 Node tests. |
| JigMeter | Built, without the goniometer. Sample and true peak, RMS, momentary, short-term and integrated loudness, loudness range, correlation, four targets, in a `jig:ui` editor. Integrated loudness meets EBU Tech 3341 cases 1 to 4 to 0.1 LU; range meets Tech 3342 cases 1 and 2 to 1 LU. The goniometer needs sample data streamed to the editor, which no snapshot carries yet. |
| JigLimit | Built. Lookahead true-peak limiter (1 to 10 ms), soft or hard ADAA clipper at 1x, 2x or 4x, stereo link, TPDF dither with optional noise shaping for 16 and 24-bit, and a meters-only `jig:ui` (gain reduction, input, output true peak, momentary and short-term loudness). Holds noise driven 24 dB into a -6 dBTP ceiling to within 0.05 dB. Latency is padded to the clipper's worst case, so only Lookahead changes it: 140 frames at 48 kHz by default. Not yet: release shaping beyond a single time constant (no auto-release), and a gain-reduction history display. |
| JigEQ | Built. Eight bands (bell, shelves, cuts of 6 to 48 dB/oct, notch, band pass) of matched sections that follow the analogue curves to 20 kHz: bells and shelves within 1 dB, low cuts within 0.5 dB at any depth. Stereo, Left/Right or Mid/Side with per-band channel, a dynamic range per bell or shelf keyed from its own range of the input or the sidechain, and a linear-phase mode (2176 frames of latency, reported on change). A `jig:ui` editor draws the curve over a live spectrum, with draggable, keyboard-operable band handles; a Node test holds the drawn curve to what the module plays. Not yet: dynamic bands in linear phase, and an accurate linear-phase low cut below about 40 Hz (its 4096-tap kernel is too short). |
| JigComp | Built. One to four bands on allpass-compensated LR4 crossovers that sum flat to 0.02 dB; per band threshold, ratio, knee, attack, release, makeup, and a lower stage that expands or compresses upwards; sidechain keying (split by its own crossover), stereo link, Mid/Side, and a mix whose dry path is the unprocessed band sum, so parallel compression stays in phase. A display-only `jig:ui` draws each band's transfer curve with its live level, and its gain. Ports are written once in `plugin.js` and generated into the profile, the processor, the module and the editor. Not yet: lookahead, and a sidechain filter. |
| All others | Designed: `plugins/<name>/design.md`, with open questions decided provisionally (2026-12-20). Nothing built. |

The shared crate `crates/jig-dsp/` has smoothing, gain conversion, DC blocking, a crossfading
delay line, an f64 biquad, K-weighting (matching BS.1770-4's 48 kHz coefficients), a
fixed-memory loudness meter, a 4x true-peak detector, 2x and 4x half-band oversampling, an
ADAA clipper, a lookahead gain path, dither, RBJ biquad designs, an LR4 crossover of up to
four bands, a compressor gain computer with a lower stage and a smooth decoupled gain
smoother, matched analogue-response EQ sections (after Vicanek), a radix-2 FFT, uniformly
partitioned FFT convolution with kernel crossfading, a display spectrum, and the `Plugin`
trait with `export_plugin!`, which every module is written against. Still to write: the SVF, 8x oversampling, second-order ADAA and fold, and
the voice allocator.

`npm run validate` also runs JigDAW's `bin/check-realtime.js` on each processor.

## References

- `~/github/jigdaw/plugins/`: worked Jigs, by role.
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
- Existing: `octet`, `parameq`, `jigeqa`/`b`/`c` in JigDAW. JigEQ adds Nyquist-correct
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
- Sidechain input, stereo link amount, Mid/Side mode.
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
- Looper: `~/github/downspout/plugins/loopdelay`.
- Transient remover (clicks, mouth noise, harsh sticks), banded: the Cut and Boost modes of
  `~/github/downspout/plugins/spliff`. JigTrans covers its Designer mode.
- Euclidean and cellular-automaton rhythm generator: `~/github/downspout/plugins/polymeter`.
  JigBeatGen covers styled patterns.
- MIDI utilities (filter, transpose, velocity curve, channel split): JigDAW's `midifilter`
  already covers most of this.
