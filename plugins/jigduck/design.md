# JigDuck: Sidechain Ducker

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

Dips the volume of a track in time with the music: the pumping bass or pad of dance music,
without the side effects of a compressor. The shape of each dip is set directly, not by
threshold and ratio, so it is the same on every beat. It can be triggered by a sidechain (the
kick), by MIDI notes, or by the transport on every beat.

## Quick start

1. Set **Trigger** to Beat to duck on every beat, with nothing to connect.
2. Choose a **Shape**, and set **Depth** to how far the volume dips.
3. Set **Length** to how much of the beat the dip lasts.
4. To follow a real kick instead, set Trigger to Sidechain, connect the kick to the
   sidechain input, and adjust **Sensitivity**.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Trigger | `trigger_source` | Beat, Sidechain, MIDI | Beat | What starts each dip |
| Division | `division` | 1/1, 1/2, 1/4, 1/8, 1/16 | 1/4 | Beat trigger: how often |
| Sensitivity | `sensitivity` | −60 to 0 dB | −24 dB | Sidechain trigger: key level that starts a dip |
| Shape | `shape` | Pump, Sharp, Smooth, Gate, Ramp | Pump | The curve of the dip and its recovery |
| Depth | `depth` | 0 to 60 dB | 12 dB | How far the volume dips |
| Length | `length` | 5 to 100% of a beat | 50% | How long the dip lasts. Sidechain and MIDI use the tempo for this |
| Curve | `curve` | −100 to +100% | 0% | Bends the recovery: faster at first, or later |
| Offset | `offset` | −50 to +50 ms | 0 ms | Moves the dip earlier or later than its trigger |
| Mix | `mix` | 0 to 100% | 100% | Shared Mix stage |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

## Inputs, outputs and latency

- Stereo in, stereo out, a stereo sidechain, and MIDI in (any note-on triggers).
- Uses the host transport for Beat and to set Length in time.
- No latency. A negative Offset is possible only with the Beat trigger, which knows the next
  beat in advance.

## How it works

```
trigger (beat edge from the transport | key onset | note-on) → envelope (Shape, Length, Curve)
in L/R → × gain(envelope, Depth) → mix → output → out L/R
```

Beat edges are found by stream position from the transport's beat, never by counting blocks.

## Editor

The dip's shape drawn over one beat, with a playhead. A meters-only editor (the applied gain)
is enough to start with.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Transport clock (beat edges by stream position) | `clock` | to write. JigDuck may be its first user |
| Breakpoint envelope | `envelope` | to write |
| Onset detector for the key | `onset`, or a peak detector with hysteresis | to write |
| Key, Mix, Output | `stage` | exist |
| MIDI in | `Plugin::midi` | exists |

### Tests and specifications

- Depth 0 is bit-transparent.
- With Beat and 1/4 at 120 BPM, dips start every 24000 frames, ±1 frame, across block
  boundaries and after a transport jump.
- The applied gain matches the drawn shape within 0.1 dB at 20 points through the dip.
- With Sidechain, a kick at 0 dBFS starts a dip within 1 ms of its onset.
- A note-on at frame f starts a dip at f, in any block size.

### Reference

The ducker in `~/github/downspout/plugins/bassops` (see its `docs/porting-notes.md`).

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- No drawn envelope in the first version: five shapes and a curve control cover the common pumps. A drawn curve comes later as plugin state edited in the editor, using the same state hook as JigDenoise.
