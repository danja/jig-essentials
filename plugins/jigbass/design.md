# JigBass: Bass Enhancer

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.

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
| Mono below | `mono_below` | 20 to 300 Hz, logarithmic | 20 Hz (off) | Makes everything below it mono. Off sits at the range end, as everywhere |
| Mix | `mix` | 0 to 100% | 100% | Shared Mix stage |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

## Inputs, outputs and latency

- Stereo in, stereo out.
- Latency is 37 frames (the 4x oversampler's, rounded), reported, with the dry path aligned.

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
| Oversampling | `Oversampler`, fixed at 4x | exists |
| Octave divider (zero-crossing flip-flop) | in the plugin | a Schmitt trigger on the low band at a quarter of its level |
| Mono below | in the plugin | mid/side, with the side high-passed by a sixth-order Butterworth |
| Mix, Output | `stage` | exist |

### Tests and specifications

- Harmonics 0, Sub 0 and Mono below Off are flat within 0.02 dB at 30 Hz to 9 kHz (the crossover sums to an allpass); Mix 0 is the input delayed by 37 frames, bit for bit.
- A 100 Hz tone at Frequency 100 Hz, Harmonics 100%, Drive 24 dB: Character +100 gives 200 and 400 Hz and little at 300; −100 gives 300 and little at 200 or 400. Harmonics 0 adds nothing, and the level is linear in Harmonics (50% is −6 dB, ±1).
- Sub: a 100 Hz sine gains a 50 Hz component (and has none with Sub 0).
- Mono below 120 Hz: the side signal at 60 Hz is 30 dB or more down, and at 1 kHz it is unchanged within 0.3 dB.
- Aliasing from the shaper is 70 dB or more down: at 24 dB Drive, the energy that is not at a harmonic of a 97 Hz tone is 81 dB below the harmonics (measured by taking every harmonic out).

### Reference

The harmonic synthesis in `~/github/downspout/plugins/bassops` (`docs/porting-notes.md`).
- The harmonic band is an eighth-order high-pass at 1.7 × Frequency (so the fundamental the
  shaper also makes is 37 dB down) and a fourth-order low-pass at 10 × Frequency. Harmonics of
  a note below Frequency are in the band; a note above it has its own harmonics partly cut.
- The harmonics are made from the low band's mono sum, so they are centred. The original low
  band stays stereo. Mono below is a separate, final stage on the whole wet signal.
- Even harmonics come from the rectified copy of the shaper's output, odd from the shaper's
  output itself; Character is the mix between them.
- Fixed 4x oversampling (no control): the low band's content is small and the cost is on a
  mono signal only.
- The Sub's level follows the low band (a 1 ms attack, 50 ms release peak follower) and it is
  filtered at Frequency, so it is a sine and not a square.
