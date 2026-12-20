# JigPitch: Pitch Shifter

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

Moves the pitch of a sound up or down without changing its length. Formant preservation
keeps a voice sounding like the same person rather than a chipmunk or a giant. There is a
low-latency mode for live use and a quality mode for mixing. JigPitch's engine is also what
JigHarmony and JigTune are built on.

## Quick start

1. Set **Semitones**, and **Cents** to fine-tune.
2. For voices, keep **Formants** on.
3. Use **Quality** for mixing, and **Live** when you are playing or singing through it.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Semitones | `semitones` | −24 to +24 | 0 | |
| Cents | `cents` | −100 to +100 | 0 | |
| Formants | `formants` | Off, On | On | Keeps the spectral envelope where it was |
| Formant shift | `formant_shift` | −12 to +12 semitones | 0 | Moves the formants independently of the pitch |
| Mode | `quality` | Live, Quality | Quality | Live: about 10 ms of latency; Quality: about 45 ms, smoother |
| Mix | `mix` | 0 to 100% | 100% | Shared Mix stage. The dry path is aligned |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

## Inputs, outputs and latency

- Stereo in, stereo out, with the two channels shifted identically, so the image holds.
- Latency depends on Mode and is reported. Changing Mode crossfades.

## How it works

```
Live:    in → pitch-synchronous overlap-add (pitch from a YIN detector) → out
Quality: in → STFT phase vocoder with phase locking → spectral envelope (cepstral) correction → out
```

Both modes take the formant envelope from the cepstrum, as in downspout's Quefrency.

## Editor

None needed: the generated panel.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Real FFT, STFT | `fft`, `stft` | to write |
| Pitch detector (YIN or McLeod) | `pitch` | to write; JigTuner, JigTune and JigHarmony reuse it |
| PSOLA shifter | new `shift` module | to write |
| Phase vocoder with phase locking | `shift` | to write |
| Cepstral envelope | `shift` or `stft` | to write |
| Mix, Output | `stage` | exist |

JigPitch is the first user of most of the spectral blocks, so it should be built before
JigHarmony and JigTune. Keep the engine a crate module rather than code inside this plugin.

### Tests and specifications

- At 0 semitones the output equals the input delayed by the latency, within −90 dB.
- A sine at 220 Hz shifted +7 semitones measures 329.6 Hz ±0.5 cent in both modes.
- With Formants on, the spectral envelope of a sung vowel moves by under 1 semitone when the
  pitch shifts ±12.
- The reported latency is true in both modes.
- The two channels are processed identically.

### Reference

- `~/github/downspout/plugins/keyframe`, extrema-sampling time stretch.
- `~/github/downspout/plugins/quefrency`, cepstral formant and harmonic shift. Its notes on
  latency handling are worth reading first.
- `keyframe` and `quefrency` in JigDAW.
