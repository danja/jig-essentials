# JigGlue: Bus Compressor

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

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

A gain-reduction meter with a text value, input and output peak meters, and a short scrolling
history of gain reduction. A meters-only editor (`meters` in `plugin.js`) is enough for a first
version.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Key, Mix, Output, Peak | `stage` | exist |
| Key filter (HPF only here) | Key filter stage | to write. JigGlue is its first user |
| Envelope stage, peak detector | `detector` | to write (inline in JigComp today) |
| Gain computer | `dynamics::GainComputer` | exists |
| Auto release (two time constants) | `dynamics` | to write; JigLimit can reuse it |
| Gain smoother | `dynamics::GainSmoother` | exists |

The stepped controls are `scalePoints` whose values are indices. The module maps each index to
its time.

### Tests and specifications

- At threshold 0 dB, with Mix and Makeup at defaults, the output is transparent within 0.01 dB.
- The static curve, measured with steady sines from −60 to 0 dB, follows the soft-knee ratio
  within 0.25 dB.
- Attack and release times measured by step response match their settings within 10%.
- Auto release: a single transient recovers in under 100 ms, while a sustained tone held
  2 s above threshold recovers more slowly than 400 ms.
- Linked: a signal in the left channel only reduces both channels equally.
- The key high-pass at 150 Hz cuts the reduction from a 40 Hz sine by at least 12 dB.
- Mix 0 is bit-identical to the input.

### Reference

The classic VCA bus compressor: stepped attack, release and ratio, with auto release.
`~/github/downspout/plugins/glue` has a continuous-control implementation, and its notes on
program-dependent release are useful.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- Three fixed ratios only (2, 4, 10), as on the classic bus compressors. JigComp is there for anything else.
- No output soft clip. Put JigLimit after it, which does clipping properly (oversampled, ADAA).
