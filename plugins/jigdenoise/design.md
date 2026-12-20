# JigDenoise: Noise Reducer

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

Removes steady background noise (hiss, hum, air conditioning, fan noise) from speech and
music, by learning what the noise sounds like and lowering it wherever it dominates. It is not
a gate: it works during the notes as well as between them.

## Quick start

1. Find a stretch of the recording with only noise in it, and play it.
2. Press **Learn**. JigDenoise listens for two seconds and stores the noise profile, which
   is saved with the project.
3. Raise **Reduction** until the noise is low enough. 12 dB is a gentle start.
4. Turn on **Residual** to hear only what is being removed. If you hear the voice or
   instrument in it, lower Reduction or raise **Smoothing**.
5. For noise that changes over time, set **Profile** to Adaptive instead of learning one.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Learn | `learn` | trigger | | Captures the noise profile over the next 2 s |
| Profile | `profile` | Learned, Adaptive | Adaptive | Adaptive tracks the noise floor continuously |
| Reduction | `reduction` | 0 to 40 dB | 12 dB | The most any frequency is lowered |
| Threshold | `threshold` | −10 to +20 dB | 6 dB | How far above the noise profile a component must be to be kept |
| Smoothing | `smoothing` | 0 to 100% | 50% | Smoothing over time and frequency. More avoids "musical noise" but softens detail |
| Residual | `residual` | Off, On | Off | Plays what is removed instead of what is kept |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

## Inputs, outputs and latency

- Stereo in, stereo out. One gain curve serves both channels.
- Latency: one FFT frame, 2048 frames at 48 kHz, reported.

## How it works

```
in L/R → STFT (2048, hop 512, sqrt-Hann) → noise estimate (learned, or minimum-statistics)
       → Wiener-style gain per bin, floored at −Reduction → smoothed over time and frequency
       → inverse STFT → output → out L/R
```

## Editor

The spectrum of the input, with the noise profile drawn under it and the reduction shaded
between them.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Real FFT | `fft` | to write (the complex FFT exists) |
| STFT with overlap-add, reported latency | `stft` | to write. JigDenoise is its first user |
| Minimum-statistics noise tracker | `stft` or a new `noise` module | to write |
| Display spectrum | `spectrum` | exists |
| Output | `stage::Output` | exists |

`learn` is a trigger port (contract section 5.6), like JigMeter's reset.

### Tests and specifications

- Reduction 0 dB passes audio within 0.01 dB after the latency (a null against the delayed
  input stays below −90 dB).
- On white noise at −40 dBFS mixed with a sine at −10 dBFS, after Learn on the noise alone:
  the noise falls by at least Reduction − 2 dB, and the sine changes by under 0.5 dB.
- Residual plus output equals the delayed input.
- The reported latency is true (impulse test).
- No NaN or denormal stall on silence or full-scale noise.

### Reference

There is no downspout reference. The plan follows these:

- Ephraim–Malah (1984), or a decision-directed Wiener gain, with temporal smoothing.
- Martin (2001), "Noise power spectral density estimation based on optimal smoothing and
  minimum statistics", for Adaptive.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- Learn listens for a fixed 2 s from when it is pressed. Pressing it again during learning restarts the 2 s. No port for the time.
- The learned profile is plugin state, so a saved project keeps it. The crate needs a state hook on the `Plugin` trait to support this (contract section 8): `save_state` and `load_state` over a fixed buffer, versioned. JigDenoise is its first user.
- Defaults are not taken from easyeffects-presets. Revisit when JigVoc is built.
