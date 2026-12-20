# JigTrans: Transient Shaper

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

Makes the start of each note louder or softer (Attack), and the body after it louder or
softer (Sustain), however loud the playing is. It works without a threshold. Use it to add
snap to drums, take the click off a picked bass, or dry out a roomy recording.

## Quick start

1. Turn **Attack** up for more punch, or down to soften hits.
2. Turn **Sustain** down to shorten the ring and room, or up to bring them out.
3. If low notes make it react to everything, raise **Detection high-pass**.
4. If Attack pushes peaks over 0 dBFS, turn on **Clip**.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Attack | `attack_gain` | −15 to +15 dB | 0 dB | Gain while a note is starting |
| Sustain | `sustain_gain` | −24 to +24 dB | 0 dB | Gain while a note is ringing |
| Sensitivity | `sensitivity` | 0 to 100% | 50% | How small a change in level counts as a transient |
| Detection high-pass | `detect_hpf` | Off, 50 to 500 Hz | Off | Filters what the detector hears, not the audio |
| Clip | `clip` | Off, Soft, Hard | Off | An oversampled output clipper |
| Mix | `mix` | 0 to 100% | 100% | Shared Mix stage |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

## Inputs, outputs and latency

- Stereo in, stereo out. One detector serves both channels, so the image never moves.
- No latency with Clip off. With Clip on, the oversampler's latency is reported, and the dry
  path is aligned with it.

## How it works

```
mono sum → detection high-pass → fast envelope and slow envelope
         → ratio of the two in dB → attack gain while fast leads, sustain gain while slow leads
in L/R → × gain → clip (oversampled ADAA) → mix → output → out L/R
```

Because the decision is a ratio of two envelopes, scaling the input does not change the gain.
That is what makes it level-independent. Sensitivity scales the ratio before it becomes gain.

## Editor

None at first: the generated panel.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Fast and slow envelope pair | `detector` | to write |
| Biquad high-pass for detection | `biquad` | exists |
| Oversampled clipper | `Oversampler`, `Clipper` | exist. The Oversampling stage packages them |
| Mix, Output | `stage` | exist |

### Tests and specifications

- Attack and Sustain at 0 dB are bit-transparent.
- Level independence: the applied gain curve is the same within 0.1 dB for an input scaled
  by −60, −20 and 0 dB.
- On a decaying burst, Attack +6 dB raises the first 10 ms by 6 ± 1 dB and leaves the tail
  within 0.5 dB.
- Sustain −12 dB lowers the tail and leaves the onset within 1 dB.
- The output clip keeps samples at or below 0 dBFS, with aliasing at least 60 dB down for
  a 10 kHz input at 4x.

### Reference

The level-independent design is the classic two-envelope transient designer. The Designer
mode of `~/github/downspout/plugins/spliff` is one implementation of it.
