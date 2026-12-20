# JigChordGen: Chord Generator

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

Two ways to get chords as MIDI. **Progression** writes a chord progression in a key, in time,
with voicings that move smoothly from one chord to the next. **Voice** turns each single note
you play into a full chord in the key. Its output can drive JigBassGen and JigMelGen, as well
as any instrument.

## Quick start

1. Route its MIDI output to an instrument.
2. Set **Key** and **Scale**.
3. In Progression mode, raise **Adventure** for more surprising progressions, or lower it
   for familiar ones built on I, IV and V.
4. In Voice mode, play single notes and hear them as chords.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Mode | `mode` | Progression, Voice | Progression | |
| Key | `key` | C to B | C | |
| Scale | `scale` | Major, Minor, Dorian, Mixolydian, Harmonic minor | Major | |
| Chord length | `length` | 1/2, 1, 2 bars | 1 bar | Progression |
| Adventure | `adventure` | 0 to 100% | 50% | 0% keeps to common progressions; higher wanders further |
| Complexity | `complexity` | Triads, Sevenths, Extended | Triads | |
| Voice leading | `voice_leading` | 0 to 100% | 70% | Chooses inversions so voices move least |
| Spread | `spread` | Close, Open, Drop 2 | Close | |
| Low note | `low` | C2 to C5 | C3 | Lowest voice |
| Rhythm | `rhythm` | Held, Quarters, Eighths, Stabs | Held | |
| Seed | `seed` | 1 to 65535 | 1 | |
| Reroll | `reroll` | trigger | | |
| Channel | `channel` | 1 to 16 | 1 | |

## Inputs, outputs and latency

- MIDI in (Voice mode, or root notes in Progression mode) and out. Uses the host transport
  (required).

## How it works

```
seed + chord number → next degree (weighted graph, Adventure) → chord quality (Complexity)
→ voicing (Voice leading, Spread, Low) → rhythm → notes at their frames
```

The choice of chord is a pure function of the seed and the chord number, so loops and
offline renders agree.

## Editor

The current and next chord names as text, with a keyboard showing the voicing.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Key and scale model, chord spelling | `scale` | to write |
| Transport clock, seeded PRNG | `clock`, `random` | to write |
| MIDI state | `midi` | to write |

### Tests and specifications

- Deterministic for the same seed and transport, in any block size.
- Every chord tone is in the scale, except where Complexity allows chromatic extensions.
- Voice leading 100%: total voice movement between consecutive chords is no greater than for
  any other inversion choice.
- Adventure 0%: every progression ends its phrase on the tonic.

### Reference

- `~/github/downspout/plugins/harmonic-atlas`, for voice leading.
- `cadence` in JigDAW.
