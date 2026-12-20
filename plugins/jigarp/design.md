# JigArp: Arpeggiator

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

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
| Pattern | `pattern` | Up, Down, Up-down, Down-up, Order played, Random, Chord | Up | Up-down does not repeat its end notes |
| Rate | `rate` | 1/4, 1/8, 1/8T, 1/16, 1/16T, 1/32 | 1/16 | |
| Octaves | `octaves` | 1 to 4 | 1 | |
| Gate | `gate` | 10 to 200% | 75% | Note length as a share of the step. Above 100% notes overlap |
| Swing | `swing` | 0 to 75% | 0% | |
| Latch | `latch` | Off, On | Off | Keeps playing after the keys are released, until a new chord |
| Velocity | `velocity` | As played, Fixed | As played | |
| Seed | `seed` | 1 to 65535 | 1 | For Random |

## Inputs, outputs and latency

- MIDI in and out. Uses the host transport (required). Steps fall on the beat grid, not when
  the chord was pressed.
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
| Transport clock | `clock` | to write |
| MIDI held-note state | `midi` | to write |
| Seeded PRNG | `random` | to write |
| Sync stage (Rate) | `stage` | to write |

### Tests and specifications

- Holding C-E-G with Up and 1/16 at 120 BPM gives C, E, G, C… every 6000 frames, exactly, in
  any block size.
- Up-down gives C E G E C E G…, with no repeated end notes.
- Every note-on is matched by a note-off. Releasing all keys with Latch off stops at the next
  step, with no hanging notes.
- Random is deterministic for a seed.

### Reference

`~/github/downspout/plugins/arpgen`, which has chord and scale modes.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- No Scale mode. Running scales without held notes is melody generation, which is JigMelGen's job.
- While the transport is stopped, JigArp free-runs at the last tempo (120 BPM if there has been none), so it can be played live. When the transport plays, it locks to the beat grid. This is an exception to the generators' transport-synced rule, because an arpeggiator is played rather than run.
