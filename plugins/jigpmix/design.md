# JigPMix: Probabilistic Mixer

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.
> "Building notes" is for whoever builds it next.

## What it is for

An arrangement made by chance. Each part has a probability of playing in each bar (or beat),
so a loop of eight layers becomes a track that brings parts in and out by itself. The chance
is seeded, so a saved project plays back the same way every time.

## Quick start

1. Put it on each part's track. Each instance decides for its own track, and instances that
   share a **Group** and seed make decisions that fit together.
2. For ordered dropouts, match **Probability**, **Unit**, **Hold**, **Seed**, **Group** and the reroll count. Set a different **Rank** on each track. Match **Fade** for aligned transitions.
3. Set **Unit** to Bar (or 2 or 4 bars) for arrangement-scale changes, or to Beat for
   stutters.
4. Set **Fade** so parts enter and leave smoothly.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Probability | `probability` | 0 to 100% | 50% | Chance at Rank 1. 100% does not touch the sound at all (bit for bit) |
| Unit | `unit` | Beat, Bar, 2 bars, 4 bars | Bar | |
| Hold | `hold` | 1 to 8 units | 1 | Once a decision is made, keep it for this many units |
| Fade | `fade` | 0 to 500 ms | 20 ms | |
| Group | `group` | 1 to 16 | 1 | Instances in a group share a sequence of chances |
| Rank | `rank` | 1 to 16 | 1 | A part of rank r plays with probability p raised to r, where p is Probability divided by 100. At 50%, ranks 1 and 2 play 50% and 25% of units on average. Different probabilities can reverse that order. |
| Seed | `seed` | 1 to 65535 | 1 | |
| Reroll | `reroll` | trigger | | A new sequence of chances. Press it on every part of a group, or they stop agreeing. The project saves how many times it was pressed |
| Mute when stopped | `stopped_mute` | Off, On | Off | Off passes audio while the transport is stopped |

## Inputs, outputs and latency

- Stereo in, stereo out. Uses the host transport (required). Without a transport it passes the sound, or mutes if Mute when stopped is on.
- No latency.

## How it works

```
transport → unit edges by stream position → decision = hash(seed, group, unit number) vs rank and probability
in L/R → × gain (faded) → out L/R
```

Every decision is a pure function of the seed, the group and the unit number, so jumping,
looping and offline rendering agree.

## Editor

The generated panel has readings for `playing` and the zero-based `unit`. Unit follows playback even at 100% probability. A strip of the next 16 units showing which will play, with the current one highlighted, is not built.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Transport clock | `clock` | exists, but not used: the unit of each frame is `floor(beat / unit)` in the plugin, found at every frame |
| Seeded, counter-based PRNG | `random` | exists: `chance(seed, group, unit)` |
| Crossfade | in the plugin | a linear gain ramp, not an equal-power fade: it is a fade to and from silence, not between two sounds |

### Tests and specifications

- Probability 100% is bit-transparent (noise in is the same noise out, playing or stopped). Probability 0% is silent after the fade: the first frame is 1 − 1/960 and everything after 1500 frames is exactly 0.
- Decisions are deterministic for a seed, in blocks of 1, 33 and 128, bar 14 jumped to is bar 14 played through, and a loop plays the same bars again; another seed is another pattern. 10, 30, 50 and 80% of 4000 units play, within 3 to 4 points.
- Ranks 1, 2 and 3 in one group: whenever rank 3 plays, rank 2 does, and rank 1; each plays less often than the one before; another group has its own chances; at 100% they all play.
- Hold 4 keeps each choice for four bars; Unit 2 bars changes at every second bar; a beat unit changes within a bar; in 3/4 the levels change only at multiples of 72000 frames.
- Fades start exactly at unit edges (by stream position) and take Fade: with Fade 100 ms the level is at its old value on the frame before the edge, one step off on the edge, half way after 50 ms and at its new value 100 ms on, falling and rising.
- Mute when stopped Off passes the sound (exactly) while stopped; On is silent after the fade. Extreme settings, tempos from 20 to 400 BPM, bars of 0 to 7 beats, and song positions from −10 to 10⁹ beats are finite and under 1. Reroll changes the pattern and is saved.

### Reference

- `~/github/downspout/plugins/p-mix` (bar-level probability).
- `~/github/downspout/plugins/m-mix` (MIDI gate, Euclidean blocks).
- `dice` in JigDAW (MIDI probability gate).

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- One instance on each track, coordinated by Group and Rank, is the design. A mixer of several inputs would need more inputs than the format gives a plugin.
- No MIDI version. JigDAW's `dice` already gates MIDI by probability.
- Built as planned, with these choices. A part of rank r plays in a unit if its chance (a hash of the seed, reroll count, group and the unit's choice number) is below Probability to the r. The hold slot of a unit is its number divided by Hold, so a choice is held across Hold units that start at a multiple of Hold.
- The unit of a frame is found at every frame from the transport's beat at the block's first frame, so an edge that falls on a frame is on that frame; the gain is a linear ramp over Fade, from the edge.
- Not built: the strip editor, MIDI (JigDAW's `dice` gates MIDI), several inputs in one plugin (one instance on each track is the design), and Euclidean units.
