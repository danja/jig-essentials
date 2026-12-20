# JigTuner: Tuner

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

A chromatic tuner for any instrument: it shows the nearest note and how many cents sharp or
flat you are. A strobe view shows the finest movements, and a mute option silences the output
so you can tune on stage.

## Quick start

1. Insert it on the instrument's track, and play a single note.
2. Tune until the needle is centred and the display turns green.
3. If your band tunes to something other than A = 440 Hz, set **Reference**.
4. On stage, turn on **Mute** while tuning.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Reference | `reference` | 415 to 466 Hz | 440 Hz | The pitch of A4 |
| Display | `display` | Needle, Strobe | Needle | |
| Mute | `mute` | Off, On | Off | Silences the output |
| Range | `range` | Low (bass), Normal | Normal | Lowers the detector's floor to 25 Hz for bass and low tunings |

## Inputs, outputs and latency

- Stereo in (detected from the mono sum), stereo out, bit-transparent unless Mute is on.
- No latency.

## How it works

```
in → mono sum → pitch detector (YIN) → note, cents, confidence → readings
in → (mute?) → out
```

## Editor

A large note name, the cents offset as a needle or strobe, and the frequency in Hz. All of
these are text as well as graphics, and announced to screen readers when the note changes
(not on every frame). In-tune is shown by a symbol as well as by colour.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Pitch detector (YIN or McLeod), with a confidence | `pitch` | to write. JigTuner is the simplest first user |
| Readings | `Plugin::read` | exists |

JigTuner is the easiest place to build and test the pitch detector, ahead of JigPitch,
JigTune and JigHarmony.

### Tests and specifications

- The audio is bit-transparent with Mute off, and silent with Mute on.
- A sine at any note from E1 (41.2 Hz) to C7 reads the right note and is within 0.5 cent.
- A sawtooth (strong harmonics) reads the fundamental, not an octave above.
- Reference 432 Hz: a 432 Hz sine reads A, 0 cents.
- Silence and noise report low confidence, and no note.

### Reference

None in downspout. The detector follows de Cheveigné and Kawahara (2002), "YIN".
