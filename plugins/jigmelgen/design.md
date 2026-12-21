# JigMelGen: Melody Generator

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.
> "Building notes" is for whoever builds it next.

## What it is for

Writes melodic lines as MIDI, in a key and in time. The phrases have shape: they repeat and
develop motifs, and come to rest on stable notes at phrase ends. Use it to find ideas or as a
generative part.

## Quick start

1. Route its MIDI output to an instrument.
2. Set **Key**, **Scale** and the range (**Low note** to **High note**).
3. Set **Density** and **Repetition**: higher repetition gives a catchier, more motif-based
   line.
4. Press **Reroll** until you hear something you like. The seed keeps it.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Key | `key` | C to B | C | |
| Scale | `scale` | Major, Minor, Dorian, Mixolydian, Pentatonic, Blues, Harmonic minor | Major | |
| Harmony from | `harmony` | Key, MIDI in | Key | Strong beats (the first step of each beat) are pulled to the nearest tone of the chord within two scale steps. MIDI in: the chord held on MIDI in (its lowest key is the root). Key, or MIDI in with nothing held: a four-chord progression of the key, one chord to the bar (I, vi, IV, V) |
| Low note | `low` | C1 to C7 (24 to 96) | C4 (60) | The lowest note it plays. If Low is above High, they swap |
| High note | `high` | C1 to C7 | C6 | |
| Density | `density` | 0 to 100% | 50% | |
| Repetition | `repetition` | 0 to 100% | 50% | How often a bar of the phrase has the phrase's motif again, moved a scale step or two (a sequence), rather than a new one |
| Leap | `leap` | 0 to 100% | 30% | How often the line jumps rather than steps |
| Phrase | `phrase` | 1, 2, 4, 8 bars | 4 | |
| Seed | `seed` | 1 to 65535 | 1 | |
| Reroll | `reroll` | trigger | | A new melody. The project saves how many times it was pressed |
| Channel | `channel` | 1 to 16 | 1 | |

## Inputs, outputs and latency

- MIDI in (optional harmony) and out. Uses the host transport (required). Only note on, off and all-notes-off are read from MIDI in, and nothing is passed through.
- It has no audio, so `tests/generators.test.js` plays it.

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
| Transport clock, seeded PRNG | `clock`, `random` | exist |
| Key and scale model, chords | `scale`, `chord` | exist; `chord::Chord` is the chord held, or one of the key's progression |
| MIDI state | in the plugin | a 128-bit set of held keys |

### Tests and specifications

- Deterministic for the same seed and transport, in blocks of 1, 29, 100 and 128, and bar 6 jumped to is bar 6 played through; another seed is another melody.
- Every note is in the scale and within Low to High, for all seven scales in the key of D♯, with ranges of three octaves, one, two and a major third (55 to 59) and Leap at 80%; a range given backwards plays inside it, at bars of 1, 3, 5 and 8 beats.
- The last note of each phrase is the tonic, the third (minor or major, whichever the scale has) or the fifth, for all seven scales and all four phrase lengths. At Density 100, strong beats over a held C major chord are always C, E or G. Leap 100% makes the average jump over 1.5 times Leap 0's.
- Repetition 100%: every bar of a phrase has the first bar's rhythm (and a two-bar phrase's two halves share it); at 0% they differ. Density 0 is silent and more density is more notes; every note-on has a note-off and a stop hangs nothing; Reroll changes the melody and is saved.

### Reference

`melgen`, `markov`, `sprout` and `counterpointer` in JigDAW.
- Built as planned, with these choices. A bar's rhythm is a function of its motif alone (a note starts on a step if a hash of the motif and the step is below min(1, 2 × weight × Density), with weights 1 for the first step, 0.9 for a beat, 0.55 for an eighth and 0.25 for a sixteenth), so a repeat has the same rhythm without remembering it.
- A motif's pitches are a walk through the scale from a starting note near the middle of the range: each step is a scale step or two (or, with the chance Leap, a leap of two to four), with a pull back towards the middle, bouncing off the ends of the range. A repeat is the same walk moved by 0, 1, -1 or 2 scale steps.
- A note lasts until the next one starts, less 8% (a phrase's last note until the end of its bar), so the line is legato, not a staccato of gates.
- Velocity is 80 to 89, 14 more on the beat.
- Not built: Phrase lengths other than 1, 2, 4 and 8 bars, a rest-only bar, melodic contour shapes (arch, wave), call and response, and the editor.
