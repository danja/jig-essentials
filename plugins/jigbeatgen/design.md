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
5. In the editor's grid, lock a hit you always want (+) or forbid one you never want (×).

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

A grid of eight lanes by sixteen steps, each lane named by its drum (Kick, Snare, Closed hat
and so on, from the style). A filled cell plays in the current bar, and the current step is
outlined, except when the system asks for reduced motion. A sentence below says the bar and
step.

Each cell is left to the pattern, **locked on** (+: it plays in every bar, at full strength,
at any Density above 0) or **forbidden** (×: it never plays). Click a cell, or press Space or
Enter on it, to move it on: pattern, locked, forbidden, pattern. **Clear all locks** puts
every cell back to the pattern. The grid is one Tab stop: the arrow keys move between cells,
and Home and End go to the ends of a lane. Every cell has a name that says its drum, step,
state and whether it plays this bar.

The cells are kept in the plugin's state and saved with the project. The last beat of a fill
is not changed by them. Every other control is in the host's panel.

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
- A locked cell plays in every bar at low Density and high Variation, and a forbidden one never does; every other hit is as the pattern plays it, and Clear all gives the pattern back exactly. Density 0 is silent, locks or not. The fill's last beat is the same with locked cells.
- Editor messages that do not parse (a lane past 8, a step past 16, a value past forbidden, the wrong length) change nothing. The cells survive `save_state` and `load_state`; state saved before the grid (four bytes) still loads, with every cell to the pattern, and cells that do not parse are dropped.
- For every style, the `hits_n` readings are the notes the module played in that bar, lane by lane; `locks_n`, `forbids_n` and `note_n` are the cells and the lane's note.
- `tests/jigbeatgen.test.js` checks the message bytes against `src/lib.rs`, drives cells through the built processor and its state, and runs the generated editor in a stub frame.

### Reference

- `~/github/downspout/plugins/drumgen`, genres and styles.
- `drumgen` in Jiggy.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- No Euclidean style. Euclidean rhythms are a different way of working and go on the Deferred list in `docs/plugins.md` as their own generator.
- Built as planned, with these choices. A pattern is eight lanes (kick, snare, closed hat, open hat, clap, tom, ride, percussion), each sixteen characters: `X` is core, `1` to `9` hits that play at that many tenths of the core's chance, `.` none. A bar of other than sixteen steps repeats the pattern from its start.
- A hit plays if a number from 0 to 1 is below min(1, 2 × its weight × Density). The number comes from a hash of the seed, the lane and the step, which never changes, or, with the chance Variation, of the seed, the bar and the step too, so a bar drifts from the pattern by that much. Nothing depends on what played before.
- Swing delays each odd sixteenth by Swing × half a step (so 66% is the triplet feel).
- Humanise varies velocity only: moving a hit in time would need it to be sent after the block it belongs to, and the shared clock does not do that yet. Weaker (optional) hits are 22% quieter than core hits.
- Latin changes the kit: a side stick plays the 3-2 son clave, the toms are congas, and the ride is a shaker.
- The grid (added 2026-12-22): a cell's state is one byte, kept in the plugin's state after the reroll count, as `L` and 128 bytes, lane by lane. The editor sends `C`, lane, step, value to set a cell and `X` to clear them all, through the shared editor message path (`Plugin::message`). The module reads back the current bar's hits, the locks, the forbids and each lane's note, each lane a 16-bit mask, and the editor draws only those. A locked hit plays at the core's velocity, humanised. A lock on a step past the end of a short bar does nothing.
- Not built: Euclidean patterns (on the Deferred list), swing amounts other than the sixteenth grid.
