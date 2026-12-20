# JigVoc: Vocal Strip

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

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

Meters for the de-esser's reduction, the gate, the leveller's gain and the output, with text
values. Later, a compact strip view of the stages.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Matched EQ sections | `eq` | exists |
| Gate state | `dynamics` | to write (with JigGate) |
| Detector, gain computer, smoother | `detector`, `dynamics` | detector to write |
| Dynamic bell (de-esser Band mode) | JigEQ's dynamic band | exists in JigEQ; lift into the crate |
| Key filter with listen | `stage` | to write (JigGate) |
| Saturation stage | `stage` | to write (JigDistort) |
| Output | `stage` | exists |

JigVoc is built from stages other plugins introduce, so it should come after JigGate,
JigDistort and the lifted dynamic band.

### Tests and specifications

- With every stage off, the output is bit-identical to the input.
- With every stage at its default but "on" settings neutral (EQ 0 dB, drive 0), the output is
  transparent within 0.01 dB on a 1 kHz sine at −20 dBFS.
- De-esser: a 7 kHz burst 20 dB over threshold is reduced by Range ±1 dB, while a 1 kHz tone
  is unchanged in Band mode.
- The plosive guard fires on a 60 Hz thump and not on a sung 200 Hz vowel.
- Each EQ control matches its analogue curve within 0.5 dB.

### Reference

`~/github/downspout/plugins/silken`, a vocal strip with a similar chain, for its ranges and
defaults.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- The strip keeps to the stages `docs/plugins.md` lists. Anything more is added later as ports appended at the end.
- The first version uses the generated panel, grouped by display priority, plus a meters-only editor. A custom strip editor comes once the DSP is settled.
