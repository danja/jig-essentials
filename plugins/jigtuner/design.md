# JigTuner: Tuner

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.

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
| Range | `range` | Low (bass), Normal | Normal | Low lowers the lowest note found from 31 Hz to 23 Hz, for bass and low tunings |

## Inputs, outputs and latency

- Stereo in (detected from the mono sum), stereo out, bit-transparent unless Mute is on.
- No latency.

## How it works

```
in → mono sum → two YIN detectors (12 kHz and 8 kHz) → the one in charge → refiner at the full rate → note, cents, confidence → readings
in → (mute?) → out
```

## Editor

A large note name, the cents offset as a needle or strobe, and the frequency in Hz. All of
these are text as well as graphics, and announced to screen readers when the note changes
(not on every reading). In tune (within 5 cents) is shown by a tick and the words as well as
by colour. The strobe's pattern turns by an amount that grows with the offset and stands still
in tune.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Pitch detector (YIN), with a confidence | `pitch::Yin` | exists (built with JigHarmony) |
| Fine pitch from a coarse one | `pitch::Refiner` | built here: a full-rate difference search with exact three-point interpolation for a sinusoid |
| Readings | `Plugin::read` | exists |

The coarse detector is accurate to a few cents, and a tuner needs half a cent, so the refiner
looks a few samples either side of the coarse period at the full rate. Two detectors work at
different rates: the 8 kHz one has the long lags that reach 31 Hz (23 Hz in Low range), but
mistakes a high note for an octave below; the 12 kHz one is right above 60 Hz.

### Tests and specifications

- The audio is bit-transparent with Mute off (and again after Mute is turned off), and silent with Mute on.
- A sine from E1 to C7 (a note every major third, each a few cents off true on purpose) reads the right note and its offset within 0.5 cent. The refiner alone is within 0.3 cent from 41 Hz to 2093 Hz (a `pitch.rs` test). Low range finds a 25 Hz sine within 0.2 Hz.
- A sawtooth (strong harmonics) at 82, 196 and 330 Hz reads the fundamental within 3 cents.
- Reference 432 Hz: a 432 Hz sine reads A, 0 cents.
- Silence and noise report low confidence, and no note. A note stays on the display for 300 ms after the sound stops, and is then cleared.

### Reference

None in downspout. The detector follows de Cheveigné and Kawahara (2002), "YIN".
- Readings are the note (MIDI number, −1 for none), cents, Hz and confidence, so the tuner
  has no meters; its editor is the display.
- The tuner's frequency floor is 31 Hz in Normal range, not 25: the design said Low range goes to 25, and
  E1 at 41.2 Hz must be found in Normal, so Normal goes a little below E1 and Low a little
  below the 5-string bass's B0 (30.9 Hz).
- Not built: a tuning-preset list for instruments (guitar, bass strings). The chromatic display
  covers them.
