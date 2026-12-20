# JigFilter: Filter

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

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
| Sync | `sync` | Free, Beat | Free | Shared Sync stage |
| LFO rate | `rate_hz` | 0.02 to 20 Hz, logarithmic | 1 Hz | Free mode |
| LFO rate | `rate_beats` | 8 bars to 1/32 | 1/4 | Beat mode |
| LFO shape | `lfo_shape` | Sine, Triangle, Square, Ramp up, Ramp down, Random | Sine | |
| Oversampling | `oversampling` | 1x, 2x, 4x | 2x | Shared Oversampling stage |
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

The filter's small-signal response, drawn from the same model the module uses, with the
moving cutoff shown live.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| SVF (TPT), modulatable per sample | `svf` | to write |
| Ladder (ZDF, with drive) | `ladder` | to write; JigSynth reuses it |
| Peak envelope follower | `detector` | to write |
| LFO, Sync stage | `lfo`, `stage` | to write |
| Oversampling stage | `stage` | to write (with JigDistort) |
| Mix, Output | `stage` | exist |

### Tests and specifications

- The SVF's response matches its analogue prototype within 0.5 dB up to 0.4 × the sample rate
  at the oversampled rate.
- Ladder, Resonance 0: −12 dB at Cutoff, ±1 dB.
- Ladder self-oscillates at Cutoff ±3% with Resonance 100%.
- Cutoff sweeps at audio rate produce no NaN and stay bounded.
- In Beat mode, the LFO is phase-locked to the beat across blocks and transport jumps.
- The editor's curve matches the module within 0.5 dB (Node test).

### Reference

- `~/github/downspout/plugins/ladder`, a ZDF ladder with bass compensation.
- `~/github/downspout/plugins/helterskelter`, an auto-wah.
- `squelch` in JigDAW.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- No separate beat-synced envelope. Beat-locked movement comes from the synced LFO, whose shapes include ramps and a square.
