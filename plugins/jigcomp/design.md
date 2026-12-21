# JigComp: Four-band Compressor

> **Status: built (2026-12-21).** Everything above "Building notes" is the manual.

## What it is for

A compressor that can be one full-range band or up to four, split by crossovers that sum flat.
Each band compresses above its threshold and, below a second threshold, can expand or lift quiet
passages. It can be keyed from its own input or a sidechain, in Left/Right or Mid/Side, and
linked across the channels to keep the stereo image.

## Quick start

1. Leave **Bands** at 1 for an ordinary compressor. Raise it when different parts of the
   spectrum need different treatment.
2. Set **Threshold** and **Ratio** for band 1; **Knee** at 6 dB is a gentle start, 0 is hard.
3. Use **Below** to expand or lift quiet passages; leave it Off until needed.
4. Match the level with each band's **Makeup**, then the global **Output**. Watch the gain
   figures in the editor rather than guessing.

## Controls

The shared **Link**, **Stereo mode**, **Mix** and **Output** ports are global. Each band has the
same run of ports, grouped Band 1 to Band 4.

| Global control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Bands | `bands` | 1, 2, 3, 4 | 1 | How many bands the crossovers make |
| Crossover low / mid / high | `crossover_low` etc. | 20–2000, 200–8000, 1000–18000 Hz | 200 / 1000 / 5000 | Where the bands divide. Kept in order with a gap |
| Lookahead | `lookahead` | 0–10 ms | 0 ms | Gives gain reduction time to start before a transient reaches the output |
| Key high-pass | `key_hpf` | Off, 60, 120, 240, 480 Hz | Off | Reduces the influence of bass on compression |
| Key low-pass | `key_lpf` | Off, 8, 4, 2, 1 kHz | Off | Reduces the influence of treble on compression |
| Link | `link` | 0–100% | 100 | How far the channels share one gain |
| Stereo mode | `stereo_mode` | L/R or M/S | L/R | Compress sides or centre separately in M/S |
| Mix | `mix` | 0–100% | 100 | Blend with the uncompressed signal, in phase |

| Band control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Threshold | `b<n>_threshold` | −60 to 0 dB | −18 dB | Level above which the band compresses |
| Ratio | `b<n>_ratio` | 1 to 20 | 4 | 4 dB over becomes 1 dB over. 1 is off |
| Knee | `b<n>_knee` | 0 to 24 dB | 6 dB | Width of the bend around the threshold |
| Attack | `b<n>_attack` | 0.1–200 ms | 10 ms | How fast gain falls when the level rises |
| Release | `b<n>_release` | 5–2000 ms | 150 ms | How fast gain recovers |
| Makeup | `b<n>_makeup` | −12 to +24 dB | 0 dB | Gain after compression |
| Below | `b<n>_lower_mode` | Off, Expand, Upward compress | Off | What happens under the lower threshold |
| Lower threshold | `b<n>_lower_threshold` | −80 to 0 dB | −50 dB | Level under which the lower stage acts |
| Lower ratio | `b<n>_lower_ratio` | 1 to 8 | 2 | Strength of the lower stage. Lifts cap at 24 dB, cuts at 80 dB |

An external key on inputs 3 and 4 replaces the main input as the detector. With no key
connected, each band listens to its own frequency range. Both key filters are 12 dB/oct
Butterworth sections and affect the selected detector source only.

## Inputs, outputs and latency

- Stereo in, stereo out, with an optional stereo key.
- Lookahead defaults to zero latency. At 48 kHz, 10 ms adds 480 frames. The delay taps
  crossfade over 5 ms during playback and report the new latency when the fade ends.
- At unity with one band and zero lookahead, the output matches the input bit for bit.
  At multiple bands the compensated crossover preserves magnitude and changes phase.

## How it works

```
main → lookahead delay → crossover → per-band gain → wet sum → Mix
                               └───────────────────→ dry sum → Mix
key  → key filters ────→ crossover → level → curve → smooth → per-band gain
```

The Link step pulls the two channels' gains together. In Mid/Side it links the Mid and Side
components. The static curve is soft-kneed and its lower stage is capped, matching
`jig_dsp::GainComputer`. Crossover frequencies glide over about 30 ms, held at least 25% apart.
Mix uses the band sum taken before gain, so a parallel blend is in phase with the compressed
sound.

## Editor

Four small transfer curves, one per active band: input dB across, output dB up, the unity line,
and a dot at the band's live level. Under each are the gain movement in the last interval and
the level. A text equivalent in each curve's title says its threshold, ratio, knee and lower
stage. The bars are decoration; every figure is text. All controls remain in the generated
panel (contract section 9.2).

`ui/curves.js` holds the static curve; a Node test checks its caps against `dynamics.rs` and the
plugin test checks the module against its curve.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Flat-summing LR4 crossover | `jig_dsp::Crossover` | exists |
| Static curve, lower stage | `jig_dsp::GainComputer`, `Lower` | exists |
| Gain smoothing, link, mix, output, stereo | `jig_dsp` stages | exist |
| Key high-pass and low-pass | `jig_dsp::KeyFilter` | exists |
| Lookahead tap changes | `jig_dsp::CrossfadeDelay` | exists |
| Curve drawing | `ui/curves.js` | exists, inlined into the editor |

### Tests and specifications

`plugins/jigcomp/src/tests.rs` and `tests/jigcomp.test.js` verify bit transparency in single-band
unity and a response within 0.02 dB in multiband unity at the measured frequencies. They also
check each band's range, external keying, Mid/Side, the static gain curve and lower stage,
stereo link, makeup, mix, stability and the editor's use of module readings. The lookahead
tests measure wet and dry alignment and when the latency message is posted. The key filter
tests measure bass and treble rejection with both key sources.
