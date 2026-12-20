# JigBeatGen: Rhythm Generator

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

Writes drum patterns as MIDI, in time with the song, for any drum instrument (JigDrum, JigGM
or a sampler). Choose a style and how busy it should be, and it plays a pattern that varies
from bar to bar. The variations are seeded, so the same project always plays the same beat.

## Quick start

1. Route its MIDI output to a drum instrument.
2. Choose a **Style** and press play.
3. Raise **Density** for a busier pattern, and **Variation** for more change between bars.
4. Press **Reroll** for a new seed when you want a different pattern.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Style | `style` | Rock, Funk, House, Techno, Hip-hop, Breakbeat, Latin | Rock | |
| Density | `density` | 0 to 100% | 50% | How many hits |
| Variation | `variation` | 0 to 100% | 25% | How much each bar differs from the pattern |
| Fill | `fill` | Off, every 4, 8, 16 bars | every 8 | A fill on the last bar of the phrase |
| Swing | `swing` | 0 to 75% | 0% | Delays the off-beat sixteenths |
| Humanise | `humanise` | 0 to 100% | 10% | Velocity and timing variation |
| Seed | `seed` | 1 to 65535 | 1 | The pattern's identity |
| Reroll | `reroll` | trigger | | Picks a new seed |
| Channel | `channel` | 1 to 16 | 10 | The MIDI channel it writes on |

## Inputs, outputs and latency

- MIDI out on the GM drum map. Uses the host transport (required).
- While the transport is stopped it plays nothing.

## How it works

```
transport beat → step position (by stream position, sixteenths) → style's pattern for this bar
  → density and variation (seeded by seed, bar number and step) → fills → swing and humanise
  → note-on and note-off at their frames
```

Every choice is a pure function of the seed, the bar number and the step. Looping, jumping or
rendering offline plays exactly the same notes.

## Editor

A grid of the current bar, one row for each drum, showing the hits as they play. Later,
clicking a cell to lock or forbid that hit.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Transport clock (step edges by stream position) | `clock` | to write. The generators are its main users |
| Seeded, counter-based PRNG (a hash of seed, bar and step) | `random` | to write |
| MIDI out | `Io::midi.send` | exists |
| Style tables | the plugin | to write |

### Tests and specifications

- The same seed and transport give the same notes, frame for frame, in any block size, and
  after a jump back to bar 1.
- At 120 BPM, a sixteenth note falls every 6000 frames, ±0, with Swing 0.
- Every note-on has a note-off. Stopping the transport sends note-offs for anything held.
- Density 0 produces no notes, and Density 100% produces at least the style's core pattern.

### Reference

- `~/github/downspout/plugins/drumgen`, genres and styles.
- `drumgen` in JigDAW.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- No Euclidean style. Euclidean rhythms are a different way of working and go on the Deferred list in `docs/plugins.md` as their own generator.
