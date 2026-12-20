# JigBass: Bass Enhancer

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

Makes bass heard on small speakers that cannot reproduce it. It adds harmonics of the low
notes, which the ear reads as the missing fundamental. It can also add a sub-octave for
weight on big systems, and make everything below a chosen frequency mono.

## Quick start

1. Set **Frequency** to where the bass you want to enhance lives: 80 to 120 Hz for most
   music.
2. Raise **Harmonics** until the bass is clear on laptop speakers or earbuds.
3. Use **Character** to choose between even (warmer) and odd (edgier) harmonics.
4. Add **Sub** for weight on a full-range system, and set **Mono below** for club
   translation.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Frequency | `frequency` | 40 to 250 Hz, logarithmic | 100 Hz | The band the harmonics are made from |
| Harmonics | `harmonics` | 0 to 100% | 0% | Level of the added harmonics |
| Character | `character` | −100 (odd) to +100% (even) | +50% | Balance of odd and even harmonics |
| Drive | `drive` | 0 to 24 dB | 6 dB | How hard the harmonic generator is driven |
| Sub | `sub` | 0 to 100% | 0% | An octave below the lowest note |
| Mono below | `mono_below` | Off, 40 to 300 Hz | Off | Makes everything below it mono |
| Mix | `mix` | 0 to 100% | 100% | Shared Mix stage |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

## Inputs, outputs and latency

- Stereo in, stereo out.
- Latency is the oversampler's, reported, with the dry path aligned.

## How it works

```
in L/R → LR4 split at Frequency ─ low → mono → [oversampled shaper (ADAA)] → band-pass above Frequency → harmonics
                                │          └→ octave divider → low-pass → sub
                                └ high ─────────────────────────────────────────┐
           low (mono below?) + harmonics + sub + high (aligned) → mix → output → out L/R
```

## Editor

None needed: the generated panel.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| LR4 crossover | `crossover` | exists |
| Saturation and Oversampling stages | `stage` | to write (JigDistort) |
| Octave divider (zero-crossing flip-flop) | new `sub` code in `shaper` | to write |
| Stereo frame for mono below | `stage::StereoFrame` | exists |
| Mix, Output | `stage` | exist |

### Tests and specifications

- Harmonics 0, Sub 0 and Mono below Off give the input delayed by the latency, within 0.02 dB
  (the crossover sums flat).
- A 50 Hz sine with Harmonics 100% produces components at 100, 150 and 200 Hz, with their
  balance following Character.
- Sub: a 100 Hz sine gains a 50 Hz component.
- Mono below 120 Hz: the side signal at 60 Hz is 30 dB or more down.
- Aliasing from the shaper is 70 dB or more down.

### Reference

The harmonic synthesis in `~/github/downspout/plugins/bassops` (`docs/porting-notes.md`).
