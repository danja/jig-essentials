# JigSampler: Sampler and Chopper

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.
> "Building notes" is for whoever builds it next.

## What it is for

Plays a recorded sound from the keyboard. In **Keys** mode it plays up to eight samples across
the keyboard, each pitched over the notes nearest its own, with clean loops for sustained sounds. In **Chop** mode it cuts a loop
into slices, at its transients or on a grid, and puts one slice on each key, ready for
re-arranging a drum break.

## Quick start

1. Load a WAV file with the host's file chooser.
2. In Keys mode, set **Root** to the note the sample was recorded at, and play.
3. For a sustained sound, turn on **Loop**. The loop points snap to zero crossings and
   crossfade, so they do not click.
4. For a more natural instrument, load recordings of other notes as samples 2 to 8 and set each
   one's **Root**. Each plays the notes nearest its root.
5. In Chop mode, choose **Slices by** (Transients or Grid). Slices map upwards from C3.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Mode | `mode` | Keys, Chop | Keys | |
| Root | `root` | 0 to 127 | 60 (middle C) | Keys: the note that plays at original pitch |
| Root 2 to 8 | `root2` … `root8` | −1 to 127 | octaves around middle C | Keys: the note that sample was recorded at. −1 leaves it out |
| Start | `start` | 0 to 100% | 0% | Where playback starts (and where Chop's slicing begins) |
| End | `end` | 0 to 100% | 100% | |
| Loop | `loop` | Off, Forward, Ping-pong | Off | Keys mode |
| Loop start | `loop_start` | 0 to 100% | 50% | Snapped to a zero crossing |
| Loop end | `loop_end` | 0 to 100% | 100% | Snapped to a zero crossing |
| Crossfade | `loop_xfade` | 0 to 500 ms | 20 ms | |
| Slices by | `slice_mode` | Transients, Grid | Transients | Chop mode |
| Sensitivity | `slice_sensitivity` | 0 to 100% | 50% | Transients: how many slices |
| Grid | `slice_grid` | 4, 8, 16, 32 | 16 | Grid: equal slices (at most 64 slices are made) |
| Attack | `attack` | 0 to 2000 ms | 1 ms | |
| Release | `release` | 5 to 5000 ms | 50 ms | |
| Velocity | `velocity` | 0 to 100% | 75% | How much velocity changes level |
| Voices | `voices` | 1 to 32 | 16 | Chop: 1 makes every slice cut off the last. Slices play to their end whatever the key does |
| Output | `output` | −24 to +24 dB | −4 dB | Shared Output stage. At −4 dB a chord stays clear of the limiter; at 0 dB a single sample plays at the level it was recorded |

## Inputs, outputs and latency

- MIDI in, stereo out. The samples are eight `jig:asset`s (WAV, mono or stereo),
  saved with the project. Together they hold up to 60 s at 48 kHz, and one file up to 12 MB.
- No latency.

## How it works

```
asset → WAV decode → resample to host rate → buffer → (Chop) onset detection → slice table
MIDI → voice allocator → read head (pitch ratio, interpolated, loop crossfade) → envelope → sum → output
```

## Editor

The first sample's waveform (128 peaks) with points to drag, or move with the arrow keys, for Start,
End and, with Loop on, the loop. In Chop the slices are marked, each with its note. Below it is the
list of samples, with the notes each plays, their roots, and the other settings. The files are
chosen in the host's panel.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| WAV parser and resampler | `wav` | exists (shared with JigIR) |
| Sample playback, loop crossfade | in the plugin | cubic Hermite read, exact at whole frames; forward loops blend the last part of the loop into what precedes the loop start; ping-pong has no join to blend |
| Zero-crossing snap | in the plugin | the nearest rising crossing within 50 ms |
| Onset detector | `slice::Cut` in the crate, shared with JigChop | 128-frame hop loudness; an attack is a hop 4 to 18 dB above the louder of the two before; JigTrans has its own detector, not shared yet |
| Voice allocator, MIDI state | `voice` | exists |
| ADSR | `envelope` | exists |
| Output | `Output` | exists |

### Tests and specifications

- At Root and Output 0 dB, the sample plays back bit for bit (`==`, 19,700 frames of a 1 kHz sine).
- One octave up, and a fifth up, measure their frequencies within 1 cent; pitch bend of 2 semitones within 2 cents; a 44.1 kHz file is resampled to the host's rate and plays at its own pitch within 1 cent.
- Loop: no sample step larger than 1.35 times the signal's own, on a sine whose loop is not a whole period, with the cross-fade at 0 and 20 ms and in ping-pong; the note keeps sounding four seconds on; without Loop it ends with the sample and frees its voice. The loop points are rising zero crossings within 60 frames of the ports.
- Chop on a click track with 8 clicks finds 8 slices, each within 1 ms of its click; key 51 plays the fourth, starting on its click; Sensitivity 0 finds fewer slices on a track whose clicks alternate loud and quiet (and 100 finds all 8). Grid cuts equal parts; a slice plays its own part exactly and ends with a 2 ms fade; a key with no slice is silent; Voices 1 cuts the last slice off; a note-off does not cut a slice.
- A file that cannot be used (not a WAV, three channels, no frames, too long for the space left) is refused, and the previous one keeps playing; a stereo file keeps its sides.
- Start and End bound the playback; Velocity is the level against velocity at 100% and nothing at 0; Attack ramps; Release falls 60 dB in the time set.
- The readings describe the sample and slices; everything stays finite with every port at its maximum or minimum and 40 keys down; nothing sounds before a sample is loaded. (The plugin ships `default.wav`, one second of middle C as a sine, so it plays at once.)

### Reference

- `~/github/downspout/plugins/campione`, a multi-zone sampler. See its feature requests for
  beat slicing.
- `~/github/downspout/plugins/mosaic`, slice playback.

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- Up to eight samples as separate assets (2026-12-23), not a bank format: each is a file the host already knows how to load and save, with no parser in the module. The notes divide at the midpoint between roots, and a note half way between two goes to the higher, since playing a sample down is kinder than playing it up. Start, End, Loop and the envelope are shared; Chop uses the first sample.
- A further sample starts as `none.wav`, a WAV with no frames, because the format wants a file for every asset.
- No plugin state beyond the asset. The slice table is computed from the sample and the ports (Slices by, Sensitivity, Grid) the same way every time, so it never needs saving. Loop points are ports.
- Built as planned, with these choices. Slices are cut within Start to End, and move when it moves. A transient slice begins 8 frames before the attack's first sample that is a fifth of its peak; the first slice is always the one at Start only if it is an attack, otherwise the first attack is slice 1 (C3). Chop's minimum attack is 0.1 ms, so a 0 attack leaves the click whole. A slice's end is the next slice's start, and the last one's is End.
- A Keys note's pitch follows pitch bend (the channel's range, 2 semitones by default); a slice's does not. The pedal holds a Keys note.
- A sample is decoded to the host's rate with the shared `wav` resampler when it is loaded; a mono file is copied to both sides. The memory is 60 s at 48 kHz shared by all the samples, and a 12 MB file.
- Not built: velocity layers, an SFZ bank, time-stretch, sample-accurate slice export.
