# JigBassGen: Bassline Generator

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

Writes basslines as MIDI that follow a chord progression and lock to the beat. The chords
come from MIDI in (from JigChordGen, or played) or from a key. Choose a style, from root notes
to walking lines to acid sequences, for any bass instrument.

## Quick start

1. Route its MIDI output to a bass instrument (JigSynth, JigGM).
2. Either send it chords on its MIDI input, or set **Key** and **Scale** and let it follow
   I-IV-V.
3. Choose a **Style** and **Density**.
4. Press **Reroll** for a different line.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Style | `style` | Root, Octaves, Walking, Funk, Acid, Arpeggio | Root | |
| Harmony from | `harmony` | MIDI in, Key | MIDI in | What chords it follows |
| Key | `key` | C to B | C | When Harmony is Key, or no chord is held |
| Scale | `scale` | Major, Minor, Dorian, Mixolydian, Pentatonic, Blues | Minor | |
| Density | `density` | 0 to 100% | 50% | |
| Octave | `octave` | 0 to 3 | 1 (C1 to C2) | |
| Gate | `gate` | 10 to 100% | 80% | Note length as a share of the step |
| Swing | `swing` | 0 to 75% | 0% | |
| Seed | `seed` | 1 to 65535 | 1 | |
| Reroll | `reroll` | trigger | | |
| Channel | `channel` | 1 to 16 | 2 | |

## Inputs, outputs and latency

- MIDI in (chords) and out. Uses the host transport (required).

## How it works

```
chord (held notes, or the key's progression) → root and chord tones
transport → steps → style's rhythm → pitch choice (root, fifth, octave, passing tones, seeded)
          → gate, swing → note-on and note-off at their frames
```

## Editor

None at first: the generated panel. Later, a piano roll of the current bar.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Transport clock, seeded PRNG | `clock`, `random` | to write (JigBeatGen) |
| Key and scale model, chord recognition from held notes | `scale` | to write |
| MIDI state (held notes) | `midi` | to write |

### Tests and specifications

- Deterministic for the same seed, chords and transport, in any block size.
- Every note is in the current chord or scale (Root style: always the root).
- With chords arriving on MIDI in, a chord change at beat b changes the line from the next
  step after b.
- Every note-on has a note-off, and stopping the transport sends note-offs for anything held.

### Reference

`bassgen` and `ground` in JigDAW.
