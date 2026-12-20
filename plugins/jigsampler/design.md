# JigSampler: Sampler and Chopper

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

Plays a recorded sound from the keyboard. In **Keys** mode it plays one sample across the
keyboard, pitched, with clean loops for sustained sounds. In **Chop** mode it cuts a loop
into slices, at its transients or on a grid, and puts one slice on each key, ready for
re-arranging a drum break.

## Quick start

1. Load a WAV file with the host's file chooser.
2. In Keys mode, set **Root** to the note the sample was recorded at, and play.
3. For a sustained sound, turn on **Loop**. The loop points snap to zero crossings and
   crossfade, so they do not click.
4. In Chop mode, choose **Slices by** (Transients or Grid). Slices map upwards from C3.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Mode | `mode` | Keys, Chop | Keys | |
| Root | `root` | C-1 to G9 | C4 (60) | Keys: the note that plays at original pitch |
| Start | `start` | 0 to 100% | 0% | Where playback starts |
| End | `end` | 0 to 100% | 100% | |
| Loop | `loop` | Off, Forward, Ping-pong | Off | Keys mode |
| Loop start | `loop_start` | 0 to 100% | 50% | Snapped to a zero crossing |
| Loop end | `loop_end` | 0 to 100% | 100% | Snapped to a zero crossing |
| Crossfade | `loop_xfade` | 0 to 500 ms | 20 ms | |
| Slices by | `slice_mode` | Transients, Grid | Transients | Chop mode |
| Sensitivity | `slice_sensitivity` | 0 to 100% | 50% | Transients: how many slices |
| Grid | `slice_grid` | 4, 8, 16, 32 | 16 | Grid: equal slices |
| Attack | `attack` | 0 to 2000 ms | 1 ms | |
| Release | `release` | 5 to 5000 ms | 50 ms | |
| Velocity | `velocity` | 0 to 100% | 75% | How much velocity changes level |
| Voices | `voices` | 1 to 32 | 16 | Chop: 1 makes every slice cut off the last |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

## Inputs, outputs and latency

- MIDI in, stereo out. The sample is a `jig:asset` (WAV, mono or stereo, up to 60 s at
  48 kHz), saved with the project.
- No latency.

## How it works

```
asset → WAV decode → resample to host rate → buffer → (Chop) onset detection → slice table
MIDI → voice allocator → read head (pitch ratio, interpolated, loop crossfade) → envelope → sum → output
```

## Editor

The waveform, with Start, End and loop points (draggable and keyboard-operable) and slice
markers. Each slice is labelled with its note.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| WAV parser and resampler | `wav` | to write (shared with JigIR) |
| Sample playback, loop crossfade | `sample` | to write |
| Zero-crossing snap | `sample` | to write |
| Onset detector | `onset` | to write (shared with JigTrans) |
| Voice allocator, MIDI state | `voice`, `midi` | to write |
| ADSR | `envelope` | to write |
| Output | `stage` | exists |

### Tests and specifications

- At Root, the sample plays back bit-exactly (interpolation at ratio 1 is the identity).
- One octave up measures twice the frequency, ±1 cent, on a sine sample.
- Loop: no sample step at the loop point larger than the signal's own, on a sine whose loop
  is not a whole period.
- Chop on a click track with 8 clicks finds 8 slices, each within 1 ms of its click.
- A file that cannot be used is refused, and the previous one keeps playing.

### Reference

- `~/github/downspout/plugins/campione`, a multi-zone sampler. See its feature requests for
  beat slicing.
- `~/github/downspout/plugins/mosaic`, slice playback.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- One sample in the first version. Multi-zone follows, by loading a bank format (an SFZ text file with its samples) rather than many assets.
- No plugin state beyond the asset. The slice table is computed from the sample and the ports (Slices by, Sensitivity, Grid) the same way every time, so it never needs saving. Loop points are ports.
