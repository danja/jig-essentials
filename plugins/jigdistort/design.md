# JigDistort: Saturation and Distortion

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.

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
| Pre low cut | `pre_low_cut` | 20 to 1000 Hz | 20 Hz (off) | Before the shaper |
| Pre high cut | `pre_high_cut` | 1 to 20 kHz | 20 kHz (off) | Before the shaper |
| Tone | `tone` | −100 to +100% | 0% | A tilt after the shaper: darker or brighter |
| Bits | `bits` | 1 to 24 | 8 | Crush only |
| Rate | `downsample` | 1 to 64x | 1x | Crush only: sample-rate reduction |
| Auto-gain | `auto_gain` | Off, On | On | Matches output to input level as Drive changes |
| Oversampling | `oversampling` | 2x, 4x, 8x | 4x | Higher factors cost more CPU |
| Mix | `mix` | 0 to 100% | 100% | Shared Mix stage. The dry path is aligned |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

There is no 1x setting. `docs/plugins.md` requires oversampling for this plugin to be
credible. Bits and Rate act in Crush only.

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

The transfer curve of the current Mode, Drive, Bias and (in Crush) Bits: input sample
across, shaper output up, with the unity line dashed. The curve is scaled to fill the
height, because auto-gain, not the curve, sets the output level. What it shows is the
shape. Bias is drawn as the module applies it, with the offset at silence taken out, as
the DC blocker does. ADAA, oversampling, Tone and auto-gain are left out. They change how
the sound develops over time, not the curve's shape.

The input peak since the last reading, taken after the pre cuts, is marked by a dot on
the curve and dotted lines at plus and minus that level. A peak above full scale sits at
the edge. Below the curve, Input peak (dBFS, with a bar) and Auto-gain (dB) are text.
The curve's title says the mode, what it does, the drive, the bias or bits, and the
input peak, so a screen reader hears the same thing. Every control stays in the host's
panel.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Oversampler 2x, 4x, 8x | `oversample` | exists |
| ADAA of the curves (first order); tanh, asymmetric tube, cubic, fuzz, fold | in the plugin | first-order ADAA with closed-form antiderivatives; Overdrive is the crate's `Clipper` (soft) |
| Bitcrush, decimation with hold | in the plugin | |
| DC blocker | `dc` | exists |
| Oversampling and Saturation stages, with auto-gain | in the plugin | not factored out yet: JigDelay's saturation and JigTrans's clipper are different enough that the common part is small |
| Tilt for Tone | `tilt::Tilt` | exists (3 dB/oct about 1 kHz at full Tone) |
| Mix, Output | `stage` | exist |

### Tests and specifications

- Drive 0 dB in Soft clip mode with a −40 dBFS sine: THD below 0.1%.
- Aliasing: a 3.1 kHz sine at 0 dBFS in Fuzz, Drive 24 dB, 4x: every harmonic that folds back is
  at least 60 dB below the fundamental, and no worse than at 2x. (The plan said 70 dB at a
  10 kHz tone; folded 10 kHz harmonics land on one another, so a tone whose folds can be
  told apart was used, and 60 dB is what a first-order ADAA at 4x gives.)
- Auto-gain holds a pink-noise input's RMS within 1.5 dB across the Drive range in every mode
  except Crush.
- Bias above 0 produces even harmonics, and the DC blocker keeps the output mean below −80 dB.
- The reported latency is true and constant across oversampling factors.
- Mix 0 equals the input delayed by the latency, bit for bit, at 2x, 4x and 8x. The latency is 39
  frames at every setting, and the shaped path and the Crush path each peak there.
- The `input_peak` reading is the largest input after the pre cuts since the last read, and
  it clears when read.
- `tests/jigdistort.test.js` holds `ui/curves.js`'s `shaper` constants and mode order to
  `src/lib.rs`, checks each mode's shape, and runs the generated editor in a stub frame.
- Crush holds and quantises to the grid; Fold stays within 1.05; Tone tilts by more than
  12 dB between 125 Hz and 8 kHz each way; every mode survives NaN and 48 dB of drive.

### Reference

- `~/github/downspout/plugins/damiano`, for its six modes.
- `~/github/downspout/plugins/skream`, for ADAA2 in feedback.
- `~/github/downspout/plugins/chipper`, for bitcrush.
- Latency is a constant 39 frames, the rounded 8x case. Each lower factor is padded with a crossfaded delay, as is the
  clean path, so changing Oversampling moves nothing.
- Auto-gain follows the ratio of clean to shaped power over 0.3 s, limited to ±30 dB. The first note, and one after a long rest, takes its gain
  at once, so it does not start at the full gain of the drive.
- Bias works in the drive-scaled domain (±100% is ±2) and the 10 Hz DC blocker takes it out.
- Soft clip is a cubic (1.5(x − x³/3), flat past 1), which has no second-order term and gives
  well under 0.1% THD at −40 dBFS. Tape is tanh, Tube is tanh with a softer negative half,
  Fuzz is tanh at five times the drive, and Fold is sin(πx/2).
