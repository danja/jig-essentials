# JigMod: Chorus, Flanger, Phaser

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

Movement from one LFO, in five forms: chorus (thickening), flanger (a jet-like sweep),
phaser (a softer swirl), tremolo (volume pulsing) and auto-pan (side to side). Its rate can
lock to the song's tempo.

## Quick start

1. Choose a **Mode**.
2. Set **Rate**, or turn on **Sync** and choose a note length.
3. Set **Depth** for how strong the movement is.
4. For flanger and phaser, raise **Feedback** for a more resonant, vocal sweep.
5. Raise **Spread** to move the left and right sides differently, for width.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Mode | `mode` | Chorus, Flanger, Phaser, Tremolo, Auto-pan | Chorus | |
| Sync | `sync` | Free, Beat | Free | Shared Sync stage |
| Rate | `rate_hz` | 0.02 to 20 Hz, logarithmic | 0.8 Hz | Free mode |
| Rate | `rate_beats` | 8 bars to 1/32 | 1/4 | Beat mode |
| Depth | `depth` | 0 to 100% | 50% | |
| Shape | `shape` | Sine, Triangle, Square, Ramp up, Ramp down, Random | Sine | Of the LFO |
| Spread | `spread` | 0 to 180° | 90° | LFO phase difference between left and right |
| Delay | `delay` | 0.5 to 30 ms | 7 ms | Chorus and flanger: the centre delay |
| Voices | `voices` | 1 to 4 | 2 | Chorus only |
| Feedback | `feedback` | −95 to +95% | 0% | Flanger and phaser |
| Stages | `stages` | 2, 4, 6, 8, 12 | 4 | Phaser only |
| Mix | `mix` | 0 to 100% | 50% | Shared Mix stage. Tremolo and auto-pan apply at 100% |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

## Inputs, outputs and latency

- Stereo in, stereo out. Uses the host transport in Beat mode, and the LFO is phase-locked to
  the beat position, so it repeats identically on every pass.
- No latency.

## How it works

```
LFO (shape, rate, phase per side) ─┬→ modulated delay lines (chorus, flanger, with feedback)
                                   ├→ allpass cascade (phaser, with feedback)
                                   └→ gain (tremolo) or pan (auto-pan)
in L/R → the chosen path → mix → output → out L/R
```

## Editor

None at first: the generated panel. Later, the LFO's shape with a playhead.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| LFO, free or locked to the transport | `lfo` | to write |
| Fractional delay, modulated | `delay` | to write |
| First-order allpass cascade, modulatable | `allpass` | to write |
| Sync stage, transport clock | `stage`, `clock` | to write |
| Mix, Output | `stage` | exist |

### Tests and specifications

- Mix 0 is bit-transparent. So is Depth 0 in Tremolo and Auto-pan.
- In Beat mode at 120 BPM, a 1/4 LFO peaks at the same stream position on every beat, across
  block boundaries and after a transport jump.
- Flanger: the comb notches sit at the frequencies the delay predicts, within 2%.
- Phaser: N stages give N/2 notches.
- Feedback at ±95% stays bounded for 60 s of noise.
- Tremolo at Depth 100% reaches silence at the trough.

### Reference

- `~/github/downspout/plugins/chorale`, for chorus voicings (including the Juno modes),
  flanger and phaser.
- `~/github/downspout/plugins/infra`, for a beat-locked tremolo.
- `tremolo` in JigDAW.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- All controls stay, in every mode. As a collection-wide convention (`docs/common-ui.md` section 3), a port that only one mode uses says so at the start of its comment ("Flanger and phaser: ..."). If the format gains port visibility, the comments become conditions.
