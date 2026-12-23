# JigMod: Chorus, Flanger, Phaser

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.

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
| Sync | `sync` | Free, Beat | Free | |
| Rate | `rate_hz` | 0.02 to 20 Hz, logarithmic | 0.8 Hz | Free mode |
| Length | `rate_beats` | 8 bars to 1/32 (nine choices) | 1/4 | Beat mode: one cycle's length |
| Depth | `depth` | 0 to 100% | 50% | |
| Shape | `shape` | Sine, Triangle, Square, Ramp up, Ramp down, Random | Sine | Of the LFO |
| Spread | `spread` | 0 to 180° | 90° | LFO phase difference between left and right |
| Delay | `delay` | 0.5 to 30 ms | 7 ms | Chorus and flanger: the centre delay |
| Voices | `voices` | 1 to 4 | 2 | Chorus only |
| Feedback | `feedback` | −95 to +95% | 0% | Flanger and phaser |
| Stages | `stages` | 2, 4, 6, 8, 12 | 4 | Phaser only |
| Mix | `mix` | 0 to 100% | 50% | Shared Mix stage, with its own default. Chorus, flanger and phaser; tremolo and auto-pan always act in full |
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

One cycle of the LFO's shape, with a dot at the point the module is at now. In every mode
but Auto-pan, and when Spread is above 0, the right side's copy is drawn dashed, offset by
Spread, with its own dot. Auto-pan has one curve, because it does not use Spread. Random has
no fixed shape (a new level each cycle), so it is drawn as the level it holds now.

A sentence gives the shape, the rate (in Hz, or the length of a cycle when locked to the
beat), what the LFO moves in the current mode and by how much, and how far ahead the right
side runs. Below it, Cycle (how far through, in %) and Value (−1 to 1) are text. The curve
is decoration for them. When the system asks for reduced motion the dots are hidden and the
figures carry the position. Every control stays in the host's panel.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| LFO, free or locked to the transport | `lfo` | exists (built with JigFilter) |
| Fractional delay, modulated | `delay::FractionalDelay` | exists |
| First-order allpass cascade, modulatable | in the plugin | twelve states a side; a shared block waits for a second user |
| Sync | in the plugin | as in JigFilter and JigDelay |
| Mix, Output | `stage` | exist |

### Tests and specifications

- Mix 0 is bit-transparent. So is Depth 0 in Tremolo and Auto-pan.
- In Beat mode at 120 BPM, a 1/4 LFO peaks at the same stream position on every beat, across
  block boundaries and after a transport jump.
- Flanger: with no sweep, the notches are at 500, 1500 and 2500 Hz for a 1 ms delay (20 dB
  down at least), and the level between them is the original at a 50% mix.
- Phaser: 2, 4, 6 and 12 stages give 1, 2, 3 and 6 notches.
- Feedback at ±95% stays bounded for 10 s of noise, in the flanger and the phaser.
- Tremolo at Depth 100% reaches silence at the trough, and auto-pan empties each side in turn.
- A synced LFO is the same in blocks of 128 and 64 and after a jump of the transport.
- The `phase` reading is where the LFO is in its cycle, taken at the same sample as
  `position`: 1.25 beats into a 1/4 LFO it is 0.25.
- `tests/jigmod.test.js` holds `ui/curves.js`'s `lfoValue` to `jig_dsp::lfo`, checks that
  the module's value is the drawn shape at the phase it reports, and runs the generated
  editor in a stub frame.

### Reference

- `~/github/downspout/plugins/chorale`, for chorus voicings (including the Juno modes),
  flanger and phaser.
- `~/github/downspout/plugins/infra`, for a beat-locked tremolo.
- `tremolo` in Jiggy.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- All controls stay, in every mode. As a collection-wide convention (`docs/common-ui.md` section 3), a port that only one mode uses says so at the start of its comment ("Flanger and phaser: ..."). If the format gains port visibility, the comments become conditions.
- A chorus's voices are spaced evenly round the cycle, and Spread moves the right side on from
  the left by that angle. With two voices, 180° just swaps them between the sides, so it does
  not widen; the default is 90°.
- The phaser's corner sweeps three octaves each way about 600 Hz at full depth. Auto-pan is a
  balance law (the quieter side is turned down, never the louder up), so the centre is untouched.
