# JigVoc: Vocal Strip

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.

## What it is for

The processing almost every vocal needs, in the order it usually needs it, in one plugin.
It has a rumble filter, plosive guard, gate, de-esser, leveller, voice EQ, saturation and
air. Every stage has its own on/off switch, and is exactly transparent when off. The
de-esser has a listen mode, so it is useful alone too.

## Quick start

1. Leave the **Rumble** filter on at 80 Hz, and the **De-esser** on.
2. Raise **Ess threshold** sensitivity (lower the threshold) until the "s" sounds are tamed.
   Turn on **Ess listen** to hear exactly what it is catching.
3. Turn on the **Leveller** and lower its threshold until the quiet words come up to meet
   the loud ones.
4. Shape the tone with **Warmth**, **Presence** and **Air**.

## Controls

In signal order. Each `_on` switch takes its stage out completely.

| Stage | Control | Symbol | Range | Default |
|---|---|---|---|---|
| Rumble | On | `rumble_on` | Off, On | On |
| | Frequency | `rumble_freq` | 20 to 300 Hz, logarithmic | 80 Hz |
| Plosive guard | On | `plosive_on` | Off, On | On |
| | Threshold | `plosive_threshold` | −40 to 0 dB | −20 dB |
| Gate | On | `gate_on` | Off, On | Off |
| | Threshold | `gate_threshold` | −80 to −20 dB | −50 dB |
| | Range | `gate_range` | 0 to 40 dB | 12 dB |
| De-esser | On | `ess_on` | Off, On | On |
| | Frequency | `ess_freq` | 2 to 12 kHz, logarithmic | 6.5 kHz |
| | Threshold | `ess_threshold` | −60 to 0 dB | −30 dB |
| | Range | `ess_range` | 0 to 24 dB | 10 dB |
| | Mode | `ess_mode` | Band, Wide | Band |
| | Listen | `ess_listen` | Off, On | Off |
| Leveller | On | `level_on` | Off, On | Off |
| | Threshold | `level_threshold` | −40 to 0 dB | −20 dB |
| | Ratio | `level_ratio` | 1.5 to 10, logarithmic | 3 |
| Voice EQ | Mud | `mud` | −12 to +12 dB | 0 dB (bell, 300 Hz) |
| | Warmth | `warmth` | −12 to +12 dB | 0 dB (low shelf, 200 Hz) |
| | Presence | `presence` | −12 to +12 dB | 0 dB (bell, 3.2 kHz) |
| | Air | `air` | −12 to +12 dB | 0 dB (high shelf, 10 kHz) |
| Saturation | Drive | `drive` | 0 to 100% | 0% |
| Output | Output | `output` | −24 to +24 dB | 0 dB |

- **Plosive guard** watches the band below 150 Hz. When a "p" or "b" fires it, the guard
  briefly fades in a 150 Hz high-pass.
- **De-esser**: Band cuts only around Frequency; Wide lowers the whole signal. Listen plays
  the detector, not the output.
- **Leveller** is a gentle compressor (8 ms attack, 150 ms release, soft knee).

## Inputs, outputs and latency

- Stereo in, stereo out. No latency.

## How it works

```
in → rumble HPF → plosive guard → gate → de-esser → leveller → voice EQ → saturation → output → out
```

## Editor

The strip, stage by stage in signal order. Each stage has its switch and, where it
does something that comes and goes, a live figure and bar for how much. The graph below shows the
response of the rumble filter and voice EQ, with the de-esser at its deepest, and has handles for
their frequencies and gains. The remaining settings are in the host's panel. Everything works from
the keyboard.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Matched EQ sections (voice EQ) | `eq` | exists |
| Gate state | `dynamics::GateState` | exists |
| Detector, gain computer, smoother | `detector::Rms`, `dynamics` | exist |
| De-esser Band mode | in the plugin | a split-band subtraction: x − (1 − g) × band-pass(x) |
| Key filter with listen | in the plugin | Listen replaces the output with the detector band |
| Saturation stage | in the plugin | first-order ADAA tanh, with no oversampling (JigDistort has the oversampled kind) |
| Output | `stage` | exists |


### Tests and specifications

- With every stage off (and drive and EQ at zero), the output is bit-identical to the input.
- At the defaults, a 1 kHz sine at −20 dBFS comes out within 0.01 dB.
- De-esser, centred on 7 kHz: a 7 kHz tone well over the threshold is reduced by Range ±1 dB, while a 1 kHz tone is unchanged in Band mode. Wide lowers a 1 kHz tone that rides with the ess. Listen plays the band: 7 kHz passes, 200 Hz is 20 dB down.
- The plosive guard fires on a 60 Hz thump at −6 dBFS (12 dB down) and not on a 200 Hz vowel at −20 dBFS.
- The gate closes by its range on quiet and opens on voice; the leveller takes a loud tone down by the ratio's share; drive adds harmonics, rounds peaks and leaves quiet signals alone.
- Each EQ control gives +6 dB at its own frequency (or past it, for the shelves) within 0.6 dB.

### Reference

`~/github/downspout/plugins/silken`, a vocal strip with a similar chain, for its ranges and
defaults.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- The strip keeps to the stages `docs/plugins.md` lists. Anything more is added later as ports appended at the end.
- The first version used the generated panel and meters. The strip editor (2026-12-23) replaced both; its curve is `curves.voiceGain`, held against the module by `tests/jigvoc.test.js`.
- The de-esser's detector band-pass is a plain bilinear one (RBJ), not eq.rs's matched section:
  the matched design fits the level at the centre but not the phase, and the split-band
  subtraction needs zero phase there to be exactly Range deep. Q 1.5.
- Plosive guard: a 150 Hz low band's level (5 ms RMS) over the threshold fades in a 150 Hz
  high-pass (2 ms in, 80 ms out).
- Drive is a tanh with first-order ADAA and no oversampling. It adds half a sample of delay
  only while Drive is above 0 (not reported). Drive 0 is bypassed.
- The gate starts open, and closes with a 120 ms release; it has a fixed 4 dB hysteresis and 50 ms hold.
