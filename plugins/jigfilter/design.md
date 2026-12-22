# JigFilter: Filter

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.

## What it is for

A resonant filter for movement and character: the sweeping low-pass of a synth, an auto-wah,
a rhythmic gate of a filter. It has two models (a warm, driven ladder and a clean state
variable). Its cutoff can be moved by an LFO synced to the tempo, or by the input's own level.

## Quick start

1. Choose **Model** and **Type**: Ladder low-pass is the classic synth sound.
2. Sweep **Cutoff** and raise **Resonance** for a sharper peak.
3. For a wah, set **Envelope** to a positive amount: louder playing opens the filter.
4. For rhythmic movement, set **LFO depth** and sync the LFO to the beat.
5. Add **Drive** for grit. It is oversampled, so it stays clean at the top.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Model | `model` | Ladder, SVF | Ladder | Ladder is low-pass only, warm and saturating |
| Type | `type` | Low-pass, High-pass, Band-pass, Notch | Low-pass | SVF only |
| Slope | `slope` | 12, 24 dB/oct | 24 | SVF: one or two sections |
| Cutoff | `cutoff` | 20 Hz to 20 kHz, logarithmic | 1 kHz | |
| Resonance | `resonance` | 0 to 100% | 20% | The ladder self-oscillates from about 90% |
| Drive | `drive` | 0 to 24 dB | 0 dB | Into the filter's saturation |
| Envelope | `env_amount` | −4 to +4 octaves | 0 | How far the input level moves Cutoff |
| Envelope attack | `env_attack` | 0.1 to 100 ms, logarithmic | 5 ms | |
| Envelope release | `env_release` | 10 to 2000 ms, logarithmic | 150 ms | |
| LFO depth | `lfo_depth` | 0 to 4 octaves | 0 | |
| Sync | `sync` | Free, Beat | Free | |
| LFO rate | `rate_hz` | 0.02 to 20 Hz, logarithmic | 1 Hz | Free mode |
| LFO length | `rate_beats` | 8 bars to 1/32 (nine choices) | 1/4 | Beat mode: one cycle's length |
| LFO shape | `lfo_shape` | Sine, Triangle, Square, Ramp up, Ramp down, Random | Sine | |
| Oversampling | `oversampling` | 1x, 2x, 4x, 8x | 4x | |
| Mix | `mix` | 0 to 100% | 100% | Shared Mix stage |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

## Inputs, outputs and latency

- Stereo in, stereo out. Uses the host transport in Beat mode.
- Latency is the oversampler's, padded to the worst factor, and reported. The dry path is
  aligned.

## How it works

```
envelope follower (input level) ─┐
LFO (free or beat-locked) ───────┴→ cutoff, per sample
in L/R → [ oversample ↑ → ladder (ZDF) or SVF (TPT) → oversample ↓ ] → mix → output → out L/R
```

## Editor

The filter's response from 20 Hz to 20 kHz, drawn from Model, Type, Slope, Cutoff and
Resonance. Drive is left out, because it saturates and does not change the curve's shape.
The curve is the analogue prototype, which the filters are matched to, so it is exact below
a twelfth of the sample rate and close above. A sentence beside it says the same in words:
the filter, its cutoff and resonance, its gain at the cutoff, and any peak.

One handle sits at the cutoff. Drag it across to move Cutoff and up to raise Resonance:
0% is on the 0 dB line and 100% at the top. A drag is one gesture for both. With the
handle focused, Left and Right move the cutoff a semitone, Up and Down move Resonance by
5%, and Shift makes each step a fifth as large.

While the envelope or the LFO moves the cutoff, a dashed curve and line show where it is
now. They are hidden when the cutoff is where it is set, and when the system asks for
reduced motion. Cutoff now, in Hz, is always given as text. Every control stays in the
host's panel.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| SVF (TPT), modulatable per sample | `filter::Svf` | built here |
| Ladder (ZDF, with drive) | `filter::Ladder` | built here; JigSynth reuses it |
| Peak envelope follower | in the plugin | a one-pole each way on the louder channel |
| LFO | `lfo` (shapes as functions of phase) | built here; JigMod reuses it. Sync is in the plugin |
| Oversampling | `Oversampler`, padded as in JigDistort | exists |
| Mix, Output | `stage` | exist |

### Tests and specifications

- The SVF's response matches its analogue prototype within 0.5 dB up to a twelfth of the
  sample rate (the bilinear transform bends the stop band beyond that), in the crate's tests.
- Ladder, Resonance 0: −12 dB at Cutoff, ±1 dB.
- Ladder self-oscillates at Cutoff ±3% with Resonance 100%.
- Cutoff sweeps at audio rate produce no NaN and stay bounded.
- In Beat mode, the LFO is phase-locked to the beat across blocks and transport jumps.
- The four SVF types and both slopes do what they say; the envelope opens the filter for louder
  playing; Drive is clean at 0 and distorts above; a synced LFO is the same in any block size and
  after a jump of the transport (a sine; a square's edge can land a sample either side).
- Extremes (cutoff 20 Hz and 20 kHz, resonance 100%, audio-rate LFO, NaN in) stay finite.
- The latency is 39 frames at every oversampling, and the dry path is aligned bit for bit.
- The band-pass is within 0.5 dB of unity at the cutoff at both slopes and any resonance.
- `tests/jigfilter.test.js` holds `ui/curves.js`'s `filterGain` constants to `src/lib.rs`,
  holds the drawn curve within 0.5 dB of the built module at 8x, and runs the generated
  editor in a stub frame (handle, gestures, keys, the moving cutoff, reduced motion).

### Reference

- `~/github/downspout/plugins/ladder`, a ZDF ladder with bass compensation.
- `~/github/downspout/plugins/helterskelter`, an auto-wah.
- `squelch` in JigDAW.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- No separate beat-synced envelope. Beat-locked movement comes from the synced LFO, whose shapes include ramps and a square.
- Latency is a constant 39 frames (the rounded 8x case) at every Oversampling, as in JigDistort. The 4x and 8x filters have delays of 36.5 and 39.25 samples before padding. Integer padding leaves at most half a sample of difference.
- The SVF's band-pass is scaled to unity at the cutoff. A 24 dB/oct slope puts a plain
  Butterworth section after the resonant one, and each section's band output is divided by
  its own Q. (Until 2026-12-22 both were divided by the resonant section's Q, which left
  the 24 dB/oct band-pass about 25 dB down at 80% resonance.)
- The ladder's feedback is 4.4 at full resonance, a little past the 4 where it rings, and the
  loop is bounded by a tanh that gets harder with Drive.
- Cutoff modulation: the envelope reads 0 at −40 dBFS and 1 at 0 dBFS, and moves the cutoff by
  Envelope octaves times that; the LFO moves it by LFO depth octaves each way.
