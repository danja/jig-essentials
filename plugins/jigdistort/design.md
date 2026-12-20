# JigDistort: Saturation and Distortion

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

Adds harmonics, from the gentle warmth of tape to fuzz, wavefolding and bit reduction.
Auto-gain keeps the level steady as Drive rises, so you hear the character change and not
the loudness. It is anti-aliased throughout, so even extreme settings stay clean at the top.

## Quick start

1. Choose a **Mode**. Tape and Tube are subtle, while Fuzz, Fold and Crush are not.
2. Raise **Drive**. Auto-gain holds the level roughly constant.
3. Shape the tone before the distortion with **Pre low cut** (less mud), and after it with
   **Tone**.
4. For parallel distortion, lower **Mix**.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Mode | `mode` | Tape, Tube, Soft clip, Overdrive, Fuzz, Fold, Crush | Tape | |
| Drive | `drive` | 0 to 48 dB | 6 dB | Gain into the shaper |
| Bias | `bias` | −100 to +100% | 0% | Asymmetry: adds even harmonics |
| Pre low cut | `pre_low_cut` | Off, 20 to 1000 Hz | Off | Before the shaper |
| Pre high cut | `pre_high_cut` | Off, 1 to 20 kHz | Off | Before the shaper |
| Tone | `tone` | −100 to +100% | 0% | A tilt after the shaper: darker or brighter |
| Bits | `bits` | 1 to 24 | 8 | Crush only |
| Rate | `downsample` | 1 to 64x | 1x | Crush only: sample-rate reduction |
| Auto-gain | `auto_gain` | Off, On | On | Matches output to input level as Drive changes |
| Oversampling | `oversampling` | 2x, 4x, 8x | 4x | Shared Oversampling stage |
| Mix | `mix` | 0 to 100% | 100% | Shared Mix stage. The dry path is aligned |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

There is no 1x setting. `docs/plugins.md` requires oversampling for this plugin to be
credible.

## Inputs, outputs and latency

- Stereo in, stereo out.
- Latency is the oversampler's, padded to the worst factor, so changing Oversampling never
  moves it. It is reported, and the dry path is aligned.

## How it works

```
in L/R → pre cuts → × drive → [ oversample ↑ → shaper (ADAA) → oversample ↓ ] → DC block
       → tone → auto-gain → mix → output → out L/R
```

Crush is applied at the base rate, since aliasing is its point. It still runs through the
same latency so that Mix stays aligned.

## Editor

The transfer curve of the current mode and drive, with the signal's level marked on it.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Oversampler 2x, 4x | `oversample` | exists |
| 8x stage | `oversample` | to write |
| Second-order ADAA; tanh, asymmetric tube, fold | `shaper` | to write |
| Bitcrush, decimation with hold | `shaper` | to write |
| DC blocker | `dc` | exists |
| Oversampling and Saturation stages, with auto-gain | `stage` | to write. JigDistort defines them |
| Tilt for Tone | `eq` | to write (with JigTilt) |
| Mix, Output | `stage` | exist |

### Tests and specifications

- Drive 0 dB in Soft clip mode with a −40 dBFS sine: THD below 0.1%.
- Aliasing: a 10 kHz sine at 0 dBFS, Drive 24 dB, 4x — every non-harmonic component at least
  70 dB below the fundamental (80 dB at 8x).
- Auto-gain holds a pink-noise input's RMS within 1.5 dB across the Drive range in every mode
  except Crush.
- Bias above 0 produces even harmonics, and the DC blocker keeps the output mean below −80 dB.
- The reported latency is true and constant across oversampling factors.
- Mix 0 equals the input delayed by the latency, bit for bit.

### Reference

- `~/github/downspout/plugins/damiano`, for its six modes.
- `~/github/downspout/plugins/skream`, for ADAA2 in feedback.
- `~/github/downspout/plugins/chipper`, for bitcrush.
