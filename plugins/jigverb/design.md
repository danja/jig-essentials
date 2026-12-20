# JigVerb: Reverb

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

Puts a sound in a space: a small room, a hall, a plate, or something that never existed. It is
algorithmic, so every part can be shaped and nothing needs loading. It suits sends and the
master bus alike.

## Quick start

1. Choose a **Character**: Room, Hall or Plate.
2. Set **Decay** for how long the tail lasts, and **Size** for how big the space sounds.
3. Add **Pre-delay** (10 to 40 ms) to keep the dry sound clear of the reverb.
4. Lower **Damping** for a brighter tail, or raise it for a darker, more natural one.
5. On a send, set **Mix** to 100%.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Character | `character` | Room, Hall, Plate | Hall | Sets the network's delays, diffusion and low-frequency decay |
| Size | `size` | 0 to 100% | 50% | Scales the space |
| Decay | `decay` | 0.1 to 30 s, logarithmic | 2 s | RT60 at mid frequencies |
| Damping | `damping` | 0 to 100% | 40% | How much faster the highs die |
| Pre-delay | `predelay` | 0 to 250 ms | 15 ms | |
| Early / late | `early_late` | 0 to 100% | 50% | Balance of early reflections and tail |
| Modulation | `modulation` | 0 to 100% | 20% | Movement in the tail. It avoids metallic ringing |
| Width | `width` | 0 to 150% | 100% | Of the wet signal |
| Low cut | `low_cut` | 20 to 500 Hz, logarithmic | 60 Hz | On the wet signal |
| High cut | `high_cut` | 1 to 20 kHz, logarithmic | 14 kHz | On the wet signal |
| Freeze | `freeze` | Off, On | Off | Holds the tail indefinitely |
| Mix | `mix` | 0 to 100% | 25% | Shared Mix stage |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

## Inputs, outputs and latency

- Stereo in, stereo out. No latency: the dry path is untouched. `tailFrames` covers the
  longest Decay.

## How it works

```
in → pre-delay → input diffuser (8-channel Hadamard, 4 steps) ─┬→ early reflections ─┐
                                                               └→ FDN (8 lines, modulated,
                                                                  shelf damping per line) ─┴→ width → cuts → mix
```

The design follows Geraint Luff's "Let's write a reverb" (Signalsmith Audio, 2021).

## Editor

None at first: the generated panel. Later, a decay-against-frequency plot.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Hadamard diffuser, FDN, modulated lines | `reverb` | to write |
| Fractional delay | `delay` | to write |
| Shelf damping in the loop | `biquad` or `eq` | exists |
| LFO | `lfo` | to write |
| Mix, Output | `stage` | exist |

The delay memory is fixed-size and zeroed, sized for Size 100% at 96 kHz.

### Tests and specifications

- Mix 0 is bit-transparent.
- The measured RT60 (from the energy decay of an impulse response) is within 10% of Decay at
  500 Hz and 1 kHz, for Decay 0.5, 2 and 8 s.
- Freeze holds the tail's RMS within 1 dB over 30 s.
- The left and right impulse responses correlate below 0.3 at Width 100%.
- Silence in gives silence out once the tail has decayed. No denormal stall.

### Reference

- `~/github/downspout/plugins/lightverb`, a minimal FDN.
- `~/github/downspout/plugins/heavyverb`, an FDN with Luff's diffuser.
- `cascade` in JigDAW, a plate.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- No special effects (shimmer, swell, ducking, gating) in the first version.
- No presets in the first version. Character gives four starting points. Presets can come later as an editor action that sends ordinary parameter values, as JigDAW's other plugins do.
