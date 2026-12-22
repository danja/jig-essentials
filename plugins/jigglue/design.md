# JigGlue: Bus Compressor

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.

## What it is for

The compressor you put across a mix or a drum bus to make the parts sit together. It is
stereo-linked and VCA-style: the louder channel sets the gain for both, so the image never
moves. Its stepped controls are quick to set by ear, and Auto release follows the music. For
detailed or multi-band work, use JigComp.

## Quick start

1. Start at **Ratio** 2, **Attack** 10 ms and **Release** Auto.
2. Lower **Threshold** until the meter shows 1 to 3 dB of reduction on the loudest parts.
3. Raise **Makeup** to match the level with the plugin bypassed.
4. For a punchier bus, lengthen Attack to 30 ms so the transients pass first. For parallel
   compression, lower **Mix**.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Threshold | `threshold` | −40 to 0 dB | −10 dB | Level above which it compresses |
| Ratio | `ratio` | 2, 4, 10 | 2 | Fixed ratios, as on the classic bus compressors |
| Attack | `attack` | 0.1, 0.3, 1, 3, 10, 30 ms | 10 ms | Stepped |
| Release | `release` | 0.1, 0.3, 0.6, 1.2 s, Auto | Auto | Auto is fast after a transient and slow under sustained compression |
| Key high-pass | `key_hpf` | Off, 60, 90, 120, 150 Hz | Off | Filters the detector only, so bass does not pump the mix |
| Makeup | `makeup` | 0 to 20 dB | 0 dB | |
| Mix | `mix` | 0 to 100% | 100% | Shared Mix stage. The dry path is aligned |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

The knee is soft and fixed at 6 dB. There is no Range control: at these ratios and thresholds,
the reduction a bus compressor needs is small.

## Inputs, outputs and latency

- Stereo in, stereo out, and a stereo sidechain. With a key connected it drives the
  detector; otherwise the main input does.
- No latency.

## How it works

```
key (main or sidechain) → key high-pass → peak detector, linked (max of L, R)
  → gain computer (soft knee) → attack/release, or auto release → gain
in L/R ─────────────────────────────────────────────── × gain × makeup → mix → output → out
```

Auto release runs two release time constants, 40 ms and 800 ms, and moves between them by how
long the compression has lasted. This is the program-dependent behaviour of the classic bus
compressors.

## Editor

Meters and a gain-reduction history: gain reduction (down to 20 dB) with a text value, input
and output peaks, and a scrolling curve of the last 24 snapshot reductions (about 2.4 seconds
at 10 Hz), with the deepest reduction in the window written as text. Every control is a port,
drawn by the host's panel.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Key, Mix, Output, Peak | `stage` | exist |
| Key high-pass | `stage::KeyHighPass` | built here; a 12 dB/oct Butterworth on the key only |
| Peak detector | none | the level of the louder channel's sample, in dB, is the whole detector: the smoothing is on the gain (`GainSmoother`'s hold), as in JigComp. A shared `detector` block waits for a plugin that needs more than that |
| Gain computer | `dynamics::GainComputer` | exists |
| Auto release | `dynamics::AutoRelease` | built here; JigLimit can reuse it |
| Gain smoother | `dynamics::GainSmoother` | exists |

The stepped controls are `scalePoints` whose values are indices. The module maps each index to
its time, and a Node test holds those tables to the labels.

Auto release runs a fast (40 ms) and a slow (800 ms) release smoother in parallel, with the
same attack, and blends from one to the other as the level keeps asking for reduction (500 ms
to reach the slow one, then remembered for 1.5 s, so the blend does not fall back the moment
compression stops). Both always run, so there is no step. Choosing Auto or a stepped release
glides over 20 ms.

### Tests and specifications

All pass, in `plugins/jigglue/src/tests.rs`, `crates/jig-dsp/src/dynamics.rs` (AutoRelease) and
`tests/jigglue.test.js`. As written:

- At threshold 0 dB, with Mix and Makeup at defaults, the output is transparent within 0.01 dB.
- The static curve, measured with steady sines from −60 to 0 dB, follows the soft-knee ratio
  within 0.25 dB.
- Attack and release times measured by step response match their settings within 10%.
- Auto release: a single transient recovers in under 100 ms, while a sustained tone held
  2 s above threshold recovers more slowly than 400 ms.
- Linked: a signal in the left channel only reduces both channels equally.
- The key high-pass at 150 Hz cuts the reduction from a 40 Hz sine by at least 12 dB.
- Mix 0 is bit-identical to the input (once the 20 ms glide has finished, about a quarter of a
  second).
- A connected sidechain drives the gain in place of the input; makeup is added after compression.
- Changing the release between Auto and the steps produces no step beyond the signal's own.
- A non-finite input is silence, not a stuck gain; the same output in blocks of 1, 37, 100, 7,
  128, 1000 and 727 as in 128; the meters read the reduction and both peaks.
- The 24-slot history holds the last snapshots oldest first, including the gain carried into
  the first quiet interval and the following recovery; the editor draws them and names the
  deepest reduction.

### Reference

The classic VCA bus compressor: stepped attack, release and ratio, with auto release.
`~/github/downspout/plugins/glue` has a continuous-control implementation, and its notes on
program-dependent release are useful.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- Three fixed ratios only (2, 4, 10), as on the classic bus compressors. JigComp is there for anything else.
- No output soft clip. Put JigLimit after it, which does clipping properly (oversampled, ADAA).
