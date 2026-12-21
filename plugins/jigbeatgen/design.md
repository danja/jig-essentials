# JigBeatGen: Rhythm Generator

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.
> "Building notes" is for whoever builds it next.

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
| Density | `density` | 0 to 100% | 50% | How many hits. 0 is silent; from 50% the core pattern always plays; 100% adds every optional hit that is at least half as likely as the core |
| Variation | `variation` | 0 to 100% | 25% | How much each bar differs from the pattern |
| Fill | `fill` | Off, every 4, 8, 16 bars | every 8 | A fill on the last bar of the phrase |
| Swing | `swing` | 0 to 75% | 0% | Delays the off-beat sixteenths |
| Humanise | `humanise` | 0 to 100% | 10% | Varies how hard each hit is, by up to ±24 at 100%. Timing is not varied |
| Seed | `seed` | 1 to 65535 | 1 | The pattern's identity |
| Reroll | `reroll` | trigger | | Picks a new pattern. The project saves how many times it was pressed, and the Seed stays as set |
| Channel | `channel` | 1 to 16 | 10 | The MIDI channel it writes on |

## Inputs, outputs and latency

- MIDI out on the GM drum map. Uses the host transport (required).
- While the transport is stopped it plays nothing, and a stop or a jump ends every note it holds.
- It has no audio. The headless renderer cannot hear it, so `tests/generators.test.js` plays it instead and reads its MIDI.

## How it works

```
transport beat → step position (by stream position, sixteenths) → style's pattern for this bar
  → density and variation (seeded by seed, bar number and step) → fills → swing and humanise
  → note-on and note-off at their frames
```

Every choice is a pure function of the seed, the bar number and the step. Looping, jumping or
rendering offline plays exactly the same notes.

## Editor

None yet: the generated panel. The readings `bar` and `step` say where it is. A grid of the current bar, and clicking a cell to lock or forbid a hit, are not built.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Transport clock (step edges by stream position) | `clock` | exists: `steps` finds each step's frame, `Follow` sees starts, stops and jumps, `Notes` owes note-offs and sends in frame order, `Driver` is all of that around a generator |
| Seeded, counter-based PRNG (a hash of seed, bar and step) | `random` | exists: `hash`, `chance`, `below` |
| MIDI out | `Io::midi.send` | exists |
| Style tables | `styles.rs` in the plugin | exists: eight lanes of sixteen characters for each of the seven styles |

### Tests and specifications

- The same seed and transport give the same messages, frame for frame, in blocks of 1, 17, 64, 100 and 128; a jump to bar 3 plays what bar 3 plays; a loop back to the start plays bar 1 again; another seed is another beat.
- At 120 BPM, every note falls on a multiple of 6000 frames, exactly, with Swing 0; with Swing 60% every odd sixteenth is exactly 1800 frames late.
- Every note-on has a note-off and no note is on twice. Stopping the transport in the middle of a bar sends note-offs for everything held; nothing plays while stopped. Odd bar lengths (0 to 7 beats) and tempos from 1 to 960 BPM send well-formed messages and hang nothing.
- Density 0 produces no notes, and Density 100% produces every core hit of every style, in every bar, even at Variation 100%.
- With Variation 0 every bar is the same; with 100 they differ. More density is more notes. Humanise 0 gives the same strength to each core hit; 100 varies it by 10 or more. A fill replaces the last beat of the last bar of the phrase with a roll on the snare and toms (the hats stop) and puts a crash on the next bar's first step; Fill Off has no crash. Reroll changes the pattern, and the count survives `save_state` and `load_state`.

### Reference

- `~/github/downspout/plugins/drumgen`, genres and styles.
- `drumgen` in JigDAW.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- No Euclidean style. Euclidean rhythms are a different way of working and go on the Deferred list in `docs/plugins.md` as their own generator.
- Built as planned, with these choices. A pattern is eight lanes (kick, snare, closed hat, open hat, clap, tom, ride, percussion), each sixteen characters: `X` is core, `1` to `9` hits that play at that many tenths of the core's chance, `.` none. A bar of other than sixteen steps repeats the pattern from its start.
- A hit plays if a number from 0 to 1 is below min(1, 2 × its weight × Density). The number comes from a hash of the seed, the lane and the step, which never changes, or, with the chance Variation, of the seed, the bar and the step too, so a bar drifts from the pattern by that much. Nothing depends on what played before.
- Swing delays each odd sixteenth by Swing × half a step (so 66% is the triplet feel).
- Humanise varies velocity only: moving a hit in time would need it to be sent after the block it belongs to, and the shared clock does not do that yet. Weaker (optional) hits are 22% quieter than core hits.
- Latin changes the kit: a side stick plays the 3-2 son clave, the toms are congas, and the ride is a shaker.
- Not built: the grid editor, locking or forbidding a hit, Euclidean patterns (on the Deferred list), swing amounts other than the sixteenth grid.
