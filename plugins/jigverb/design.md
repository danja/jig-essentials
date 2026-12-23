# JigVerb: Reverb

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.

## What it is for

Puts a sound in a space: a small room, a hall, a plate, or something that never existed. It is
algorithmic, so every part can be shaped and nothing needs loading. It suits sends and the
master bus alike.

## Quick start

1. Choose a **Character**: Room, Hall or Plate.
2. Set **Decay** for how long the tail lasts, and **Size** for how big the space sounds.
3. Add **Pre-delay** (10 to 40 ms) to keep the dry sound clear of the reverb.
4. Lower **Damping** for a brighter tail, or raise it for a darker, more natural one.
5. Raise **Shimmer** for a glow that climbs in octaves. It suits a long Decay.
6. On a send, set **Mix** to 100%.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Character | `character` | Room, Hall, Plate | Hall | Sets the network's delays, diffusion and low-frequency decay |
| Size | `size` | 0 to 100% | 50% | Scales the space |
| Decay | `decay` | 0.1 to 30 s, logarithmic | 2 s | RT60 at mid frequencies |
| Damping | `damping` | 0 to 100% | 40% | How much faster the highs die |
| Pre-delay | `predelay` | 0 to 250 ms | 15 ms | |
| Early / late | `early_late` | 0 to 100% | 50% | Balance of early reflections and tail |
| Modulation | `modulation` | 0 to 100% | 20% | Movement in the tail. It avoids metallic ringing |
| Width | `width` | 0 to 150% | 100% | Of the wet signal |
| Low cut | `low_cut` | 20 to 500 Hz, logarithmic | 60 Hz | On the wet signal. At 20 Hz it is off |
| High cut | `high_cut` | 1 to 20 kHz, logarithmic | 14 kHz | On the wet signal. At 20 kHz it is off |
| Freeze | `freeze` | Off, On | Off | Holds the tail indefinitely |
| Mix | `mix` | 0 to 100% | 25% | Shared Mix stage, with its own default |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |
| Shimmer | `shimmer` | 0 to 100% | 0% | Feeds the tail back in an octave higher, again and again. 0% is off |

## Inputs, outputs and latency

- Stereo in, stereo out. No latency: the dry path is untouched. `tailFrames` covers the
  longest Decay. High Shimmer with a long Decay outlasts it: each octave feeds the next, so
  the slowest settings tried lost only 21 dB in 25 s where Decay alone would lose 50.

## How it works

```
in → pre-delay → input diffuser (8-channel Hadamard, 4 steps) ─┬→ early reflections ─┐
                                                               └→ FDN (8 lines, modulated,
                                                                  shelf damping per line) ─┴→ width → cuts → mix
```

The design follows Geraint Luff's "Let's write a reverb" (Signalsmith Audio, 2021).

## Editor

A plot of decay time against frequency: how long the tail takes to fall by 60 dB, from
Character, Size, Decay and Damping, on a logarithmic time axis. The ends outside the Low cut and
High cut are shaded, since those turn the reverb down without changing its decay. Below it, a
sentence, the times at 125 Hz, 1, 4 and 10 kHz as text, and the level of the reverb. Freeze
draws the tail as held. Shimmer lengthens the tail by an amount the plot does not show, and the
sentence says so. The plot is for looking at: every control is in the host's panel.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Hadamard diffuser, FDN, modulated lines | in the plugin | written inline; a shared `reverb` block waits for a second plugin that wants it (JigIR's tail does not) |
| Fractional delay | `delay::FractionalDelay` | exists |
| Shelf damping in the loop | `biquad` or `eq` | exists |
| LFO | sines in the plugin | as in JigDelay |
| Octave shift for Shimmer | `shift::LiveShifter` | exists; gained `init_window` for the longer window |
| Mix, Output | `stage` | exist |

The delay memory is fixed-size and zeroed, sized for Size 100% at 96 kHz.

### Tests and specifications

- Mix 0 is bit-transparent.
- (As built, in `plugins/jigverb/src/tests.rs`.) Pre-delay holds the reverb back, and the early
  reflections arrive before the late field.
- The measured RT60 (from the Schroeder integral of an impulse response, damping off) is within
  15% of Decay, for Decay 0.5, 2 and 8 s. Damping is
  tested by the highs dying five times faster at 80%.
- With damping on, the decay in bands at 500 Hz, 1, 4 and 10 kHz is within 20% of the curve the
  editor draws, for all three characters and at 48 and 96 kHz (`tests/jigverb.test.js`).
- Shimmer at 0% is off: the output was compared once, sample for sample, with the build before
  it was added. At 100% the octaves above a burst rise by more than 20 dB. With the longest
  Decay it stays bounded under steady noise, and dies when the input stops.
- Freeze holds the tail's RMS within 1.5 dB over 4 s (modulation off; the lines are whole
  samples, so nothing is lost to interpolation. With modulation on, a little of the highs is).
- The left and right impulse responses correlate below 0.3 at Width 100%.
- Silence in gives silence out once the tail has decayed. No denormal stall.

### Reference

- `~/github/downspout/plugins/lightverb`, a minimal FDN.
- `~/github/downspout/plugins/heavyverb`, an FDN with Luff's diffuser.
- `cascade` in Jiggy, a plate.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- Shimmer (added 2026-12-22) is the only special effect. Swell, ducking and gating are left to
  JigGate and JigDuck after the reverb.
- Shimmer's return is cut below 150 Hz (an octave above 0 Hz is 0 Hz, so the lows would never
  climb out) and steeply above 6 kHz before the shift. Reading at double speed folds a third of
  the sample rate onto itself, and without that filter a long Decay ran away at 16 kHz.
- Shimmer's return is also turned down as the network's own gain rises, and soft-limited, so no
  setting can make it grow without end. The choice of an octave only is deliberate for now.
- No presets in the first version. Character gives four starting points. Presets can come later as an editor action that sends ordinary parameter values, as Jiggy's other plugins do.
- The input is scaled by sqrt(1 − g²), g being the mean loop gain, so a long Decay is not
  much louder than a short one for a steady input.
- Line delays are whole samples. A still tail is then read without interpolation, which is
  what lets Freeze hold; modulation uses the cubic read, which loses a little of the very highs.
- Early reflections are eight taps a side of the pre-delayed input, not of the diffuser, and the
  Plate has a quarter of them.
- Left comes from the even lines and right from the odd ones, with the early reflections added.
