# JigUtil: Track Utility

> **Status: built (2026-12-21).** Everything above "Building notes" is the manual.

## What it is for

The utility you put first on a track: trim the level, place the sound in the stereo field,
fix a reversed cable, line up two mics, or remove a DC offset. Every control is smooth, so
no setting clicks, and at default settings the audio is bit-identical to the input.

## Quick start

1. Insert it on any track for **Gain** and **Pan**; leave the rest alone.
2. Set **Width** to 0% for mono, or above 100% to widen a stereo recording.
3. Use **Invert left**, **Invert right** or **Swap** to fix wiring and phase, and **DC filter**
   to remove a constant offset before a compressor or limiter.
4. To line up two recordings, raise **Delay** until they lock. It is an offset you set by
   ear, not latency the host compensates.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Gain | `gain` | −48 to +24 dB | 0 dB | Smooth level trim; 0 leaves audio unchanged |
| Pan | `pan` | −1 to +1 | 0 | Moves the sound left to right under the chosen law |
| Pan law | `pan_law` | Balance, Constant power, Linear | Balance | Balance leaves the centre at 0 dB; Constant power −3 dB; Linear −6 dB |
| Width | `width` | 0 to 200% | 100% | 0% is mono (both channels the mid sum), 100% unchanged, 200% wider |
| Invert left | `invert_left` | Off, On | Off | Flips the left input's polarity |
| Invert right | `invert_right` | Off, On | Off | Flips the right input's polarity |
| Swap | `swap` | Off, On | Off | Exchanges left and right |
| DC filter | `dc_filter` | Off, On | Off | 5 Hz high-pass on each channel, faded in and out |
| Delay | `delay` | 0 to 50 ms | 0 ms | Delays both channels equally; changes crossfade rather than jump |

Polarity and Swap name the *input* channels: with Swap on, Invert left flips the signal
that arrives on the left input, which then leaves on the right.

## Inputs, outputs and latency

- Stereo in, stereo out. No output gain, mix or sidechain: this is a linear utility, and
  the host's own bypass is all it needs.
- No latency. **Delay** is a deliberate alignment offset, not latency: the host does not
  compensate it, so set it before printing or rendering.

## How it works

```
in L/R → polarity → swap → width (M/S matrix) → pan (law) → gain
       → 5 Hz DC blocker (optional, cross-faded) → alignment delay (cross-faded) → out L/R
```

The whole linear, memoryless part collapses into one 2×2 matrix. Its four coefficients are
smoothed rather than the nine controls, so a change of polarity or swap is as click-free as a
gain change. At default settings the matrix is exactly the identity, the DC blocker is out of
the path and the delay is zero, which makes the plugin bit-transparent.

## Editor

None: the host's generated panel draws every port. There are no meters or readings.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| DC blocker | `jig_dsp::DcBlocker` | exists; 5 Hz, faded in and out over 20 ms |
| Crossfading delay | `jig_dsp::CrossfadeDelay` | exists; 16384 frames of capacity, 10 ms fade on time changes |
| Smoother | `jig_dsp::Smoother` | exists; ~20 ms, applied to the four matrix coefficients |

No other shared stage applies: there is no output, mix, stereo mode or link here.

### Tests and specifications

In `plugins/jigutil/src/lib.rs` and `tests/jigutil.test.js`:

- Default settings are bit-identical to the input, sample for sample.
- Gain and each polarity switch follow their signs; swap and Width 0 produce the expected
  2×2 matrix; the three pan laws give their centre and hard-left gains (Balance 0 dB / −∞,
  Constant power −3 dB / −∞, Linear −6 dB / −∞).
- Flipping polarity has no step beyond the smooth transition.
- The DC filter removes a constant offset and fades in and out without a click.
- Delay is sample-accurate and bounded by 50 ms at any sample rate.
- Extreme settings stay finite and bounded; the profile, processor and Rust parameter table
  agree.

### Reference

The common channel-strip utility: a single smoothed 2×2 matrix instead of a chain of
switches, so every control is continuous.
