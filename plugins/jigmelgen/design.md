# JigMelGen: Melody Generator

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

Writes melodic lines as MIDI, in a key and in time. The phrases have shape: they repeat and
develop motifs, and come to rest on stable notes at phrase ends. Use it to find ideas or as a
generative part.

## Quick start

1. Route its MIDI output to an instrument.
2. Set **Key**, **Scale** and **Range**.
3. Set **Density** and **Repetition**: higher repetition gives a catchier, more motif-based
   line.
4. Press **Reroll** until you hear something you like. The seed keeps it.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Key | `key` | C to B | C | |
| Scale | `scale` | Major, Minor, Dorian, Mixolydian, Pentatonic, Blues, Harmonic minor | Major | |
| Harmony from | `harmony` | Key, MIDI in | Key | MIDI in: favours the held chord's tones |
| Low note | `low` | C1 to C7 | C4 | |
| High note | `high` | C1 to C7 | C6 | |
| Density | `density` | 0 to 100% | 50% | |
| Repetition | `repetition` | 0 to 100% | 50% | How often motifs return |
| Leap | `leap` | 0 to 100% | 30% | How often the line jumps rather than steps |
| Phrase | `phrase` | 1, 2, 4, 8 bars | 4 | |
| Seed | `seed` | 1 to 65535 | 1 | |
| Reroll | `reroll` | trigger | | |
| Channel | `channel` | 1 to 16 | 1 | |

## Inputs, outputs and latency

- MIDI in (optional harmony) and out. Uses the host transport (required).

## How it works

```
seed + phrase number → motif (rhythm and contour) → repeat or develop (Repetition)
→ pitches by scale step, biased to chord tones on strong beats, cadence at the phrase end
→ notes at their frames
```

## Editor

None at first: the generated panel.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Transport clock, seeded PRNG | `clock`, `random` | to write |
| Key and scale model | `scale` | to write |
| MIDI state | `midi` | to write |

### Tests and specifications

- Deterministic for the same seed and transport, in any block size and after jumps.
- Every note is in the scale and within Low to High.
- The last note of each phrase is the tonic, third or fifth.
- Repetition 100%: the first and second halves of a phrase share their rhythm.

### Reference

`melgen`, `markov`, `sprout` and `counterpointer` in JigDAW.
