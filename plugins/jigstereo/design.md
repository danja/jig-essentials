# JigStereo: Stereo Enhancer

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.

## What it is for

Shapes the stereo image of a track or mix. It can widen or narrow it, make the bass mono so
it translates to clubs and phones, balance and rotate it, and give a mono source width it
never had. A correlation meter warns when the result will lose too much in mono.

## Quick start

1. Set **Bass mono** to 120 Hz on a mix, so everything below it is mono.
2. Raise **Width** to widen, and watch the correlation meter. Below 0 means parts will
   cancel in mono.
3. For a mono source (a single vocal, a mono synth), raise **Spread** to give it width that
   still sums to the original in mono.
4. Use **Rotation** to move the whole image left or right without narrowing it.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Width | `width` | 0 to 200% | 100% | Side level: 0% is mono, 100% unchanged |
| Bass mono | `bass_mono` | 20 to 300 Hz | 20 Hz (off) | Everything below is made mono |
| Balance | `balance` | −100 to +100% | 0% | |
| Rotation | `rotation` | −45° to +45° | 0° | Turns the image without changing its width |
| Spread | `spread` | 0 to 100% | 0% | Decorrelates a mono source with allpass filters, keeping its mono sum |
| Spread mode | `spread_mode` | Allpass, Haas | Allpass | Haas delays the right side by up to 20 ms (Spread is the amount). It is wider but not mono-safe |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

## Inputs, outputs and latency

- Stereo in, stereo out. No latency: the crossovers are allpass-compensated, so they need no
  alignment.

## How it works

```
in L/R → spread (allpass pair or Haas) → M/S → width → bass mono (LR4 split of the side)
       → rotation → balance → output → out L/R
```

## Editor

A goniometer of what leaves the plugin: mono is a vertical line, a wide sound fills the diamond,
and one out of phase lies flat. It is sized to fit, so it shows shape and not level. A sentence
below it says the shape. Correlation (−1 to +1) and balance (which side is louder, in dB) follow
as text, with a warning when the correlation is negative. Under reduced motion the picture is
hidden and the words stay.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Stereo frame (M/S) | `stage::StereoFrame` | exists |
| 2x2 matrix (width, balance, rotation) | in the plugin | written inline (a few lines); JigUtil's has not been moved, since the two differ in their laws |
| LR4 crossover (bass mono) | `crossover` | exists |
| Allpass chains (decorrelation) | six `Biquad::set_allpass` in series | in the plugin |
| Delay (Haas) | `CrossfadeDelay` | whole samples, crossfaded |
| Correlation | in the plugin | a 300 ms one-pole on L·R, L² and R², as in JigMeter |
| Output | `stage::Output` | exists |

### Tests and specifications

- Defaults are bit-transparent.
- Width 0% gives L = R exactly.
- Bass mono at 120 Hz: an out-of-phase pair is down 24 dB or more at 60 Hz (a fourth-order
  split is 24 dB down an octave below its corner) and within 0.5 dB at 1 kHz; a centred bass
  is untouched.
- Spread (Allpass) on a mono input: the mono sum of the output equals the input within
  0.1 dB across 20 Hz to 20 kHz.
- Rotation +45° moves a centred source fully into one channel.
- The correlation reading is +1 for a mono input and −1 for an inverted pair.

### Reference

- `~/github/downspout/plugins/splay`, for rotation and the correlation meter.
- `~/github/downspout/plugins/spense`, for allpass dispersion.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- The first version has a correlation meter and a left/right balance meter, both from readings. The goniometer (added 2026-12-22, shared with JigMeter) needed no change to the format: 64 sample pairs from the last tenth of a second travel in the readings, which is enough for a shape.
- Spread (Allpass) adds a filtered copy of the mid to the side, so L + R is always exactly
  what it was: the mono sum is kept by construction, not by measurement. It works on a
  stereo source too, as extra width.
- Haas delays only the right channel, whole samples, crossfaded when the amount changes.
- Rotation turns the left/right pair by an angle, so a centred sound at 45° is in one channel,
  at 1.41 times its level. Balance only ever turns a side down.
- A change of Width, Spread, Rotation or Balance glides over 20 ms. Anything not changed from
  its default takes a direct path, which is why the defaults are bit-transparent.
