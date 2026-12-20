# JigPMix: Probabilistic Mixer

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

An arrangement made by chance. Each part has a probability of playing in each bar (or beat),
so a loop of eight layers becomes a track that brings parts in and out by itself. The chance
is seeded, so a saved project plays back the same way every time.

## Quick start

1. Put it on each part's track. Each instance decides for its own track, and instances that
   share a **Group** and seed make decisions that fit together.
2. Set **Probability** for how often this part plays.
3. Set **Unit** to Bar (or 2 or 4 bars) for arrangement-scale changes, or to Beat for
   stutters.
4. Set **Fade** so parts enter and leave smoothly.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Probability | `probability` | 0 to 100% | 50% | Chance the part plays in each unit |
| Unit | `unit` | Beat, Bar, 2 bars, 4 bars | Bar | |
| Hold | `hold` | 1 to 8 units | 1 | Once a decision is made, keep it for this many units |
| Fade | `fade` | 0 to 500 ms | 20 ms | |
| Group | `group` | 1 to 16 | 1 | Instances in a group share a sequence of chances |
| Rank | `rank` | 1 to 16 | 1 | Within a group: lower ranks drop out first |
| Seed | `seed` | 1 to 65535 | 1 | |
| Reroll | `reroll` | trigger | | |
| Mute when stopped | `stopped_mute` | Off, On | Off | Off passes audio while the transport is stopped |

## Inputs, outputs and latency

- Stereo in, stereo out. Uses the host transport (required).
- No latency.

## How it works

```
transport → unit edges by stream position → decision = hash(seed, group, unit number) vs rank and probability
in L/R → × gain (faded) → out L/R
```

Every decision is a pure function of the seed, the group and the unit number, so jumping,
looping and offline rendering agree.

## Editor

A strip of the next 16 units showing which will play, with the current one highlighted.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Transport clock | `clock` | to write |
| Seeded, counter-based PRNG | `random` | to write |
| Crossfade | `smooth` | to write (equal-gain fade) |

### Tests and specifications

- Probability 100% is bit-transparent. Probability 0% is silent after the fade.
- Decisions are deterministic for a seed, in any block size and after a jump.
- Two instances in one group with ranks 1 and 2: whenever rank 2 plays, rank 1 also plays.
- Fades start exactly at unit edges (by stream position) and take Fade ±1 ms.

### Reference

- `~/github/downspout/plugins/p-mix` (bar-level probability).
- `~/github/downspout/plugins/m-mix` (MIDI gate, Euclidean blocks).
- `dice` in JigDAW (MIDI probability gate).

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- One instance on each track, coordinated by Group and Rank, is the design. A mixer of several inputs would need more inputs than the format gives a plugin.
- No MIDI version. JigDAW's `dice` already gates MIDI by probability.
