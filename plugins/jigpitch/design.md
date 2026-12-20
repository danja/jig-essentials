# JigPitch: Pitch Shifter

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.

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
| Formants | `formants` | Off, On | On | Quality mode only: keeps the spectral envelope where it was |
| Formant shift | `formant_shift` | −12 to +12 semitones | 0 | Quality mode with Formants on: moves the formants independently of the pitch |
| Mode | `quality` | Live, Quality | Quality | Live: 10 ms of latency; Quality: 2047 frames (43 ms at 48 kHz), smoother |
| Mix | `mix` | 0 to 100% | 100% | Shared Mix stage. The dry path is aligned |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

## Inputs, outputs and latency

- Stereo in, stereo out, with the two channels shifted identically, so the image holds.
- Latency depends on Mode and is reported: 2047 frames in Quality (the profile's figure), half the 20 ms sweep window in Live (480 at 48 kHz). Changing Mode dips the sound for a few milliseconds while the latency changes, as in JigTilt.
- At 0 semitones and 0 cents the output is the input delayed, to better than −80 dB, in both modes.

## How it works

```
Live:    in → two taps of a delay line sweeping at the shift ratio, cross-faded → out
Quality: in → STFT (2048, hop 512) → bins moved to the shifted frequency with phases carried on → spectral envelope (cepstral) divided out and put back → out
```

Only Quality mode controls formants; Live shifts them with the pitch.

## Editor

None needed: the generated panel.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Real FFT, STFT | `fft`, `stft::Stft` | exists |
| Pitch detector (YIN or McLeod) | `pitch` | to write, for JigTuner and JigTune (JigPitch needs none) |
| Two-tap delay shifter | `shift::LiveShifter` | exists |
| Phase vocoder | `shift::PhaseVocoder` | exists (without phase locking between bins) |
| Cepstral envelope | inside `PhaseVocoder` | exists |
| Mix, Output | `stage` | exist |

JigPitch is the first user of most of the spectral blocks, so it should be built before
JigHarmony and JigTune. Keep the engine a crate module rather than code inside this plugin.

### Tests and specifications

- At 0 semitones the output equals the input delayed by the latency, within −80 dB, in both modes (the vocoder passes the spectrum through untouched at exactly ratio 1).
- A sine shifted +7 semitones is at the right pitch within 8 cents in both modes (the test searches for the strongest frequency; Live uses 200 Hz, see the decisions).
- With Formants on, a harmonic tone with one resonance at 1.2 kHz, shifted +12, keeps its loudest harmonic within 400 Hz of it; with Formants off it moves up an octave.
- The reported latency is true in both modes, and the dry path at Mix 0 lines up with it bit for bit.
- The two channels are processed identically.

### Reference

- `~/github/downspout/plugins/keyframe`, extrema-sampling time stretch.
- `~/github/downspout/plugins/quefrency`, cepstral formant and harmonic shift. Its notes on
  latency handling are worth reading first.
- `keyframe` and `quefrency` in JigDAW.
- The Live shifter is a two-tap delay, not PSOLA: no pitch detector, so it cannot fail on a
  chord or noise, but the two taps comb against each other unless the sound's period divides
  their offset. The test uses 200 Hz, whose period divides the 10 ms offset. Quality is the
  mode for mixing.
- The vocoder has no phase locking between bins, so a transient is softened, which a PSOLA or
  a locked vocoder would keep. Revisit if it matters in use.
- The envelope is the first 1 ms of cepstrum (rate/1000 coefficients), which suits speech and
  song.
