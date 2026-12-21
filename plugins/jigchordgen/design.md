# JigChordGen: Chord Generator

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.
> "Building notes" is for whoever builds it next.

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
| Mode | `mode` | Progression, Voice | Progression | Progression writes the chords. Voice plays the chord of the key built on the lowest key held (the nearest degree of the scale, if it is not on the scale), and is silent with nothing held |
| Key | `key` | C to B | C | |
| Scale | `scale` | Major, Minor, Dorian, Mixolydian, Harmonic minor | Major | Chords are built on the scale's own notes (every other note from the degree), so every note is in the scale |
| Chord length | `length` | 1/2, 1, 2 bars | 1 bar | Progression |
| Adventure | `adventure` | 0 to 100% | 50% | 0% keeps to common progressions, and each phrase of four chords starts and ends on the tonic. Higher: each move may go to any other degree, with that chance; and the fourth chord comes home with the chance of the rest |
| Complexity | `complexity` | Triads, Sevenths, Extended | Triads | |
| Voice leading | `voice_leading` | 0 to 100% | 70% | The chance that a chord takes the inversion (of the bass notes it can have above the Low note) that moves the notes least from the chord before. Otherwise root position. The first chord of a phrase is always in root position |
| Spread | `spread` | Close, Open, Drop 2 | Close | Close stacks the tones up from the bass. Open lifts the second and fourth notes an octave. Drop 2 drops the second note from the top an octave |
| Low note | `low` | C2 to C5 (36 to 72) | C3 (48) | Lowest voice: no note is below it, and the bass is within an octave above it |
| Rhythm | `rhythm` | Held, Quarters, Eighths, Stabs | Held | Held: the chord for its whole length. Quarters and Eighths: on each beat or half-beat. Stabs: on steps 1, 4, 7 and 11 of each bar of sixteen, 2.4 steps long |
| Seed | `seed` | 1 to 65535 | 1 | |
| Reroll | `reroll` | trigger | | A new progression. The project saves how many times it was pressed |
| Channel | `channel` | 1 to 16 | 1 | |

## Inputs, outputs and latency

- MIDI in (Voice mode only: Progression mode does not read it) and out. Uses the host transport
  (required).
- It has no audio, so `tests/generators.test.js` plays it, with a held chord.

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
| Key and scale model, chord spelling | `scale` | exists; the chords are `scale::note` at the degree, plus two, four (six, eight) |
| Transport clock, seeded PRNG | `clock`, `random` | exist |
| MIDI state | in the plugin | a 128-bit set of held keys; `voicing.rs` holds the placement of chords |

### Tests and specifications

- Deterministic for the same seed and transport, in blocks of 1, 41 and 128, and bar 10 jumped to is bar 10 played through, voicing included (a chord's voicing is worked out from the start of its phrase); another seed is another progression.
- Every chord tone is in the scale, for all five scales, all three complexities, three seeds at Adventure 100% in the key of F♯, and each chord has three, four or five notes. (Complexity does not use chromatic extensions.)
- Voice leading 100%: total voice movement between consecutive chords of a phrase is no greater than for any other inversion of the next chord, for each Spread and each Complexity; over 24 chords it is less on the whole than with Voice leading 0%, which plays root position with the bass at least at Low. Low is the lowest note at four settings and three Spreads.
- Spread: Open and Drop 2 are wider than Close. Rhythm: 4, 16, 32 and 16 chords in four bars for Held, Quarters, Eighths and Stabs; Chord length 1/2 and 2 bars give 8 and 2 in four; Held ends just before the next chord; every note-on has an off, and a stop hangs nothing.
- Voice mode: nothing held is silent; C held gives 48, 52, 55; D held gives D minor (50, 53, 57); a key off the scale plays a chord of the nearest degree; with Voice leading 100% C after F moves the notes by 5 or less.
- Adventure 0%: every phrase of four chords starts and ends on the tonic, for 19 seeds, and the chords that appear include I, IV and V. Reroll changes the progression and is saved.

### Reference

- `~/github/downspout/plugins/harmonic-atlas`, for voice leading.
- `cadence` in JigDAW.
- Built as planned, with these choices. A phrase is four chords. The first is always the tonic. Each next chord is a move from a weighted graph of common moves (I to IV, vi or V; IV to V, I or ii; and so on), unless Adventure sends it anywhere else; the fourth goes home to the tonic unless Adventure says to wander. The chord is chosen by a hash of the seed, phrase and place in the phrase, never by what was played, so a loop or a jump plays the same chords.
- Voice mode uses the voice leading from the last chord it played, so it depends on what was played (a jump does not matter, because Voice mode is played).
- The mode's Chord length, Adventure and Seed do nothing in Voice mode, and the rhythm's chord length is a bar.
- Not built: root notes setting the progression's chords in Progression mode (the design's first idea), chromatic extensions, inversions the bass cannot reach within an octave of Low, and the editor.
