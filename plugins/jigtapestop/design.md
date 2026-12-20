# JigTapeStop: Tape Stop

> **Status: design (2026-12-20).** Nothing is built yet. Everything above "Building notes"
> becomes the manual when it is. "Building notes" is for whoever builds it.

## What it is for

The sound of a tape machine or turntable losing power: pitch and speed fall together to a
standstill, then spin back up and rejoin the live signal. Trigger it from a control, from a
MIDI note, or when the transport stops.

## Quick start

1. Automate **Stop**, or press it, to stop the tape. Release it to start again.
2. Set **Stop time** for how long the slowdown takes, and **Curve** for its shape.
3. Set **Start time** for the spin back up, or 0 to cut straight back in.
4. To end a song with a tape stop, set **Trigger** to Transport.

## Controls

| Control | Symbol | Range | Default | What it does |
|---|---|---|---|---|
| Trigger | `trigger_source` | Control, MIDI, Transport | Control | What stops the tape |
| Stop | `stop` | Playing, Stopped | Playing | Control trigger: automate this |
| Stop time | `stop_time` | 20 to 4000 ms, logarithmic | 800 ms | Full speed to standstill |
| Start time | `start_time` | 0 to 4000 ms | 300 ms | Standstill to full speed. 0 cuts straight back in |
| Curve | `curve` | 0.5 to 4 | 1.5 | Speed is (1 − t/T)^Curve. Higher drops early and lingers |
| Output | `output` | −24 to +24 dB | 0 dB | Shared Output stage |

- **MIDI**: any held note stops the tape. Releasing every note starts it again.
- **Transport**: the tape stops when the host transport stops, and starts when it plays.
  The slowdown plays from what was already recorded, so it is heard even if the input
  falls silent.

## Inputs, outputs and latency

- Stereo in, stereo out, MIDI in. Uses the host transport for the Transport trigger.
- No latency. When idle, the output is the input, sample for sample.

## How it works

```
in L/R → buffer → variable-rate read head (speed from the stop/start curve) → output → out L/R
```

After a stop the read head lags behind the live input. Spinning up runs faster than 1x until
it catches up, then crossfades back to the live signal.

## Editor

None needed: the generated panel.

---

## Building notes

### Blocks and stages

| Need | Where | Status |
|---|---|---|
| Variable-rate read head over a buffer (cubic interpolation) | `delay` | to write; JigSampler reuses it |
| Curve | `envelope` | to write |
| Output | `stage` | exists |

### Tests and specifications

- When idle, the output is bit-transparent.
- Stop time T: the read speed reaches 0 at T ±1 ms, and follows (1 − t/T)^Curve within 1%.
- Pitch at half speed is an octave down, within 5 cents.
- A transport stop at frame f starts the slowdown at f, in any block size.
- Rejoining produces no sample step larger than the signal's own.

### Reference

`~/github/downspout/plugins/spindown`, for the speed curve and the catch-up after a stop.

### Decisions (provisional, 2026-12-20)

- The host keeps calling the plugin while the transport is stopped, so the slowdown can play
  out. If a host turns out not to, the Transport trigger is dropped. Check this in Jiggy
  before building.
