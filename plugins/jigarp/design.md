# JigArp: Arpeggiator

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.
> "Building notes" is for whoever builds it next.

## What it is for

Turns held chords into rhythmic patterns of single notes, in time with the song. Hold a chord
and it plays the notes in turn: up, down, in the order played, at random, or as repeated
chords.

## Quick start

1. Put it before an instrument, and hold a chord.
2. Choose a **Pattern** and a **Rate**.
3. Set **Octaves** to spread the pattern over more of the keyboard.
4. Turn on **Latch** to keep it playing after you let go.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Pattern | `pattern` | Up, Down, Up-down, Down-up, Order played, Random, Chord | Up | Up-down and Down-up do not repeat their end notes. With Octaves above 1, Chord plays all the held notes on every step, an octave higher on each octave in turn |
| Rate | `rate` | 1/4, 1/8, 1/8T, 1/16, 1/16T, 1/32 | 1/16 | |
| Octaves | `octaves` | 1 to 4 | 1 | The pattern runs through the held notes, then through them an octave up, and so on. Notes above 127 are left out |
| Gate | `gate` | 10 to 200% | 75% | Note length as a share of the step. Above 100% notes overlap |
| Swing | `swing` | 0 to 75% | 0% | |
| Latch | `latch` | Off, On | Off | Keeps playing after the keys are released. A new chord, played when no key is down, replaces it; a key played while one is down is added. Turning Latch off lets go of what is only latched |
| Velocity | `velocity` | As played, Fixed | As played | |
| Seed | `seed` | 1 to 65535 | 1 | For Random: the note at a step is a function of the seed and the step's number |

## Inputs, outputs and latency

- MIDI in and out. Uses the host transport (required). Steps fall on the beat grid, not when
  the chord was pressed. The pedal, pitch bend, pressure and controllers pass through to the instrument as they came; at most sixteen keys are held.
- It has no audio. The headless renderer cannot hear it, so `tests/generators.test.js` plays it, and it is tested with the chords in `src/tests.rs`.
- While the transport is stopped, it free-runs at the last tempo, so it can be played
  without pressing play.

## How it works

```
note-ons and note-offs → held set (in order played) → latch → pattern order × octaves
transport → steps by stream position → next note → gate, swing → note-on and note-off at their frames
```

## Editor

None needed: the generated panel.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Transport clock | `clock` | exists: `steps`, `Driver`, `Notes` |
| MIDI held-note state | in the plugin | an ordered list of 16 (note, velocity, down); latch, order played and the sorted list are built from it |
| Seeded PRNG | `random` | exists |
| Sync stage (Rate) | the plugin's Rate port | six fixed lengths in beats; a shared Sync stage is for the effects that need one |

### Tests and specifications

- Holding C-E-G with Up and 1/16 at 120 BPM gives C, E, G, C… every 6000 frames, exactly, in blocks of 1, 31, 64 and 128. The other rates fall at 24000, 12000, 8000 (1/8T) and 3000 frames; Swing 60% puts every second step 1800 frames late.
- Down is G E C; Up-down gives C E G E C E G…, with no repeated end notes (and over two octaves C E G C' E' G' E' C' G E C); Down-up is its reverse; Order played follows the order the keys were pressed; Chord plays all three, an octave up on the second of two octaves.
- Every note-on is matched by a note-off, and Gate sets the length (50% is 3000 frames); a Gate of 200% ends the note it retriggers first. Releasing all keys with Latch off stops at the next step, with no hanging notes. Latch keeps playing with the keys up, a new chord replaces it, and turning it off lets go.
- Random is deterministic for a seed and a step: another seed differs; starting two beats in plays what playing through to there plays; only held notes are chosen.
- While stopped it plays on a clock of its own from where it was, at the tempo of the last blocks the host played (120 BPM if none); velocity is as played or 100.

### Reference

`~/github/downspout/plugins/arpgen`, which has chord and scale modes.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- No Scale mode. Running scales without held notes is melody generation, which is JigMelGen's job.
- While the transport is stopped, JigArp free-runs at the last tempo (120 BPM if there has been none), so it can be played live. When the transport plays, it locks to the beat grid. This is an exception to the generators' transport-synced rule, because an arpeggiator is played rather than run.
- Built as planned, with these choices. The note at a step depends only on the step's number (from the start of the song, or of the clock it runs on), the held notes and the seed, so a chord change takes effect at the next step and nothing remembers the last note.
- The clock that runs on while stopped carries on from where the song's clock was and is the song's clock again at play (the transport's own position then takes over, and the notes in flight end as usual).
- Output is on the channel of the last key played.
- Not built: a Scale pattern, the editor (the generated panel is used), per-step rests, and sustain pedal as latch (the pedal goes through to the instrument).
