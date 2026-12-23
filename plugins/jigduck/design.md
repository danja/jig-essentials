# JigDuck: Sidechain Ducker

> **Status: built (2026-12-20).** Everything above "Building notes" is the manual.

## What it is for

Dips the volume of a track in time with the music: the pumping bass or pad of dance music,
without the side effects of a compressor. The shape of each dip is set directly, not by
threshold and ratio, so it is the same on every beat. It can be triggered by a sidechain (the
kick), by MIDI notes, or by the transport on every beat.

## Quick start

1. Set **Trigger** to Beat to duck on every beat, with nothing to connect.
2. Choose a **Shape**, or Drawn to draw your own in the editor, and set **Depth** to how far the
   volume dips.
3. Set **Length** to how much of the beat the dip lasts.
4. To follow a real kick instead, set Trigger to Sidechain, connect the kick to the
   sidechain input, and adjust **Sensitivity**.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Trigger | `trigger_source` | Beat, Sidechain, MIDI | Beat | What starts each dip |
| Division | `division` | 1/1, 1/2, 1/4, 1/8, 1/16 | 1/4 | Beat trigger: how often |
| Sensitivity | `sensitivity` | −60 to 0 dB | −24 dB | Sidechain trigger: key level that starts a dip |
| Shape | `shape` | Pump, Sharp, Smooth, Gate, Ramp, Drawn | Pump | The curve of the dip and its recovery. Drawn is made in the editor and saved with the project |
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

The blue line shows gain before Mix and Output. The amber playhead follows the processor.
The graph starts at the dip, so Offset moves the trigger timing relative to the music.
In Beat mode the graph covers one Division. A dip longer than the division restarts at
the next cycle. Sidechain and MIDI show one dip and keep its duration until it ends or
another trigger arrives. The text below gives the settings, position and current gain.
Use the host panel to change the shape.

With Shape on **Drawn** the dip fills the graph and has 17 points, evenly spaced, joined by
straight lines. Drag across the graph to draw; every point passed is set. By keyboard, the up and
down arrows move a point by 5% of Depth (1% with Shift, 20% with Page Up and Page Down, Home and
End for none and all of it) and left and right go to its neighbours. **Start from** copies one of
the other shapes to work on. Curve bends a drawn shape too. The drawing cannot be automated: it is
saved state, not ports.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Transport clock (beat edges by stream position) | none | a dip's gain is a pure function of the transport's beat at each sample, so no edge detection or clock block was needed |
| Breakpoint envelope | none | five shapes written as functions (`shape_at`) in the plugin; `drawn_at` joins the drawn curve's 17 points |
| Onset detector for the key | in the plugin | a 50 ms peak follower with a 6 dB re-arm; the troughs of a low note must not look like the key stopping |
| Key, Mix, Output | `stage` | exist |
| MIDI in | `Plugin::midi` | exists |

### Tests and specifications

- Depth 0 is bit-transparent.
- With Beat and 1/4 at 120 BPM, dips start every 24000 frames, ±1 frame, across block
  boundaries and after a transport jump.
- The applied gain matches the drawn shape within 0.1 dB at all 1200 samples of a 25 ms dip for all five shapes and a jagged drawn one, at Curve −100%, 0% and +100%.
- A drawn curve is the same after a save and a load. A malformed message changes nothing. Redrawing
  from 0 to 60 dB while it plays moves the gain by less than 0.3 dB in any one sample.
- With Sidechain, a kick at 0 dBFS starts a dip within 1 ms of its onset.
- A note-on starts a dip at the first frame of the next block, in any block size. The host
  gives MIDI a block at a time, with no frame offset, so that is as close as it can be.
- Nothing ducks while the transport is stopped.
- A later Offset delays the dip by that much, ±2 ms.
- After a jump of the transport the dip is where the beat says it is.

### Reference

The ducker in `~/github/downspout/plugins/bassops` (see its `docs/porting-notes.md`).

### Decisions (provisional, 2026-12-20)

Best guesses, to revisit. Each was an open question.

- The drawn curve (added 2026-12-22) is plugin state set by editor messages, as JigBeatGen's grid
  is. Its points are fixed in time, so that drawing is one drag and no point has to be added or
  taken away. Edits glide over 5 ms.
- Every dip eases in and out over 1.5 ms so its edges do not click, so the first and last 3 ms
  of a dip differ from the drawn shape.
- A negative Offset works only with the Beat trigger. Sidechain and MIDI cannot start a dip
  before they hear their trigger, and treat a negative Offset as zero.
- Sidechain and MIDI dips take their length from the host's tempo, or 120 BPM without a transport.
