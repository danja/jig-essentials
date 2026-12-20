# JigTilt: Tilt and Tone

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

One control that makes a whole mix warmer or brighter without touching its balance at one
frequency. JigTilt turns the spectrum about a pivot like a see-saw: whatever it adds on one
side of the pivot it takes away on the other, in a straight line of dB against octaves. It is
the master-bus EQ for when JigEQ is more than the job needs. Optional low and high cuts tidy
the extremes.

## Quick start

1. Leave **Pivot** at 1 kHz.
2. Move **Tilt** up to brighten (the highs rise and the lows fall), or down to warm.
   Small amounts are usually enough: 0.5 to 1.5 dB per octave.
3. Move **Pivot** to choose which frequency stays where it was.
4. Use **Output** to match levels, so you judge the tone and not the loudness.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Pivot | `pivot` | 20 Hz to 20 kHz, logarithmic | 1 kHz | The frequency the tilt turns about. Its level never changes |
| Tilt | `tilt` | −6 to +6 dB per octave | 0 | Positive brightens, negative darkens. 0 is exactly transparent |
| Low cut | `low_cut` | Off, 20, 30, 40, 60, 80 Hz | Off | A 12 dB/oct high-pass below the tilt |
| High cut | `high_cut` | Off, 12, 15, 18, 20 kHz | Off | A 12 dB/oct low-pass above the tilt |
| Phase | `phase` | Minimum, Linear | Minimum | Linear phase keeps transients' shape, at the cost of latency |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

The tilt line is held within ±18 dB at its ends, so a steep tilt with an extreme pivot cannot
run away at 20 Hz or 20 kHz.

## Inputs, outputs and latency

- Stereo in, stereo out. Both channels always receive the same curve.
- No latency in Minimum phase. Linear phase has 4096 frames of latency (85 ms at 48 kHz),
  which is reported. Switching between the two crossfades with the paths aligned.

## How it works

```
in L/R → tilt (shelf ladder, or linear-phase kernel) → low cut → high cut → output → out L/R
```

In Minimum phase the straight line is built from first-order shelves spaced about an octave
apart, normalised so the pivot is at 0 dB. Each is a matched section, so the line holds to
20 kHz without cramping near Nyquist. In Linear phase the same target magnitude is applied by
a symmetric FIR through the partitioned convolver.

## Editor

The response curve over a live spectrum, as in JigEQ. Drag across the plot to move Pivot, and
up and down to change Tilt. The arrow keys do the same when the plot has focus. The target
line is drawn faintly and the real response brightly.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Matched first-order shelves | `eq` | exists (second-order); first-order to add |
| Tilt design: shelf ladder about a pivot, clamped | `eq` | to write; JigSpect reuses it for slope compensation |
| Cuts | `eq` (LowCut, HighCut) | exists |
| Linear-phase path | `convolve`, and JigEQ's kernel design | exists in JigEQ; lift it into the crate |
| Spectrum for the editor | `spectrum` | exists |
| Output stage | `stage::Output` | exists |
| Curve drawing | `ui/curves.js` | to write, shared with JigEQ |

### Tests and specifications

- Tilt 0 is bit-transparent.
- The response follows the target line within 0.5 dB from 20 Hz to 20 kHz, at pivots of
  100 Hz, 1 kHz and 10 kHz and tilts of ±1, ±3 and ±6 dB/oct, measured on a sixth-octave sweep.
- The pivot frequency is within 0.1 dB of 0 dB at every tilt.
- The end clamp holds: no frequency exceeds ±18 dB.
- The two channels are identical for identical input.
- Linear phase (8192 taps): an impulse is symmetric about the reported latency, and the magnitude matches
  Minimum phase within 0.5 dB.
- The editor's curve matches the module within 0.5 dB (Node test, as for JigEQ).

### Reference

`~/github/downspout/plugins/tilt` (README and `docs/design.md`): its angle/slope law, its
±24 dB clamp and its 4096-point STFT. Here the tilt is a single dB/oct control, and linear
phase reuses JigEQ's convolver instead of an STFT.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- Linear phase uses a longer kernel than JigEQ's: 8192 taps and 4096 frames of latency (85 ms at 48 kHz), so the line holds to 20 Hz. The kernel design is shared with JigEQ, with the length as a parameter.
- The cuts stay, as `docs/plugins.md` asks, but are one port each with fixed 12 dB/oct slopes and stepped frequencies. This makes four ports two, and every position means something.
